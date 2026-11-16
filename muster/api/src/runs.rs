//! Script runs: create (queue one job per device), list, detail and per-device output.

use std::collections::HashSet;

use axum::extract::State;
use axum::http::StatusCode;
use axum::{Extension, Json};
use serde::Deserialize;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{AppError, AppResult, Problem};
use crate::extract::{
    cursor_ts, cursor_uuid, decode_cursor, encode_cursor, fmt_ts, page_limit, tail, ApiJson, ApiPath, ApiQuery,
};
use crate::models::{
    Language, Page, RunCreate, RunDetail, RunOutput, RunResultRow, RunStatus, RunStatusCounts, RunSummary,
};
use crate::state::AppState;

struct SummaryRow {
    id: Uuid,
    script_id: Uuid,
    script_name: String,
    created_by: String,
    created_at: OffsetDateTime,
    target_count: i64,
    queued: i64,
    running: i64,
    succeeded: i64,
    failed: i64,
}

impl SummaryRow {
    fn into_summary(self) -> RunSummary {
        let status_counts = RunStatusCounts {
            queued: self.queued,
            running: self.running,
            succeeded: self.succeeded,
            failed: self.failed,
        };
        RunSummary {
            id: self.id,
            script_id: self.script_id,
            script_name: self.script_name,
            created_by: self.created_by,
            created_at: self.created_at,
            target_count: self.target_count,
            finished: status_counts.queued == 0 && status_counts.running == 0,
            status_counts,
        }
    }
}

async fn summaries(
    db: &PgPool,
    only: Option<Uuid>,
    before: Option<(OffsetDateTime, Uuid)>,
    limit: i64,
) -> AppResult<Vec<RunSummary>> {
    let (b_ts, b_id) = before.map_or((None, None), |(t, i)| (Some(t), Some(i)));
    let rows = sqlx::query_as!(
        SummaryRow,
        r#"SELECT r.id, r.script_id, r.script_name, u.display_name AS created_by, r.created_at,
                  count(rr.id) AS "target_count!",
                  count(*) FILTER (WHERE rr.status = 'queued') AS "queued!",
                  count(*) FILTER (WHERE rr.status = 'running') AS "running!",
                  count(*) FILTER (WHERE rr.status = 'succeeded') AS "succeeded!",
                  count(*) FILTER (WHERE rr.status = 'failed') AS "failed!"
           FROM runs r
           JOIN users u ON u.id = r.created_by
           LEFT JOIN run_results rr ON rr.run_id = r.id
           WHERE ($1::uuid IS NULL OR r.id = $1)
             AND ($2::timestamptz IS NULL OR (r.created_at, r.id) < ($2, $3::uuid))
           GROUP BY r.id, u.display_name
           ORDER BY r.created_at DESC, r.id DESC
           LIMIT $4"#,
        only,
        b_ts,
        b_id,
        limit
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(SummaryRow::into_summary).collect())
}

pub async fn status_counts(db: &PgPool, run_id: Uuid) -> AppResult<RunStatusCounts> {
    let r = sqlx::query!(
        r#"SELECT count(*) FILTER (WHERE status = 'queued') AS "queued!",
                  count(*) FILTER (WHERE status = 'running') AS "running!",
                  count(*) FILTER (WHERE status = 'succeeded') AS "succeeded!",
                  count(*) FILTER (WHERE status = 'failed') AS "failed!"
           FROM run_results WHERE run_id = $1"#,
        run_id
    )
    .fetch_one(db)
    .await?;
    Ok(RunStatusCounts { queued: r.queued, running: r.running, succeeded: r.succeeded, failed: r.failed })
}

fn not_found(id: Uuid) -> AppError {
    AppError::NotFound(format!("No run with id {id}."))
}

#[derive(Debug, Deserialize)]
pub struct PageQuery {
    pub cursor: Option<String>,
    pub limit: Option<i64>,
}

#[utoipa::path(get, path = "/api/runs", tag = "automation", operation_id = "listRuns",
    params(("cursor" = Option<String>, Query, description = "Keyset cursor"),
           ("limit" = Option<i64>, Query, description = "Page size 1..500, default 50")),
    responses((status = 200, description = "Runs page.", body = Page<RunSummary>),
              (status = 401, description = "No valid session.", body = Problem)))]
pub async fn list(
    State(state): State<AppState>,
    ApiQuery(q): ApiQuery<PageQuery>,
) -> AppResult<Json<Page<RunSummary>>> {
    let limit = page_limit(q.limit)?;
    let before = match q.cursor.as_deref() {
        Some(c) => {
            let p = decode_cursor(c, 2)?;
            Some((cursor_ts(&p[0])?, cursor_uuid(&p[1])?))
        }
        None => None,
    };
    let mut items = summaries(&state.db, None, before, limit + 1).await?;
    let total = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM runs"#).fetch_one(&state.db).await?;
    let next_cursor = if items.len() as i64 > limit {
        items.truncate(limit as usize);
        items.last().map(|r| encode_cursor(&[fmt_ts(r.created_at), r.id.to_string()]))
    } else {
        None
    };
    Ok(Json(Page { items, next_cursor, total }))
}

#[utoipa::path(post, path = "/api/runs", tag = "automation", operation_id = "createRun",
    request_body = RunCreate,
    responses((status = 201, description = "Run created.", body = RunSummary),
              (status = 401, description = "No valid session.", body = Problem),
              (status = 403, description = "Bad origin.", body = Problem),
              (status = 404, description = "Script or device not found.", body = Problem),
              (status = 422, description = "Validation failed.", body = Problem)))]
pub async fn create(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    ApiJson(body): ApiJson<RunCreate>,
) -> AppResult<(StatusCode, Json<RunSummary>)> {
    if body.device_ids.is_empty() || body.device_ids.len() > 500 {
        return Err(AppError::validation("device_ids", "Select between 1 and 500 devices."));
    }
    let unique: HashSet<Uuid> = body.device_ids.iter().copied().collect();
    if unique.len() != body.device_ids.len() {
        return Err(AppError::validation("device_ids", "Each device can be selected only once."));
    }
    let mut tx = state.db.begin().await?;
    let script = sqlx::query!("SELECT name, language, body FROM scripts WHERE id = $1", body.script_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("No script with id {}.", body.script_id)))?;
    let found = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM devices WHERE id = ANY($1)"#, &body.device_ids)
        .fetch_one(&mut *tx)
        .await?;
    if found != body.device_ids.len() as i64 {
        let missing = body.device_ids.len() as i64 - found;
        return Err(AppError::NotFound(format!(
            "{missing} of the selected devices no longer exist. Refresh the device list and try again."
        )));
    }
    let run_id = sqlx::query_scalar!(
        "INSERT INTO runs (script_id, script_name, language, body, created_by) VALUES ($1, $2, $3, $4, $5) RETURNING id",
        body.script_id,
        script.name,
        script.language,
        script.body,
        user.user_id
    )
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query!(
        "INSERT INTO run_results (run_id, device_id) SELECT $1, d FROM UNNEST($2::uuid[]) AS t(d)",
        run_id,
        &body.device_ids
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    state.nudge_devices(&body.device_ids);
    tracing::info!(%run_id, targets = body.device_ids.len(), script = %script.name, "run created");
    let summary =
        summaries(&state.db, Some(run_id), None, 1).await?.into_iter().next().ok_or_else(|| not_found(run_id))?;
    Ok((StatusCode::CREATED, Json(summary)))
}

#[utoipa::path(get, path = "/api/runs/{run_id}", tag = "automation", operation_id = "getRun",
    params(("run_id" = Uuid, Path, description = "Run id")),
    responses((status = 200, description = "Run detail.", body = RunDetail),
              (status = 401, description = "No valid session.", body = Problem),
              (status = 404, description = "Not found.", body = Problem)))]
pub async fn detail(State(state): State<AppState>, ApiPath(id): ApiPath<Uuid>) -> AppResult<Json<RunDetail>> {
    let summary = summaries(&state.db, Some(id), None, 1).await?.into_iter().next().ok_or_else(|| not_found(id))?;
    let language = sqlx::query_scalar!(r#"SELECT language AS "language: Language" FROM runs WHERE id = $1"#, id)
        .fetch_one(&state.db)
        .await?;
    let rows = sqlx::query!(
        r#"SELECT rr.device_id, d.hostname, rr.status AS "status: RunStatus", rr.exit_code, rr.started_at,
                  rr.finished_at, rr.stderr
           FROM run_results rr JOIN devices d ON d.id = rr.device_id
           WHERE rr.run_id = $1 ORDER BY d.hostname"#,
        id
    )
    .fetch_all(&state.db)
    .await?;
    let results = rows
        .into_iter()
        .map(|r| RunResultRow {
            device_id: r.device_id,
            hostname: r.hostname,
            status: r.status,
            exit_code: r.exit_code,
            started_at: r.started_at,
            finished_at: r.finished_at,
            duration_ms: match (r.started_at, r.finished_at) {
                (Some(s), Some(f)) => Some((f - s).whole_milliseconds().max(0) as i64),
                _ => None,
            },
            stderr_tail: (r.status == RunStatus::Failed && !r.stderr.is_empty()).then(|| tail(&r.stderr, 500)),
        })
        .collect();
    Ok(Json(RunDetail { summary, language, results }))
}

#[utoipa::path(get, path = "/api/runs/{run_id}/results/{device_id}", tag = "automation", operation_id = "getRunOutput",
    params(("run_id" = Uuid, Path, description = "Run id"), ("device_id" = Uuid, Path, description = "Device id")),
    responses((status = 200, description = "Output.", body = RunOutput),
              (status = 401, description = "No valid session.", body = Problem),
              (status = 404, description = "Not found.", body = Problem)))]
pub async fn output(
    State(state): State<AppState>,
    ApiPath((run_id, device_id)): ApiPath<(Uuid, Uuid)>,
) -> AppResult<Json<RunOutput>> {
    let out = sqlx::query_as!(
        RunOutput,
        r#"SELECT rr.run_id, rr.device_id, d.hostname, rr.status AS "status: RunStatus", rr.exit_code,
                  rr.stdout, rr.stderr, rr.truncated
           FROM run_results rr JOIN devices d ON d.id = rr.device_id
           WHERE rr.run_id = $1 AND rr.device_id = $2"#,
        run_id,
        device_id
    )
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("This device is not part of that run.".into()))?;
    Ok(Json(out))
}
