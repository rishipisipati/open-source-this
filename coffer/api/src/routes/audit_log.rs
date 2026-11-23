//! Audit log (admin).

use axum::extract::{RawQuery, State};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::*;
use crate::audit::{severity, ACTIONS};
use crate::auth::Ctx;
use crate::dto::{AuditEvent, AuditPage, PrincipalRef};
use crate::error::Problem;
use crate::util::{decode_cursor, encode_cursor};

const TOTAL_CAP: i64 = 10_000;

#[derive(Serialize, Deserialize)]
struct Cursor {
    t: DateTime<Utc>,
    i: Uuid,
}

#[derive(Default)]
struct Filters {
    actions: Vec<String>,
    actor: Option<Uuid>,
    from: Option<DateTime<Utc>>,
    to: Option<DateTime<Utc>>,
    cursor: Option<Cursor>,
    limit: i64,
}

fn parse(raw: Option<String>) -> ApiResult<Filters> {
    let mut f = Filters { limit: 100, ..Default::default() };
    let raw = raw.unwrap_or_default();
    for (k, v) in form_urlencoded::parse(raw.as_bytes()) {
        let ts = |v: &str| v.parse::<DateTime<Utc>>().map_err(|_| ApiError::validation(format!("{k} must be an RFC 3339 timestamp.")));
        match k.as_ref() {
            "action" => {
                if !ACTIONS.contains(&v.as_ref()) {
                    return Err(ApiError::validation(format!("Unknown action {v}.")));
                }
                f.actions.push(v.into_owned());
            }
            "actor_id" => f.actor = Some(Uuid::parse_str(&v).map_err(|_| ApiError::validation("actor_id must be a UUID."))?),
            "from" => f.from = Some(ts(&v)?),
            "to" => f.to = Some(ts(&v)?),
            "cursor" if v.len() <= 512 => f.cursor = Some(decode_cursor(&v)?),
            "cursor" => return Err(ApiError::validation("Invalid cursor.")),
            "limit" => f.limit = v.parse().map_err(|_| ApiError::validation("limit must be a number."))?,
            _ => {}
        }
    }
    if f.actions.len() > 30 {
        return Err(ApiError::validation("At most 30 actions."));
    }
    if !(1..=200).contains(&f.limit) {
        return Err(ApiError::validation("limit must be between 1 and 200."));
    }
    Ok(f)
}

#[utoipa::path(get, path = "/audit", operation_id = "listAuditEvents",
    params(
        ("action" = Option<Vec<String>>, Query, description = "Repeat to select several."),
        ("actor_id" = Option<Uuid>, Query),
        ("from" = Option<DateTime<Utc>>, Query, description = "Inclusive."),
        ("to" = Option<DateTime<Utc>>, Query, description = "Exclusive."),
        ("cursor" = Option<String>, Query),
        ("limit" = Option<i64>, Query)),
    responses((status = 200, body = AuditPage), (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn list_audit_events(State(state): State<AppState>, ctx: Ctx, RawQuery(raw): RawQuery) -> ApiResult<axum::Json<AuditPage>> {
    ctx.require_admin()?;
    let f = parse(raw)?;
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM (
             SELECT 1 FROM audit_events
             WHERE (cardinality($1::text[]) = 0 OR action = ANY($1)) AND ($2::uuid IS NULL OR actor_id = $2)
               AND ($3::timestamptz IS NULL OR occurred_at >= $3) AND ($4::timestamptz IS NULL OR occurred_at < $4)
             LIMIT $5) t"#,
        &f.actions,
        f.actor,
        f.from,
        f.to,
        TOTAL_CAP + 1
    )
    .fetch_one(&state.db)
    .await?;
    let rows = sqlx::query!(
        r#"SELECT e.id, e.occurred_at, e.actor_id, coalesce(e.actor_display, p.name) AS actor_name,
                  p.kind AS "actor_kind?: PrincipalKind", coalesce(u.is_external, false) AS "actor_external!",
                  e.action, e.target_kind, e.target_id, e.target_display, e.summary, e.detail
           FROM audit_events e
           LEFT JOIN principals p ON p.id = e.actor_id
           LEFT JOIN users u ON u.principal_id = e.actor_id
           WHERE (cardinality($1::text[]) = 0 OR e.action = ANY($1)) AND ($2::uuid IS NULL OR e.actor_id = $2)
             AND ($3::timestamptz IS NULL OR e.occurred_at >= $3) AND ($4::timestamptz IS NULL OR e.occurred_at < $4)
             AND ($5::timestamptz IS NULL OR (e.occurred_at, e.id) < ($5, $6))
           ORDER BY e.occurred_at DESC, e.id DESC
           LIMIT $7"#,
        &f.actions,
        f.actor,
        f.from,
        f.to,
        f.cursor.as_ref().map(|c| c.t),
        f.cursor.as_ref().map(|c| c.i).unwrap_or_default(),
        f.limit + 1
    )
    .fetch_all(&state.db)
    .await?;
    let more = rows.len() as i64 > f.limit;
    let events: Vec<AuditEvent> = rows
        .into_iter()
        .take(f.limit as usize)
        .map(|r| AuditEvent {
            id: r.id,
            occurred_at: r.occurred_at,
            actor: match (r.actor_id, r.actor_kind) {
                (Some(id), Some(kind)) => {
                    Some(PrincipalRef { id, kind, name: r.actor_name.unwrap_or_default(), external: r.actor_external })
                }
                _ => None,
            },
            severity: severity(&r.action).into(),
            action: r.action,
            target_kind: r.target_kind,
            target_id: r.target_id,
            target_display: r.target_display,
            summary: r.summary,
            detail: r.detail,
        })
        .collect();
    let next_cursor = if more { events.last().map(|e| encode_cursor(&Cursor { t: e.occurred_at, i: e.id })) } else { None };
    Ok(axum::Json(AuditPage { events, next_cursor, total: total.min(TOTAL_CAP), total_is_lower_bound: total > TOTAL_CAP }))
}
