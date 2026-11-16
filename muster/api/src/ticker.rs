//! Background ticker: offline detection, stale run results, rollout progression, coalesced
//! fleet deltas and hourly retention pruning.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use time::OffsetDateTime;
use uuid::Uuid;

use crate::error::AppResult;
use crate::events::StreamEvent;
use crate::models::{Rollout, RunStatus};
use crate::state::AppState;

const PRUNE_EVERY: Duration = Duration::from_secs(3600);
const PRUNE_BATCH: i64 = 10_000;

#[derive(Default)]
pub struct TickerState {
    rollouts: HashMap<Uuid, Rollout>,
    last_prune: Option<Instant>,
}

pub async fn run(state: AppState) {
    let mut interval = tokio::time::interval(Duration::from_secs(state.config.tick_seconds));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut ctx = TickerState::default();
    loop {
        interval.tick().await;
        if let Err(e) = tick(&state, &mut ctx).await {
            tracing::error!(error = ?e, "ticker pass failed");
        }
    }
}

pub async fn tick(state: &AppState, ctx: &mut TickerState) -> AppResult<()> {
    mark_offline(state).await?;
    fail_stale_runs(state).await?;
    crate::patches::advance_rollouts(state, &mut ctx.rollouts).await?;
    crate::fleet::emit_delta(state).await?;
    if ctx.last_prune.is_none_or(|t| t.elapsed() >= PRUNE_EVERY) {
        ctx.last_prune = Some(Instant::now());
        prune(state).await?;
    }
    Ok(())
}

async fn mark_offline(state: &AppState) -> AppResult<()> {
    let cutoff = OffsetDateTime::now_utc() - time::Duration::seconds(state.config.offline_after_seconds());
    let ids = sqlx::query_scalar!(
        "UPDATE devices SET status = 'offline' WHERE status <> 'offline' AND (last_seen IS NULL OR last_seen < $1) RETURNING id",
        cutoff
    )
    .fetch_all(&state.db)
    .await?;
    if !ids.is_empty() {
        tracing::info!(count = ids.len(), "devices went offline");
        state.events.mark_dirty(ids);
    }
    Ok(())
}

/// Queued > 10 min (never picked up) fail with "device offline"; dispatched but silent > 15 min
/// fail with "no result".
async fn fail_stale_runs(state: &AppState) -> AppResult<()> {
    let rows = sqlx::query!(
        r#"UPDATE run_results SET status = 'failed', finished_at = now(),
               stderr = CASE WHEN status = 'queued'
                             THEN 'device offline: no check-in within 10 minutes'
                             ELSE 'no result from device within 15 minutes' END
           WHERE (status = 'queued' AND queued_at < now() - interval '10 minutes')
              OR (status = 'running' AND dispatched_at < now() - interval '15 minutes')
           RETURNING run_id, device_id"#
    )
    .fetch_all(&state.db)
    .await?;
    // One count query per affected run, not per failed row.
    let mut counts: HashMap<Uuid, crate::models::RunStatusCounts> = HashMap::new();
    for r in rows {
        let status_counts = match counts.get(&r.run_id) {
            Some(c) => c.clone(),
            None => {
                let c = crate::runs::status_counts(&state.db, r.run_id).await?;
                counts.insert(r.run_id, c.clone());
                c
            }
        };
        state.events.publish(|seq| StreamEvent::RunResult {
            seq,
            run_id: r.run_id,
            device_id: r.device_id,
            status: RunStatus::Failed,
            exit_code: None,
            status_counts,
        });
    }
    Ok(())
}

/// Delete samples older than 24 h and expired sessions, in batches so no statement runs long.
pub async fn prune(state: &AppState) -> AppResult<u64> {
    let mut total = 0;
    loop {
        let n = sqlx::query!(
            r#"DELETE FROM samples WHERE ctid IN (
                   SELECT ctid FROM samples WHERE ts < now() - interval '24 hours' LIMIT $1)"#,
            PRUNE_BATCH
        )
        .execute(&state.db)
        .await?
        .rows_affected();
        total += n;
        if n < PRUNE_BATCH as u64 {
            break;
        }
    }
    let sessions = sqlx::query!("DELETE FROM sessions WHERE expires_at < now() OR absolute_expires_at < now()")
        .execute(&state.db)
        .await?
        .rows_affected();
    if total > 0 || sessions > 0 {
        tracing::info!(samples = total, sessions, "pruned");
    }
    Ok(total)
}
