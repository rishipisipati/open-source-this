//! Append-only audit events.

use serde_json::Value;
use uuid::Uuid;

use crate::error::{current_request_id, ApiResult};

pub struct Event<'a> {
    pub actor_id: Option<Uuid>,
    pub actor_display: Option<&'a str>,
    pub action: &'a str,
    pub target_kind: &'a str,
    pub target_id: Option<Uuid>,
    pub target_display: &'a str,
    pub summary: String,
    pub detail: Value,
}

pub async fn record<'e, E: sqlx::PgExecutor<'e>>(db: E, ev: Event<'_>) -> ApiResult<()> {
    sqlx::query!(
        "INSERT INTO audit_events (actor_id, actor_display, action, target_kind, target_id, target_display, summary, detail, request_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        ev.actor_id,
        ev.actor_display,
        ev.action,
        ev.target_kind,
        ev.target_id,
        ev.target_display,
        ev.summary,
        ev.detail,
        current_request_id()
    )
    .execute(db)
    .await?;
    Ok(())
}

/// warn = label and rule changes; danger = access.blocked and auth.login_failed.
pub fn severity(action: &str) -> &'static str {
    match action {
        "label.set" | "label.clear" | "label_rule.update" => "warn",
        "access.blocked" | "auth.login_failed" => "danger",
        _ => "normal",
    }
}

pub const ACTIONS: [&str; 21] = [
    "auth.login",
    "auth.login_failed",
    "auth.logout",
    "item.upload",
    "item.create_folder",
    "item.rename",
    "item.trash",
    "item.download",
    "grant.create",
    "grant.update",
    "grant.delete",
    "label.set",
    "label.clear",
    "label_rule.update",
    "link.create",
    "link.revoke",
    "link.open",
    "access.blocked",
    "agent.create",
    "agent.query",
    "source.scan",
];
