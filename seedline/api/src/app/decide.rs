//! Use-case: a user approves, rejects or reverts one sample request (one transaction).

use chrono::{DateTime, Utc};
use sqlx::PgConnection;

use crate::domain::rules::evaluate;
use crate::domain::stage::{transition, Stage};
use crate::error::{AppError, AppResult};
use crate::store;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DecisionKind {
    Approve,
    Reject,
    Revert,
}

pub struct Actor<'a> {
    pub user_id: i64,
    pub display_name: &'a str,
}

/// Applies the decision; returns the new status. 404 if missing, 409 on wrong state / no stock.
pub async fn decide(
    conn: &mut PgConnection,
    id: i64,
    kind: DecisionKind,
    actor: &Actor<'_>,
    at: DateTime<Utc>,
) -> AppResult<String> {
    let row =
        store::requests::lock(conn, id).await?.ok_or_else(|| AppError::NotFound(format!("Request {id} does not exist.")))?;
    if row.status == "shipped" {
        return Err(AppError::Conflict(format!("Request {id} is shipped and can no longer be changed.")));
    }
    match kind {
        DecisionKind::Approve | DecisionKind::Reject => {
            if row.status != "pending" {
                return Err(AppError::Conflict(format!("Request {id} is already {}.", row.status)));
            }
            let approve = kind == DecisionKind::Approve;
            if approve && !store::requests::take_stock(conn, row.product_id).await? {
                return Err(AppError::Conflict(format!("No sample stock left for request {id}'s product.")));
            }
            // record what the live rules said at decision time
            let req = store::requests::list(conn, &Default::default(), None, Some(1), Some(id)).await?;
            let live = store::rules::live(conn).await?;
            let trace = match (req.first(), live) {
                (Some(r), Some(l)) => evaluate(&l.rules, &r.snapshot, Some(l.version)).verdict,
                (Some(r), None) => evaluate(&[], &r.snapshot, None).verdict,
                (None, _) => return Err(AppError::NotFound(format!("Request {id} does not exist."))),
            };
            let trace_json = serde_json::to_value(&trace).map_err(AppError::internal)?;
            let status = if approve { "approved" } else { "rejected" };
            let at = at.max(row.requested_at);
            if !store::requests::decide_by_user(conn, id, status, actor.user_id, at, &trace_json).await? {
                return Err(AppError::Conflict(format!("Request {id} changed concurrently; reload and retry.")));
            }
            let stage = if approve { Stage::SampleApproved } else { Stage::Rejected };
            move_stage(conn, row.creator_id, stage, at, actor).await?;
            Ok(status.to_string())
        }
        DecisionKind::Revert => {
            if row.status == "pending" {
                return Err(AppError::Conflict(format!("Request {id} is pending; there is nothing to undo.")));
            }
            if !store::requests::revert(conn, id, &row.status).await? {
                return Err(AppError::Conflict(format!("Request {id} changed concurrently; reload and retry.")));
            }
            if row.status == "approved" {
                store::requests::return_stock(conn, row.product_id).await?;
            }
            Ok("pending".to_string())
        }
    }
}

async fn move_stage(
    conn: &mut PgConnection,
    creator_id: i64,
    stage: Stage,
    at: DateTime<Utc>,
    actor: &Actor<'_>,
) -> AppResult<()> {
    let Some(cur) = store::creators::lock_stage(conn, creator_id).await? else { return Ok(()) };
    let cur = Stage::parse(&cur).unwrap_or(Stage::Prospect);
    if let Some(next) = transition(cur, stage) {
        let mut b = store::sim::StageBatch::default();
        b.push(creator_id, next, at, Some(actor.user_id), actor.display_name);
        store::sim::apply_stage_events(conn, &b).await?;
    }
    Ok(())
}

/// Manual stage change from the CRM (any stage allowed); appends a timeline event.
pub async fn set_stage(
    conn: &mut PgConnection,
    creator_id: i64,
    stage: Stage,
    at: DateTime<Utc>,
    actor: &Actor<'_>,
) -> AppResult<()> {
    let cur = store::creators::lock_stage(conn, creator_id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Creator {creator_id} does not exist.")))?;
    if cur != stage.as_str() {
        let mut b = store::sim::StageBatch::default();
        b.push(creator_id, stage, at, Some(actor.user_id), actor.display_name);
        store::sim::apply_stage_events(conn, &b).await?;
    }
    Ok(())
}
