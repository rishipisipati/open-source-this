//! Shared queries: program/blueprint, bank items with effective stats, enemies,
//! attempt finalisation, analysis cache and bank-stat refresh.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};

use crate::engine::analysis::{analyse, Analysis, AnalysisAttempt, AnalysisInput, AnalysisItem};
use crate::engine::bank::{BankItem, BlueprintSpec, DomainSpec, Enemies};
use crate::engine::{self, ItemStatus, OptionLabel};
use crate::error::{AppError, ApiResult};
use crate::http::AppState;

#[derive(Debug, Clone)]
pub struct Program {
    pub name: String,
    pub form_length: i32,
    pub default_cut_score: i32,
    pub target_p_min: f64,
    pub target_p_max: f64,
    pub kr20_target: f64,
    pub max_exposure: i32,
    pub min_n_for_stats: i32,
}

#[derive(Debug, Clone)]
pub struct DomainRow {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub weight_bp: i32,
    pub position: i16,
    pub prior_p: f64,
    pub prior_r_pb: f64,
}

pub async fn program(conn: &mut PgConnection) -> ApiResult<Program> {
    let p = sqlx::query_as!(
        Program,
        "SELECT name, form_length, default_cut_score, target_p_min, target_p_max, kr20_target, max_exposure, min_n_for_stats
         FROM program WHERE id = 1"
    )
    .fetch_optional(conn)
    .await?;
    p.ok_or_else(|| AppError::Unavailable("program is not configured".into()))
}

pub async fn domains(conn: &mut PgConnection) -> ApiResult<Vec<DomainRow>> {
    Ok(sqlx::query_as!(DomainRow, "SELECT id, code, name, weight_bp, position, prior_p, prior_r_pb FROM domains ORDER BY position")
        .fetch_all(conn)
        .await?)
}

pub async fn blueprint_spec(conn: &mut PgConnection) -> ApiResult<(Program, BlueprintSpec)> {
    let p = program(&mut *conn).await?;
    let d = domains(&mut *conn).await?;
    let spec = BlueprintSpec {
        domains: d
            .into_iter()
            .map(|d| DomainSpec {
                id: d.id,
                name: d.name,
                weight_bp: d.weight_bp,
                position: d.position,
                prior_p: d.prior_p,
                prior_r_pb: d.prior_r_pb,
            })
            .collect(),
        target_p_min: p.target_p_min,
        target_p_max: p.target_p_max,
        kr20_target: p.kr20_target,
        max_exposure: i64::from(p.max_exposure),
    };
    Ok((p, spec))
}

/// Bank items with effective stats (pooled history, or domain priors when n < min_n_for_stats).
/// `ids = None` loads the whole bank.
pub async fn bank_items(conn: &mut PgConnection, ids: Option<&[i64]>) -> ApiResult<HashMap<i64, BankItem>> {
    let ids_vec: Option<Vec<i64>> = ids.map(<[i64]>::to_vec);
    let rows = sqlx::query!(
        r#"SELECT i.id, i.code AS "code!", i.domain_id, i.status,
                  COALESCE(s.n, 0) AS "n!",
                  (COALESCE(s.n, 0) < p.min_n_for_stats OR s.p IS NULL) AS "estimated!",
                  CASE WHEN COALESCE(s.n, 0) >= p.min_n_for_stats AND s.p IS NOT NULL THEN s.p ELSE d.prior_p END AS "p!",
                  CASE WHEN COALESCE(s.n, 0) >= p.min_n_for_stats AND s.r_pb IS NOT NULL THEN s.r_pb ELSE d.prior_r_pb END AS "r_pb!"
           FROM items i
           JOIN domains d ON d.id = i.domain_id
           CROSS JOIN program p
           LEFT JOIN item_bank_stats s ON s.item_id = i.id
           WHERE $1::bigint[] IS NULL OR i.id = ANY($1)"#,
        ids_vec.as_deref()
    )
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            (
                r.id,
                BankItem {
                    id: r.id,
                    code: r.code,
                    domain_id: r.domain_id,
                    status: ItemStatus::parse(&r.status).unwrap_or(ItemStatus::Draft),
                    p: r.p,
                    r_pb: r.r_pb,
                    estimated: r.estimated,
                    exposure: i64::from(r.n),
                },
            )
        })
        .collect())
}

/// Enemy pairs touching any of `ids` (None = all pairs).
pub async fn enemies(conn: &mut PgConnection, ids: Option<&[i64]>) -> ApiResult<Enemies> {
    let ids_vec: Option<Vec<i64>> = ids.map(<[i64]>::to_vec);
    let rows = sqlx::query!(
        "SELECT item_lo, item_hi FROM enemy_pairs WHERE $1::bigint[] IS NULL OR item_lo = ANY($1) OR item_hi = ANY($1)",
        ids_vec.as_deref()
    )
    .fetch_all(conn)
    .await?;
    Ok(Enemies::new(rows.into_iter().map(|r| (r.item_lo, r.item_hi))))
}

/// Frozen copy of an item taken at publish time (form_items.snapshot).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub stem: String,
    pub options: Vec<SnapshotOption>,
    pub key: String,
    pub domain_id: i64,
    pub level: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotOption {
    pub label: String,
    pub text: String,
}

pub fn parse_snapshot(v: Option<serde_json::Value>) -> ApiResult<Snapshot> {
    let v = v.ok_or_else(|| AppError::internal("published form item without snapshot"))?;
    serde_json::from_value(v).map_err(AppError::internal)
}

// ---------------------------------------------------------------------------------------------
// Attempts

/// Grade and close one open attempt (idempotent: does nothing if already submitted).
/// Returns the form id when the attempt was closed by this call.
pub async fn finalize_attempt(conn: &mut PgConnection, attempt_id: i64, reason: &str, submitted_at: DateTime<Utc>) -> ApiResult<Option<i64>> {
    // Own transaction (a savepoint when the caller is already in one) so the row lock covers grading.
    let mut tx = sqlx::Connection::begin(&mut *conn).await?;
    let open = sqlx::query_scalar!("SELECT id FROM attempts WHERE id = $1 AND submitted_at IS NULL FOR UPDATE", attempt_id)
        .fetch_optional(&mut *tx)
        .await?;
    if open.is_none() {
        return Ok(None);
    }
    let rows = sqlx::query!(
        r#"SELECT fi.position, fi.snapshot->>'key' AS key, r.choice, f.cut_score, f.id AS form_id
           FROM attempts a
           JOIN forms f ON f.id = a.form_id
           JOIN form_items fi ON fi.form_id = a.form_id
           LEFT JOIN responses r ON r.attempt_id = a.id AND r.position = fi.position
           WHERE a.id = $1 AND a.submitted_at IS NULL
           ORDER BY fi.position"#,
        attempt_id
    )
    .fetch_all(&mut *tx)
    .await?;
    let Some(first) = rows.first() else { return Ok(None) };
    let (cut, form_id) = (first.cut_score, first.form_id);
    let keys: Vec<OptionLabel> = rows.iter().map(|r| r.key.as_deref().and_then(OptionLabel::parse).unwrap_or(OptionLabel::A)).collect();
    let choices: Vec<Option<OptionLabel>> = rows.iter().map(|r| r.choice.as_deref().and_then(OptionLabel::parse)).collect();
    let score = engine::score(&keys, &choices);
    let passed = engine::passed(score, cut);
    let done = sqlx::query!(
        "UPDATE attempts SET submitted_at = $2, submit_reason = $3, score = $4, passed = $5 WHERE id = $1 AND submitted_at IS NULL",
        attempt_id,
        submitted_at,
        reason,
        score,
        passed
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((done.rows_affected() == 1).then_some(form_id))
}

/// Close every open attempt whose deadline (+5 s grace) has passed. Returns affected form ids.
pub async fn finalize_expired(pool: &PgPool) -> ApiResult<Vec<i64>> {
    let now = Utc::now();
    let ids = sqlx::query!(
        "SELECT id, deadline_at FROM attempts WHERE submitted_at IS NULL AND deadline_at < $1::timestamptz - interval '5 seconds' ORDER BY deadline_at LIMIT 1000",
        now
    )
    .fetch_all(pool)
    .await?;
    let mut forms = Vec::new();
    for r in ids {
        let mut tx = pool.begin().await?;
        if let Some(f) = finalize_attempt(&mut tx, r.id, "timeout", r.deadline_at).await? {
            if !forms.contains(&f) {
                forms.push(f);
            }
        }
        tx.commit().await?;
    }
    Ok(forms)
}

// ---------------------------------------------------------------------------------------------
// Analysis cache and bank stats refresh

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedAnalysis {
    pub computed_at: DateTime<Utc>,
    pub analysis: Analysis,
}

/// Analysis of a published form (all sittings when `sitting_id == 0`), from the fingerprinted
/// cache or recomputed (single-flight per form/sitting). Recomputing the all-sittings analysis
/// also rewrites `item_form_stats`, which feeds the bank.
pub async fn form_analysis(st: &AppState, form_id: i64, sitting_id: i64, form_name: &str, sitting_name: Option<&str>) -> ApiResult<CachedAnalysis> {
    if let Some(hit) = cached(st, form_id, sitting_id).await? {
        return Ok(hit);
    }
    let lock = st.analysis_lock((form_id, sitting_id));
    let _guard = lock.lock().await;
    if let Some(hit) = cached(st, form_id, sitting_id).await? {
        return Ok(hit);
    }
    let mut conn = st.pool.acquire().await?;
    let (prog, _) = blueprint_spec(&mut conn).await?;
    let form = sqlx::query!("SELECT length, cut_score FROM forms WHERE id = $1", form_id).fetch_one(&mut *conn).await?;
    let items = sqlx::query!(
        r#"SELECT position, item_id, snapshot->>'key' AS key FROM form_items WHERE form_id = $1 ORDER BY position"#,
        form_id
    )
    .fetch_all(&mut *conn)
    .await?;
    let fp = fingerprint(&mut conn, form_id, sitting_id).await?;
    let rows = sqlx::query!(
        r#"SELECT a.id, r.position AS "position?", r.choice
           FROM attempts a
           JOIN candidates c ON c.id = a.candidate_id
           LEFT JOIN responses r ON r.attempt_id = a.id
           WHERE a.form_id = $1 AND a.submitted_at IS NOT NULL AND a.submitted_at <= $3
             AND ($2::bigint = 0 OR c.sitting_id = $2)
           ORDER BY a.id"#,
        form_id,
        sitting_id,
        fp.1.unwrap_or_else(Utc::now)
    )
    .fetch_all(&mut *conn)
    .await?;
    let k = items.len();
    let pos_index: HashMap<i32, usize> = items.iter().enumerate().map(|(i, r)| (r.position, i)).collect();
    let mut attempts: Vec<AnalysisAttempt> = Vec::new();
    for r in rows {
        if attempts.last().map(|a| a.attempt_id) != Some(r.id) {
            attempts.push(AnalysisAttempt { attempt_id: r.id, choices: vec![None; k] });
        }
        if let (Some(pos), Some(last)) = (r.position, attempts.last_mut()) {
            if let Some(&i) = pos_index.get(&i32::from(pos)) {
                last.choices[i] = r.choice.as_deref().and_then(OptionLabel::parse);
            }
        }
    }
    let source = match sitting_name {
        Some(s) => format!("{form_name}, {s}"),
        None => format!("{form_name}, all sittings"),
    };
    let input = AnalysisInput {
        source,
        length: form.length,
        cut: form.cut_score,
        kr20_target: prog.kr20_target,
        items: items
            .iter()
            .map(|r| AnalysisItem {
                item_id: r.item_id,
                position: r.position,
                key: r.key.as_deref().and_then(OptionLabel::parse).unwrap_or(OptionLabel::A),
            })
            .collect(),
        attempts,
    };
    let analysis = tokio::task::spawn_blocking(move || analyse(&input)).await.map_err(AppError::internal)?;
    let cached = CachedAnalysis { computed_at: Utc::now(), analysis };
    let payload = serde_json::to_value(&cached).map_err(AppError::internal)?;
    let mut tx = st.pool.begin().await?;
    sqlx::query!(
        "INSERT INTO form_analysis_cache (form_id, sitting_id, attempts_n, last_submitted_at, payload, computed_at)
         VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT (form_id, sitting_id) DO UPDATE
         SET attempts_n = EXCLUDED.attempts_n, last_submitted_at = EXCLUDED.last_submitted_at,
             payload = EXCLUDED.payload, computed_at = EXCLUDED.computed_at",
        form_id,
        sitting_id,
        fp.0,
        fp.1,
        payload,
        cached.computed_at
    )
    .execute(&mut *tx)
    .await?;
    if sitting_id == 0 {
        let ids: Vec<i64> = cached.analysis.items.iter().map(|i| i.item_id).collect();
        let ns: Vec<i32> = cached.analysis.items.iter().map(|i| i.n as i32).collect();
        let ps: Vec<Option<f64>> = cached.analysis.items.iter().map(|i| i.p.value).collect();
        let rs: Vec<Option<f64>> = cached.analysis.items.iter().map(|i| i.r_pb.value).collect();
        sqlx::query!(
            "INSERT INTO item_form_stats (item_id, form_id, n, p, r_pb, computed_at)
             SELECT u.item_id, $2, u.n, u.p, u.r_pb, $6
             FROM UNNEST($1::bigint[], $3::int[], $4::float8[], $5::float8[]) AS u(item_id, n, p, r_pb)
             ON CONFLICT (item_id, form_id) DO UPDATE
             SET n = EXCLUDED.n, p = EXCLUDED.p, r_pb = EXCLUDED.r_pb, computed_at = EXCLUDED.computed_at",
            &ids,
            form_id,
            &ns,
            &ps as &[Option<f64>],
            &rs as &[Option<f64>],
            cached.computed_at
        )
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(cached)
}

async fn fingerprint(conn: &mut PgConnection, form_id: i64, sitting_id: i64) -> ApiResult<(i32, Option<DateTime<Utc>>)> {
    let r = sqlx::query!(
        r#"SELECT count(*)::int AS "n!", max(a.submitted_at) AS last
           FROM attempts a JOIN candidates c ON c.id = a.candidate_id
           WHERE a.form_id = $1 AND a.submitted_at IS NOT NULL AND ($2::bigint = 0 OR c.sitting_id = $2)"#,
        form_id,
        sitting_id
    )
    .fetch_one(conn)
    .await?;
    Ok((r.n, r.last))
}

async fn cached(st: &AppState, form_id: i64, sitting_id: i64) -> ApiResult<Option<CachedAnalysis>> {
    let mut conn = st.pool.acquire().await?;
    let fp = fingerprint(&mut conn, form_id, sitting_id).await?;
    let row = sqlx::query!(
        "SELECT attempts_n, last_submitted_at, payload FROM form_analysis_cache WHERE form_id = $1 AND sitting_id = $2",
        form_id,
        sitting_id
    )
    .fetch_optional(&mut *conn)
    .await?;
    Ok(row.and_then(|r| {
        if r.attempts_n == fp.0 && r.last_submitted_at == fp.1 {
            serde_json::from_value::<CachedAnalysis>(r.payload).ok()
        } else {
            None
        }
    }))
}

/// Recompute a form's all-sittings analysis (and therefore its bank stats) if stale.
pub async fn refresh_form_stats(st: &AppState, form_id: i64) -> ApiResult<()> {
    let name = sqlx::query_scalar!("SELECT name FROM forms WHERE id = $1 AND status = 'published'", form_id).fetch_optional(&st.pool).await?;
    if let Some(name) = name {
        form_analysis(st, form_id, 0, &name, None).await?;
    }
    Ok(())
}

/// Fire-and-forget bank-stat refresh after a submission.
pub fn spawn_refresh(st: &AppState, form_id: i64) {
    let st = st.clone();
    tokio::spawn(async move {
        if let Err(e) = refresh_form_stats(&st, form_id).await {
            tracing::warn!(form_id, error = %e, "bank stats refresh failed");
        }
    });
}
