//! Tests table, facets and test detail (history, evidence, failure groups, owner).

use axum::extract::{RawQuery, State};
use axum::Json;
use chrono::{DateTime, Utc};
use engine::{AttemptRef, Outcome};
use serde::Serialize;
use serde_json::Value;
use sqlx::PgExecutor;

use super::overview::{CellBuilder, StreakIndex};
use super::quarantines::{load_quarantines, QuarantineFilter, QuarantineItem};
use super::{next_offset, project_id};
use crate::error::{ApiError, ApiResult};
use crate::extract::{bounded, query_pairs, ApiJson, ApiPath, ApiQuery, Window, WindowQuery};
use crate::state::AppState;
use crate::util::quarantine_state;

const STATUSES: [&str; 4] = ["healthy", "flaky", "broken", "quarantined"];
const SORTS: [&str; 4] = ["worst", "name", "flip_rate", "last_flip"];
const UNASSIGNED: &str = "unassigned";
const HISTORY_RUNS: i64 = 60;
const MAX_EVIDENCE: usize = 100;

#[derive(Serialize)]
pub struct QuarantineBadge {
    id: i64,
    state: &'static str,
    expires_at: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct TestRow {
    id: i64,
    suite: String,
    name: String,
    status: String,
    flip_rate: f64,
    flip_ci_low: f64,
    flip_ci_high: f64,
    flips: i32,
    runs: i32,
    evidence_pairs: i32,
    last_flip_at: Option<DateTime<Utc>>,
    last_flip_sha: Option<String>,
    owner: Option<String>,
    quarantine: Option<QuarantineBadge>,
}

#[derive(Serialize)]
pub struct TestList {
    total: i64,
    matched: i64,
    next_offset: Option<i64>,
    items: Vec<TestRow>,
}

/// Parsed `GET /tests` filters.
#[derive(Debug, Default)]
struct TestFilter {
    window: Option<Window>,
    q: Option<String>,
    statuses: Vec<String>,
    quarantined: bool,
    any_status: bool,
    suites: Vec<String>,
    owners: Vec<String>,
    unassigned: bool,
    any_owner: bool,
    sort: String,
    offset: i64,
    limit: i64,
}

fn parse_filter(raw: Option<&str>) -> ApiResult<TestFilter> {
    let pairs = query_pairs(raw);
    let one = |k: &str| {
        pairs
            .iter()
            .rev()
            .find(|(key, _)| key == k)
            .map(|(_, v)| v.as_str())
    };
    let many = |k: &str| {
        pairs
            .iter()
            .filter(|(key, _)| key == k)
            .map(|(_, v)| v.clone())
            .collect::<Vec<_>>()
    };
    let mut f = TestFilter {
        window: Some(Window::parse(one("window"))?),
        ..TestFilter::default()
    };
    if let Some(q) = one("q").map(str::trim).filter(|q| !q.is_empty()) {
        if q.chars().count() > 200 {
            return Err(ApiError::bad_request("q must be at most 200 characters."));
        }
        let escaped = q
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        f.q = Some(format!("%{escaped}%"));
    }
    for s in many("status") {
        if !STATUSES.contains(&s.as_str()) {
            return Err(ApiError::bad_request(
                "status must be healthy, flaky, broken or quarantined.",
            ));
        }
        f.any_status = true;
        if s == "quarantined" {
            f.quarantined = true;
        } else {
            f.statuses.push(s);
        }
    }
    f.suites = many("suite");
    for o in many("owner") {
        f.any_owner = true;
        if o == UNASSIGNED {
            f.unassigned = true;
        } else {
            f.owners.push(o);
        }
    }
    f.sort = one("sort").unwrap_or("worst").to_string();
    if !SORTS.contains(&f.sort.as_str()) {
        return Err(ApiError::bad_request(
            "sort must be worst, name, flip_rate or last_flip.",
        ));
    }
    f.offset = bounded("offset", one("offset"), 0, 0, i64::from(i32::MAX))?;
    f.limit = bounded("limit", one("limit"), 100, 1, 200)?;
    Ok(f)
}

/// `GET /api/v1/projects/{p}/tests`
pub async fn list(
    State(state): State<AppState>,
    ApiPath(slug): ApiPath<String>,
    RawQuery(raw): RawQuery,
) -> ApiResult<Json<TestList>> {
    let f = parse_filter(raw.as_deref())?;
    let window = f.window.unwrap_or(Window::DEFAULT);
    let project = project_id(&state.pool, &slug).await?;
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM test_cases WHERE project_id = $1"#,
        project
    )
    .fetch_one(&state.pool)
    .await?;
    let rows = sqlx::query!(
        r#"SELECT tc.id, tc.suite, tc.name, tc.owner, ts.status, ts.flip_rate, ts.flip_ci_low, ts.flip_ci_high,
                  ts.flips, ts.runs, ts.evidence_pairs, ts.last_flip_at, ts.last_flip_sha,
                  q.id AS "q_id?", q.expires_at AS "q_expires_at?",
                  count(*) OVER () AS "matched!"
           FROM test_stats ts
           JOIN test_cases tc ON tc.id = ts.test_case_id
           LEFT JOIN quarantines q ON q.test_case_id = tc.id AND q.released_at IS NULL
           WHERE ts.project_id = $1 AND ts.window_days = $2
             AND ($3::text IS NULL OR (tc.suite || ' ' || tc.name) ILIKE $3)
             AND (NOT $4 OR ts.status = ANY($5) OR ($6 AND q.id IS NOT NULL AND q.expires_at > now()))
             AND (cardinality($7::text[]) = 0 OR tc.suite = ANY($7))
             AND (NOT $8 OR tc.owner = ANY($9) OR ($10 AND tc.owner IS NULL))
           ORDER BY
             CASE WHEN $11::text = 'name' THEN tc.suite END,
             CASE WHEN $11::text = 'name' THEN tc.name END,
             CASE WHEN $11::text = 'flip_rate' THEN ts.flip_rate END DESC,
             CASE WHEN $11::text = 'last_flip' THEN ts.last_flip_at END DESC NULLS LAST,
             ts.rank
           LIMIT $12 OFFSET $13"#,
        project,
        window.days(),
        f.q,
        f.any_status,
        &f.statuses,
        f.quarantined,
        &f.suites,
        f.any_owner,
        &f.owners,
        f.unassigned,
        f.sort,
        f.limit,
        f.offset
    )
    .fetch_all(&state.pool)
    .await?;
    let now = Utc::now();
    let matched = match rows.first() {
        Some(r) => r.matched,
        // Past the end of the result set: count the matches without paging.
        None if f.offset > 0 => {
            sqlx::query_scalar!(
                r#"SELECT count(*) AS "n!"
                   FROM test_stats ts
                   JOIN test_cases tc ON tc.id = ts.test_case_id
                   LEFT JOIN quarantines q ON q.test_case_id = tc.id AND q.released_at IS NULL
                   WHERE ts.project_id = $1 AND ts.window_days = $2
                     AND ($3::text IS NULL OR (tc.suite || ' ' || tc.name) ILIKE $3)
                     AND (NOT $4 OR ts.status = ANY($5) OR ($6 AND q.id IS NOT NULL AND q.expires_at > now()))
                     AND (cardinality($7::text[]) = 0 OR tc.suite = ANY($7))
                     AND (NOT $8 OR tc.owner = ANY($9) OR ($10 AND tc.owner IS NULL))"#,
                project,
                window.days(),
                f.q,
                f.any_status,
                &f.statuses,
                f.quarantined,
                &f.suites,
                f.any_owner,
                &f.owners,
                f.unassigned
            )
            .fetch_one(&state.pool)
            .await?
        }
        None => 0,
    };
    let returned = rows.len();
    let items = rows
        .into_iter()
        .map(|r| TestRow {
            id: r.id,
            suite: r.suite,
            name: r.name,
            status: r.status,
            flip_rate: r.flip_rate,
            flip_ci_low: r.flip_ci_low,
            flip_ci_high: r.flip_ci_high,
            flips: r.flips,
            runs: r.runs,
            evidence_pairs: r.evidence_pairs,
            last_flip_at: r.last_flip_at,
            last_flip_sha: r.last_flip_sha,
            owner: r.owner,
            quarantine: match (r.q_id, r.q_expires_at) {
                (Some(id), Some(expires_at)) => Some(QuarantineBadge {
                    id,
                    state: quarantine_state(expires_at, now),
                    expires_at,
                }),
                _ => None,
            },
        })
        .collect();
    Ok(Json(TestList {
        total,
        matched,
        next_offset: next_offset(f.offset, returned, matched),
        items,
    }))
}

#[derive(Serialize)]
pub struct FacetValue {
    value: String,
    count: i64,
}

#[derive(Serialize)]
pub struct TestFacets {
    statuses: Vec<FacetValue>,
    suites: Vec<FacetValue>,
    owners: Vec<FacetValue>,
}

/// `GET /api/v1/projects/{p}/tests/facets`
pub async fn facets(
    State(state): State<AppState>,
    ApiPath(slug): ApiPath<String>,
    ApiQuery(q): ApiQuery<WindowQuery>,
) -> ApiResult<Json<TestFacets>> {
    let window = q.window()?;
    let project = project_id(&state.pool, &slug).await?;
    let by_status = sqlx::query!(
        r#"SELECT status, count(*) AS "n!" FROM test_stats WHERE project_id = $1 AND window_days = $2 GROUP BY status"#,
        project,
        window.days()
    )
    .fetch_all(&state.pool)
    .await?;
    let quarantined = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM quarantines WHERE project_id = $1 AND released_at IS NULL AND expires_at > now()"#,
        project
    )
    .fetch_one(&state.pool)
    .await?;
    let status_count = |s: &str| by_status.iter().find(|r| r.status == s).map_or(0, |r| r.n);
    let statuses = vec![
        FacetValue {
            value: "flaky".into(),
            count: status_count("flaky"),
        },
        FacetValue {
            value: "broken".into(),
            count: status_count("broken"),
        },
        FacetValue {
            value: "quarantined".into(),
            count: quarantined,
        },
        FacetValue {
            value: "healthy".into(),
            count: status_count("healthy"),
        },
    ];
    let suites = sqlx::query_as!(
        FacetValue,
        r#"SELECT suite AS "value!", count(*) AS "count!" FROM test_cases WHERE project_id = $1 GROUP BY suite ORDER BY suite"#,
        project
    )
    .fetch_all(&state.pool)
    .await?;
    let owners = sqlx::query_as!(
        FacetValue,
        r#"SELECT coalesce(owner, 'unassigned') AS "value!", count(*) AS "count!"
           FROM test_cases WHERE project_id = $1 GROUP BY owner ORDER BY owner NULLS LAST"#,
        project
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(TestFacets {
        statuses,
        suites,
        owners,
    }))
}

/// 404 unless the test belongs to the project.
async fn ensure_test<'e>(db: impl PgExecutor<'e>, project: i32, test_id: i64) -> ApiResult<()> {
    sqlx::query_scalar!(
        "SELECT id FROM test_cases WHERE id = $1 AND project_id = $2",
        test_id,
        project
    )
    .fetch_optional(db)
    .await?
    .map(|_| ())
    .ok_or_else(|| ApiError::not_found(format!("No test {test_id} in this project.")))
}

#[derive(Serialize)]
pub struct TestStatsDto {
    runs: i32,
    flips: i32,
    flip_rate: f64,
    flip_ci_low: f64,
    flip_ci_high: f64,
    evidence_pairs: i32,
    failures: i32,
    reruns_caused: i32,
    ci_ms_lost: i64,
    avg_duration_ms: i32,
    last_flip_at: Option<DateTime<Utc>>,
    last_flip_sha: Option<String>,
}

#[derive(Serialize)]
pub struct BrokenInfo {
    since_run_id: i64,
    since_sha: String,
    since_at: DateTime<Utc>,
    consecutive_failures: i32,
}

#[derive(Serialize)]
pub struct HistoryCell {
    run_id: i64,
    sha: String,
    branch: String,
    started_at: DateTime<Utc>,
    cell: String,
}

#[derive(Serialize)]
pub struct TestDetail {
    id: i64,
    suite: String,
    name: String,
    status: String,
    owner: Option<String>,
    window_days: u16,
    first_seen_at: DateTime<Utc>,
    stats: TestStatsDto,
    broken: Option<BrokenInfo>,
    quarantine: Option<QuarantineItem>,
    history: Vec<HistoryCell>,
}

/// `GET /api/v1/projects/{p}/tests/{testId}`
pub async fn detail(
    State(state): State<AppState>,
    ApiPath((slug, test_id)): ApiPath<(String, i64)>,
    ApiQuery(q): ApiQuery<WindowQuery>,
) -> ApiResult<Json<TestDetail>> {
    let window = q.window()?;
    let project = project_id(&state.pool, &slug).await?;
    let t = sqlx::query!(
        r#"SELECT tc.id, tc.suite, tc.name, tc.owner, tc.first_seen_at,
                  ts.status, ts.runs, ts.flips, ts.flip_rate, ts.flip_ci_low, ts.flip_ci_high,
                  ts.evidence_pairs, ts.failures, ts.reruns_caused, ts.ci_ms_lost, ts.avg_duration_ms,
                  ts.last_flip_at, ts.last_flip_sha
           FROM test_cases tc
           JOIN test_stats ts ON ts.test_case_id = tc.id AND ts.window_days = $3
           WHERE tc.id = $1 AND tc.project_id = $2"#,
        test_id,
        project,
        window.days()
    )
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| ApiError::not_found(format!("No test {test_id} in this project.")))?;

    let streaks = sqlx::query!(
        r#"SELECT b.from_run_id, b.to_run_id, b.first_sha, b.failures, r.started_at
           FROM broken_streaks b JOIN runs r ON r.id = b.from_run_id
           WHERE b.test_case_id = $1 ORDER BY b.from_run_id"#,
        test_id
    )
    .fetch_all(&state.pool)
    .await?;
    let broken = if t.status == "broken" {
        streaks
            .iter()
            .rev()
            .find(|s| s.to_run_id.is_none())
            .map(|s| BrokenInfo {
                since_run_id: s.from_run_id,
                since_sha: s.first_sha.clone(),
                since_at: s.started_at,
                consecutive_failures: s.failures,
            })
    } else {
        None
    };
    let mut index = StreakIndex::default();
    for s in &streaks {
        index.insert(test_id, s.from_run_id, s.to_run_id);
    }

    let filter = QuarantineFilter::OpenForTest(test_id);
    let quarantine = load_quarantines(&state.pool, project, &filter)
        .await?
        .into_iter()
        .next();

    let results = sqlx::query!(
        r#"SELECT r.run_id, r.attempt, r.outcome, r.quarantined, ru.sha, ru.branch, ru.started_at
           FROM results r JOIN runs ru ON ru.id = r.run_id
           WHERE r.test_case_id = $1
             AND r.run_id IN (SELECT DISTINCT run_id FROM results WHERE test_case_id = $1
                              ORDER BY run_id DESC LIMIT $2)
           ORDER BY ru.started_at, r.run_id, r.attempt"#,
        test_id,
        HISTORY_RUNS
    )
    .fetch_all(&state.pool)
    .await?;
    let mut history: Vec<HistoryCell> = Vec::new();
    let mut cell = CellBuilder::default();
    for (i, r) in results.iter().enumerate() {
        cell.push(
            Outcome::from_code(r.outcome),
            index.is_broken(test_id, r.run_id),
            r.quarantined,
        );
        let last_of_run = results.get(i + 1).is_none_or(|n| n.run_id != r.run_id);
        if last_of_run {
            history.push(HistoryCell {
                run_id: r.run_id,
                sha: r.sha.clone(),
                branch: r.branch.clone(),
                started_at: r.started_at,
                cell: cell.finish(),
            });
            cell = CellBuilder::default();
        }
    }

    Ok(Json(TestDetail {
        id: t.id,
        suite: t.suite,
        name: t.name,
        status: t.status,
        owner: t.owner,
        window_days: window.0,
        first_seen_at: t.first_seen_at,
        stats: TestStatsDto {
            runs: t.runs,
            flips: t.flips,
            flip_rate: t.flip_rate,
            flip_ci_low: t.flip_ci_low,
            flip_ci_high: t.flip_ci_high,
            evidence_pairs: t.evidence_pairs,
            failures: t.failures,
            reruns_caused: t.reruns_caused,
            ci_ms_lost: t.ci_ms_lost,
            avg_duration_ms: t.avg_duration_ms,
            last_flip_at: t.last_flip_at,
            last_flip_sha: t.last_flip_sha,
        },
        broken,
        quarantine,
        history,
    }))
}

#[derive(Serialize)]
pub struct TestPatch {
    owner: Option<String>,
}

/// `PATCH /api/v1/projects/{p}/tests/{testId}`: `{owner: string | null}` (key required).
pub async fn update(
    State(state): State<AppState>,
    ApiPath((slug, test_id)): ApiPath<(String, i64)>,
    ApiJson(body): ApiJson<Value>,
) -> ApiResult<Json<TestPatch>> {
    let owner = match body.get("owner") {
        Some(Value::Null) => None,
        Some(Value::String(s)) => {
            let s = s.trim();
            if s.is_empty() {
                None
            } else if s.chars().count() > 64 {
                return Err(ApiError::invalid("owner", "must be at most 64 characters"));
            } else {
                Some(s.to_string())
            }
        }
        Some(_) => return Err(ApiError::invalid("owner", "must be a string or null")),
        None => return Err(ApiError::invalid("owner", "is required (null clears it)")),
    };
    let project = project_id(&state.pool, &slug).await?;
    let updated = sqlx::query_scalar!(
        "UPDATE test_cases SET owner = $3 WHERE id = $1 AND project_id = $2 RETURNING owner",
        test_id,
        project,
        owner
    )
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| ApiError::not_found(format!("No test {test_id} in this project.")))?;
    Ok(Json(TestPatch { owner: updated }))
}

#[derive(Serialize)]
pub struct EvidenceSide {
    run_id: i64,
    ci_run_id: String,
    attempt: i16,
    at: DateTime<Utc>,
    duration_ms: i32,
}

#[derive(Serialize)]
pub struct EvidencePair {
    sha: String,
    branch: String,
    attempts: u32,
    pass: EvidenceSide,
    fail: EvidenceSide,
}

#[derive(Serialize)]
pub struct EvidenceList {
    total: usize,
    items: Vec<EvidencePair>,
}

/// `GET /api/v1/projects/{p}/tests/{testId}/evidence`: engine::evidence_pairs over the window.
pub async fn evidence(
    State(state): State<AppState>,
    ApiPath((slug, test_id)): ApiPath<(String, i64)>,
    ApiQuery(q): ApiQuery<WindowQuery>,
) -> ApiResult<Json<EvidenceList>> {
    let window = q.window()?;
    let project = project_id(&state.pool, &slug).await?;
    ensure_test(&state.pool, project, test_id).await?;
    let rows = sqlx::query!(
        r#"SELECT r.run_id, r.attempt, r.outcome, r.duration_ms, ru.sha, ru.branch, ru.ci_run_id,
                  coalesce(ra.received_at, ru.started_at) AS "at!"
           FROM results r
           JOIN runs ru ON ru.id = r.run_id
           LEFT JOIN run_attempts ra ON ra.run_id = r.run_id AND ra.attempt = r.attempt
           WHERE r.test_case_id = $1 AND ru.started_at > now() - make_interval(days => $2::int)
           ORDER BY ru.started_at, r.run_id, r.attempt"#,
        test_id,
        i32::from(window.days())
    )
    .fetch_all(&state.pool)
    .await?;
    let refs: Vec<AttemptRef<'_>> = rows
        .iter()
        .map(|r| AttemptRef {
            run_id: r.run_id,
            attempt: r.attempt,
            sha: &r.sha,
            outcome: Outcome::from_code(r.outcome),
        })
        .collect();
    let pairs = engine::evidence_pairs(&refs);
    let side = |i: usize| {
        let r = &rows[i];
        EvidenceSide {
            run_id: r.run_id,
            ci_run_id: r.ci_run_id.clone(),
            attempt: r.attempt,
            at: r.at,
            duration_ms: r.duration_ms,
        }
    };
    let items = pairs
        .iter()
        .take(MAX_EVIDENCE)
        .map(|p| EvidencePair {
            sha: p.sha.clone(),
            branch: rows[p.fail].branch.clone(),
            attempts: p.attempts,
            pass: side(p.pass),
            fail: side(p.fail),
        })
        .collect();
    Ok(Json(EvidenceList {
        total: pairs.len(),
        items,
    }))
}

#[derive(Serialize)]
pub struct FailureGroup {
    id: i64,
    normalized: String,
    count: i64,
    last_seen_at: DateTime<Utc>,
    sample_message: String,
    sample_stack: String,
}

#[derive(Serialize)]
pub struct FailureGroupList {
    items: Vec<FailureGroup>,
}

/// `GET /api/v1/projects/{p}/tests/{testId}/failure-groups`
pub async fn failure_groups(
    State(state): State<AppState>,
    ApiPath((slug, test_id)): ApiPath<(String, i64)>,
    ApiQuery(q): ApiQuery<WindowQuery>,
) -> ApiResult<Json<FailureGroupList>> {
    let window = q.window()?;
    let project = project_id(&state.pool, &slug).await?;
    ensure_test(&state.pool, project, test_id).await?;
    let items = sqlx::query_as!(
        FailureGroup,
        r#"SELECT fm.id, fm.normalized, count(*) AS "count!", max(ru.started_at) AS "last_seen_at!",
                  fm.sample_message, fm.sample_stack
           FROM results r
           JOIN runs ru ON ru.id = r.run_id
           JOIN failure_messages fm ON fm.id = r.failure_message_id
           WHERE r.test_case_id = $1 AND r.failure_message_id IS NOT NULL
             AND ru.started_at > now() - make_interval(days => $2::int)
           GROUP BY fm.id
           ORDER BY count(*) DESC, max(ru.started_at) DESC"#,
        test_id,
        i32::from(window.days())
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(FailureGroupList { items }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_parsing() {
        let f = parse_filter(Some(
            "status=flaky&status=quarantined&owner=unassigned&owner=maya&q=50%25_off&sort=name",
        ))
        .unwrap();
        assert!(f.any_status && f.quarantined);
        assert_eq!(f.statuses, ["flaky"]);
        assert!(f.any_owner && f.unassigned);
        assert_eq!(f.owners, ["maya"]);
        assert_eq!(f.q.as_deref(), Some("%50\\%\\_off%"));
        assert_eq!((f.offset, f.limit), (0, 100));
        assert!(parse_filter(Some("status=nope")).is_err());
        assert!(parse_filter(Some("sort=random")).is_err());
        assert!(parse_filter(Some("limit=500")).is_err());
    }
}
