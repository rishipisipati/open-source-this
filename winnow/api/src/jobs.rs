//! Background jobs: in-process Tokio tasks with a `jobs` row for progress (polled by the UI).
//! At most one queued/running job per (matter, kind), checked under a row lock on the matter.

use serde_json::Value;
use sqlx::PgPool;
use std::future::Future;

use crate::error::{AppError, AppResult};

pub const JOB_JSON: &str = "json_build_object('id', j.id, 'kind', j.kind, 'status', j.status, 'progress_done', j.progress_done, \
    'progress_total', j.progress_total, 'message', j.message, 'error', j.error, 'created_at', j.created_at, 'started_at', j.started_at, \
    'finished_at', j.finished_at, 'result_id', CASE j.kind WHEN 'production' THEN (SELECT p.id FROM productions p WHERE p.job_id = j.id LIMIT 1) \
      WHEN 'train' THEN (SELECT r.id FROM model_runs r WHERE r.job_id = j.id LIMIT 1) ELSE NULL END)";

pub async fn get(pool: &PgPool, matter_id: i64, id: i64) -> AppResult<Option<Value>> {
    Ok(sqlx::query_scalar(&format!(
        "SELECT {JOB_JSON} FROM jobs j WHERE j.id = $1 AND j.matter_id = $2"
    ))
    .bind(id)
    .bind(matter_id)
    .fetch_optional(pool)
    .await?)
}

/// Insert a queued job; 409 when one of the same kind is queued or running for the matter.
pub async fn create(
    conn: &mut sqlx::PgConnection,
    matter_id: i64,
    kind: &str,
    user_id: Option<i64>,
) -> AppResult<i64> {
    sqlx::query("SELECT id FROM matters WHERE id = $1 FOR UPDATE")
        .bind(matter_id)
        .execute(&mut *conn)
        .await?;
    let busy: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM jobs WHERE matter_id = $1 AND kind = $2 AND status IN ('queued', 'running'))")
        .bind(matter_id)
        .bind(kind)
        .fetch_one(&mut *conn)
        .await?;
    if busy {
        return Err(AppError::conflict(
            "job-running",
            "Already running",
            format!("A {kind} job is already running for this matter."),
        ));
    }
    Ok(sqlx::query_scalar(
        "INSERT INTO jobs (matter_id, kind, created_by) VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(matter_id)
    .bind(kind)
    .bind(user_id)
    .fetch_one(&mut *conn)
    .await?)
}

pub async fn create_pool(
    pool: &PgPool,
    matter_id: i64,
    kind: &str,
    user_id: Option<i64>,
) -> AppResult<i64> {
    let mut tx = pool.begin().await?;
    let id = create(&mut tx, matter_id, kind, user_id).await?;
    tx.commit().await?;
    Ok(id)
}

/// Throttled progress update (callers decide the cadence).
pub async fn progress(pool: &PgPool, id: i64, done: i64, total: i64) {
    let r = sqlx::query("UPDATE jobs SET progress_done = $2, progress_total = $3 WHERE id = $1")
        .bind(id)
        .bind(done.clamp(0, i64::from(i32::MAX)) as i32)
        .bind(total.clamp(0, i64::from(i32::MAX)) as i32)
        .execute(pool)
        .await;
    if let Err(e) = r {
        tracing::warn!(job_id = id, error = %e, "job progress update failed");
    }
}

/// Run `work` in the background, marking the job running -> succeeded/failed. `work` returns a
/// short message (ids/counts only).
pub fn spawn<F>(pool: PgPool, id: i64, work: F)
where
    F: Future<Output = AppResult<String>> + Send + 'static,
{
    tokio::spawn(async move {
        let _ = sqlx::query("UPDATE jobs SET status = 'running', started_at = now() WHERE id = $1")
            .bind(id)
            .execute(&pool)
            .await;
        let res = work.await;
        let (status, msg, err) = match res {
            Ok(m) => ("succeeded", Some(m), None),
            Err(e) => {
                tracing::warn!(job_id = id, error = %e, "job failed");
                (
                    "failed",
                    None,
                    Some(match e {
                        AppError::Internal(_) => "The job failed; see the server log.".to_string(),
                        other => other.to_string(),
                    }),
                )
            }
        };
        let r = sqlx::query(
            "UPDATE jobs SET status = $2, message = COALESCE($3, message), error = $4, finished_at = now(), \
               progress_done = CASE WHEN $2 = 'succeeded' THEN GREATEST(progress_total, progress_done) ELSE progress_done END, \
               progress_total = GREATEST(progress_total, progress_done) WHERE id = $1",
        )
        .bind(id)
        .bind(status)
        .bind(msg)
        .bind(err)
        .execute(&pool)
        .await;
        if let Err(e) = r {
            tracing::error!(job_id = id, error = %e, "job completion update failed");
        }
    });
}

/// Startup recovery: jobs left queued/running by a previous process are failed.
pub async fn recover(pool: &PgPool) -> AppResult<()> {
    let n = sqlx::query("UPDATE jobs SET status = 'failed', error = 'interrupted by restart', finished_at = now() WHERE status IN ('queued', 'running')")
        .execute(pool)
        .await?
        .rows_affected();
    sqlx::query("UPDATE productions SET status = 'failed' WHERE status = 'building'")
        .execute(pool)
        .await?;
    if n > 0 {
        tracing::warn!(jobs = n, "marked interrupted jobs failed");
    }
    Ok(())
}
