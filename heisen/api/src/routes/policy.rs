//! Policy simulator: saved policy, live preview and one-shot apply.

use std::collections::HashMap;
use std::time::Instant;

use axum::extract::State;
use axum::Json;
use chrono::{DateTime, Duration, Utc};
use engine::{Candidate, ChangeKind, Draft, QuarantineSource, Simulation, Status};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;

use super::{project_id, UserRef};
use crate::auth::CurrentUser;
use crate::error::{ApiError, ApiResult, FieldError};
use crate::extract::{ApiJson, ApiPath};
use crate::state::AppState;

const MAX_HIDDEN_RUN_IDS: usize = 50;

#[derive(Serialize)]
pub struct Policy {
    min_flip_rate: f64,
    min_evidence_pairs: i16,
    window_days: i16,
    expires_in_days: i16,
    applied_at: Option<DateTime<Utc>>,
    applied_by: Option<UserRef>,
}

/// `GET /api/v1/projects/{p}/policy`: saved policy or defaults.
pub async fn get_policy(
    State(state): State<AppState>,
    ApiPath(slug): ApiPath<String>,
) -> ApiResult<Json<Policy>> {
    let project = project_id(&state.pool, &slug).await?;
    let row = sqlx::query!(
        r#"SELECT p.min_flip_rate, p.min_evidence_pairs, p.window_days, p.expires_in_days,
                  p.applied_at, p.applied_by, u.display_name AS "applied_by_name?"
           FROM policies p LEFT JOIN users u ON u.id = p.applied_by
           WHERE p.project_id = $1"#,
        project
    )
    .fetch_optional(&state.pool)
    .await?;
    Ok(Json(match row {
        Some(p) => Policy {
            min_flip_rate: p.min_flip_rate,
            min_evidence_pairs: p.min_evidence_pairs,
            window_days: p.window_days,
            expires_in_days: p.expires_in_days,
            applied_at: p.applied_at,
            applied_by: UserRef::from_parts(p.applied_by, p.applied_by_name),
        },
        None => Policy {
            min_flip_rate: 0.1,
            min_evidence_pairs: 2,
            window_days: 30,
            expires_in_days: 14,
            applied_at: None,
            applied_by: None,
        },
    }))
}

#[derive(Debug, Deserialize, Serialize, Clone, Copy)]
pub struct PolicyDraft {
    pub min_flip_rate: f64,
    pub min_evidence_pairs: i16,
    pub window_days: i16,
}

impl PolicyDraft {
    fn validate(&self) -> Vec<FieldError> {
        let mut errors = Vec::new();
        if !(0.01..=0.5).contains(&self.min_flip_rate) {
            errors.push(FieldError::new(
                "min_flip_rate",
                "must be between 0.01 and 0.5",
            ));
        }
        if !(1..=10).contains(&self.min_evidence_pairs) {
            errors.push(FieldError::new(
                "min_evidence_pairs",
                "must be between 1 and 10",
            ));
        }
        if !u16::try_from(self.window_days).is_ok_and(|w| engine::WINDOWS.contains(&w)) {
            errors.push(FieldError::new(
                "window_days",
                "must be one of 7, 14, 30, 90",
            ));
        }
        errors
    }

    fn engine(&self) -> Draft {
        Draft {
            min_flip_rate: self.min_flip_rate,
            min_evidence_pairs: i32::from(self.min_evidence_pairs),
        }
    }
}

/// Stats slice + current quarantine for every test, as the simulator needs it.
pub struct Slice {
    pub candidates: Vec<Candidate>,
    pub names: HashMap<i64, (String, String)>,
}

pub async fn load_slice(
    conn: &mut PgConnection,
    project: i32,
    window: i16,
) -> Result<Slice, sqlx::Error> {
    let rows = sqlx::query!(
        r#"SELECT ts.test_case_id, tc.suite, tc.name, ts.status, ts.flip_rate, ts.evidence_pairs,
                  ts.reruns_caused, ts.ci_ms_lost, ts.broken_failures, q.source AS "source?"
           FROM test_stats ts
           JOIN test_cases tc ON tc.id = ts.test_case_id
           LEFT JOIN quarantines q ON q.test_case_id = ts.test_case_id
                AND q.released_at IS NULL AND q.expires_at > now()
           WHERE ts.project_id = $1 AND ts.window_days = $2"#,
        project,
        window
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut slice = Slice {
        candidates: Vec::with_capacity(rows.len()),
        names: HashMap::with_capacity(rows.len()),
    };
    for r in rows {
        slice.candidates.push(Candidate {
            test_id: r.test_case_id,
            status: Status::parse(&r.status).unwrap_or(Status::Healthy),
            flip_rate: r.flip_rate,
            evidence_pairs: r.evidence_pairs,
            reruns_caused: r.reruns_caused,
            ci_ms_lost: r.ci_ms_lost,
            broken_failures: r.broken_failures,
            quarantine: match r.source.as_deref() {
                Some("manual") => Some(QuarantineSource::Manual),
                Some(_) => Some(QuarantineSource::Policy),
                None => None,
            },
        });
        slice.names.insert(r.test_case_id, (r.suite, r.name));
    }
    Ok(slice)
}

#[derive(Serialize)]
pub struct Impact {
    would_quarantine: i32,
    currently_quarantined: i32,
    delta: i32,
    reruns_saved: i32,
    ci_ms_saved: i64,
    risk_hidden_failures: i32,
}

#[derive(Serialize)]
pub struct PolicyChange {
    test_id: i64,
    suite: String,
    name: String,
    change: &'static str,
    flip_rate: f64,
    evidence_pairs: i32,
    risk_hidden_failures: i32,
    hidden_failure_run_ids: Vec<i64>,
}

#[derive(Serialize)]
pub struct PolicyPreview {
    policy: PolicyDraft,
    computed_at: Option<DateTime<Utc>>,
    impact: Impact,
    changes: Vec<PolicyChange>,
}

/// `POST /api/v1/projects/{p}/policy/preview`: pure read, engine::simulate over the slice.
pub async fn preview(
    State(state): State<AppState>,
    ApiPath(slug): ApiPath<String>,
    ApiJson(draft): ApiJson<PolicyDraft>,
) -> ApiResult<Json<PolicyPreview>> {
    let started = Instant::now();
    let errors = draft.validate();
    if !errors.is_empty() {
        return Err(ApiError::validation(errors));
    }
    let mut conn = state.pool.acquire().await?;
    let project = project_id(&mut *conn, &slug).await?;
    let computed_at = sqlx::query_scalar!(
        "SELECT stats_computed_at FROM projects WHERE id = $1",
        project
    )
    .fetch_one(&mut *conn)
    .await?;
    let slice = load_slice(&mut conn, project, draft.window_days).await?;
    let sim = engine::simulate(&slice.candidates, draft.engine());

    let risky: Vec<i64> = sim
        .changes
        .iter()
        .filter(|c| c.risk_hidden_failures > 0)
        .map(|c| c.test_id)
        .collect();
    let hidden = hidden_failure_runs(&mut conn, project, &risky, draft.window_days).await?;
    let changes = sim
        .changes
        .iter()
        .map(|c| {
            let (suite, name) = slice.names.get(&c.test_id).cloned().unwrap_or_default();
            PolicyChange {
                test_id: c.test_id,
                suite,
                name,
                change: c.kind.as_str(),
                flip_rate: c.flip_rate,
                evidence_pairs: c.evidence_pairs,
                risk_hidden_failures: c.risk_hidden_failures,
                hidden_failure_run_ids: hidden.get(&c.test_id).cloned().unwrap_or_default(),
            }
        })
        .collect();
    let i = sim.impact;
    let preview_ms = started.elapsed().as_secs_f64() * 1000.0;
    tracing::info!(preview_ms, tests = slice.candidates.len(), "policy preview");
    Ok(Json(PolicyPreview {
        policy: draft,
        computed_at,
        impact: Impact {
            would_quarantine: i.would_quarantine,
            currently_quarantined: i.currently_quarantined,
            delta: i.delta,
            reruns_saved: i.reruns_saved,
            ci_ms_saved: i.ci_ms_saved,
            risk_hidden_failures: i.risk_hidden_failures,
        },
        changes,
    }))
}

/// Run ids of broken-classified failures in the window, per test (latest 50, ascending).
async fn hidden_failure_runs(
    conn: &mut PgConnection,
    project: i32,
    tests: &[i64],
    window: i16,
) -> Result<HashMap<i64, Vec<i64>>, sqlx::Error> {
    let mut out: HashMap<i64, Vec<i64>> = HashMap::new();
    if tests.is_empty() {
        return Ok(out);
    }
    let rows = sqlx::query!(
        r#"SELECT DISTINCT r.test_case_id, r.run_id
           FROM results r
           JOIN runs ru ON ru.id = r.run_id
           JOIN broken_streaks b ON b.test_case_id = r.test_case_id
                AND r.run_id >= b.from_run_id AND (b.to_run_id IS NULL OR r.run_id <= b.to_run_id)
           WHERE b.project_id = $1 AND r.test_case_id = ANY($2) AND r.outcome = 1
             AND ru.started_at > now() - make_interval(days => $3::int)
           ORDER BY r.test_case_id, r.run_id"#,
        project,
        tests,
        i32::from(window)
    )
    .fetch_all(&mut *conn)
    .await?;
    for r in rows {
        out.entry(r.test_case_id).or_default().push(r.run_id);
    }
    for ids in out.values_mut() {
        if ids.len() > MAX_HIDDEN_RUN_IDS {
            ids.drain(..ids.len() - MAX_HIDDEN_RUN_IDS);
        }
    }
    Ok(out)
}

#[derive(Debug, Deserialize)]
pub struct PolicyApply {
    #[serde(flatten)]
    draft: PolicyDraft,
    expires_in_days: Option<i16>,
}

#[derive(Serialize)]
pub struct PolicyApplied {
    quarantined: i64,
    released: i64,
    expires_at: DateTime<Utc>,
}

/// Reason stored on policy quarantines, e.g. `Policy: flip >= 12%, >= 3 pairs, 30d`.
fn policy_reason(d: &PolicyDraft) -> String {
    format!(
        "Policy: flip >= {}%, >= {} pairs, {}d",
        (d.min_flip_rate * 100.0).round(),
        d.min_evidence_pairs,
        d.window_days
    )
}

/// `POST /api/v1/projects/{p}/policy/apply`: one transaction, never touches manual quarantines.
pub async fn apply(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(slug): ApiPath<String>,
    ApiJson(body): ApiJson<PolicyApply>,
) -> ApiResult<Json<PolicyApplied>> {
    let mut errors = body.draft.validate();
    let expires_in_days = body.expires_in_days.unwrap_or(14);
    if !(1..=90).contains(&expires_in_days) {
        errors.push(FieldError::new(
            "expires_in_days",
            "must be between 1 and 90",
        ));
    }
    if !errors.is_empty() {
        return Err(ApiError::validation(errors));
    }
    let draft = body.draft;
    let mut tx = state.pool.begin().await?;
    let project = project_id(&mut *tx, &slug).await?;
    // Serialize with ingest recomputes so the simulated slice is the one we act on.
    sqlx::query!(
        "SELECT pg_advisory_xact_lock($1::bigint)",
        i64::from(project)
    )
    .execute(&mut *tx)
    .await?;
    let slice = load_slice(&mut tx, project, draft.window_days).await?;
    let sim: Simulation = engine::simulate(&slice.candidates, draft.engine());
    let ids = |kind: ChangeKind| -> Vec<i64> {
        sim.changes
            .iter()
            .filter(|c| c.kind == kind)
            .map(|c| c.test_id)
            .collect()
    };
    let incoming = ids(ChangeKind::In);
    let outgoing = ids(ChangeKind::Out);
    let now = Utc::now();
    let expires_at = now + Duration::days(i64::from(expires_in_days));

    // Expired-but-open quarantines block the unique index; close them before re-quarantining.
    sqlx::query!(
        r#"UPDATE quarantines SET released_at = $3, released_by = $4
           WHERE project_id = $1 AND test_case_id = ANY($2) AND released_at IS NULL AND expires_at <= $3"#,
        project,
        &incoming,
        now,
        user.id
    )
    .execute(&mut *tx)
    .await?;
    let quarantined = sqlx::query!(
        r#"INSERT INTO quarantines (project_id, test_case_id, owner, reason, source, created_by, created_at, expires_at)
           SELECT $1, tc.id, tc.owner, $3, 'policy', $4, $5, $6
           FROM test_cases tc WHERE tc.project_id = $1 AND tc.id = ANY($2)"#,
        project,
        &incoming,
        policy_reason(&draft),
        user.id,
        now,
        expires_at
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    let released = sqlx::query!(
        r#"UPDATE quarantines SET released_at = $3, released_by = $4
           WHERE project_id = $1 AND test_case_id = ANY($2) AND source = 'policy' AND released_at IS NULL"#,
        project,
        &outgoing,
        now,
        user.id
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    sqlx::query!(
        r#"INSERT INTO policies (project_id, min_flip_rate, min_evidence_pairs, window_days, expires_in_days, applied_by, applied_at)
           VALUES ($1, $2, $3, $4, $5, $6, $7)
           ON CONFLICT (project_id) DO UPDATE SET
             min_flip_rate = excluded.min_flip_rate, min_evidence_pairs = excluded.min_evidence_pairs,
             window_days = excluded.window_days, expires_in_days = excluded.expires_in_days,
             applied_by = excluded.applied_by, applied_at = excluded.applied_at"#,
        project,
        draft.min_flip_rate,
        draft.min_evidence_pairs,
        draft.window_days,
        expires_in_days,
        user.id,
        now
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    tracing::info!(
        project_id = project,
        quarantined,
        released,
        "policy applied"
    );
    Ok(Json(PolicyApplied {
        quarantined: i64::try_from(quarantined).unwrap_or(i64::MAX),
        released: i64::try_from(released).unwrap_or(i64::MAX),
        expires_at,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reason_matches_adr_format() {
        let d = PolicyDraft {
            min_flip_rate: 0.12,
            min_evidence_pairs: 3,
            window_days: 30,
        };
        assert_eq!(policy_reason(&d), "Policy: flip >= 12%, >= 3 pairs, 30d");
    }

    #[test]
    fn draft_validation() {
        let ok = PolicyDraft {
            min_flip_rate: 0.1,
            min_evidence_pairs: 2,
            window_days: 30,
        };
        assert!(ok.validate().is_empty());
        let bad = PolicyDraft {
            min_flip_rate: 0.9,
            min_evidence_pairs: 0,
            window_days: 31,
        };
        assert_eq!(bad.validate().len(), 3);
    }
}
