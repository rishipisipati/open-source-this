//! Overview + sign-in audit events.

use crate::auth::AdminUser;
use crate::dto::{cursor, limit, PolicyRef, Ref};
use crate::error::AppResult;
use crate::extract::ApiQuery;
use crate::routes::policies::{policy_summaries, PolicySummary};
use crate::state::AppState;
use axum::extract::State;
use axum::Json;
use chrono::{DateTime, Utc};
use lintel_policy::{DecisionReason, Outcome, Platform, Risk, Trace};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct OverviewCounts {
    pub users: i64,
    pub groups: i64,
    pub apps: i64,
    pub policies: i64,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct HourBucket {
    pub hour_start: DateTime<Utc>,
    pub allow: i64,
    pub mfa: i64,
    pub deny: i64,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Overview {
    pub counts: OverviewCounts,
    pub signins_24h: Vec<HourBucket>,
    pub pending_drafts: Vec<PolicySummary>,
}

#[utoipa::path(get, path = "/api/v1/overview", tag = "overview",
    responses((status = 200, body = Overview), (status = 401, body = crate::error::Problem)))]
pub async fn overview(State(st): State<AppState>, _a: AdminUser) -> AppResult<Json<Overview>> {
    let c = sqlx::query!(
        r#"SELECT (SELECT count(*) FROM users) AS "users!", (SELECT count(*) FROM groups) AS "groups!",
                  (SELECT count(*) FROM apps) AS "apps!", (SELECT count(*) FROM policies) AS "policies!""#
    )
    .fetch_one(&st.pool)
    .await?;
    let buckets = sqlx::query!(
        r#"SELECT h.hour_start AS "hour_start!",
                  count(e.id) FILTER (WHERE e.outcome = 'allow') AS "allow!",
                  count(e.id) FILTER (WHERE e.outcome = 'mfa') AS "mfa!",
                  count(e.id) FILTER (WHERE e.outcome = 'deny') AS "deny!"
           FROM generate_series(date_trunc('hour', now()) - interval '23 hours', date_trunc('hour', now()), interval '1 hour') AS h(hour_start)
           LEFT JOIN audit_events e ON e.type = 'signin' AND e.occurred_at >= h.hour_start AND e.occurred_at < h.hour_start + interval '1 hour'
           GROUP BY h.hour_start ORDER BY h.hour_start"#
    )
    .fetch_all(&st.pool)
    .await?;
    let pending_drafts = policy_summaries(&st.pool).await?.into_iter().filter(|p| p.draft_change_count > 0).collect();
    Ok(Json(Overview {
        counts: OverviewCounts { users: c.users, groups: c.groups, apps: c.apps, policies: c.policies },
        signins_24h: buckets
            .into_iter()
            .map(|b| HourBucket { hour_start: b.hour_start, allow: b.allow, mfa: b.mfa, deny: b.deny })
            .collect(),
        pending_drafts,
    }))
}

#[derive(Debug, Deserialize)]
pub struct AuditQuery {
    pub user_id: Option<Uuid>,
    pub outcome: Option<Outcome>,
    pub limit: Option<i64>,
    pub cursor: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SigninContext {
    #[schema(required = true)]
    pub zone_name: Option<String>,
    pub country: Option<String>,
    pub platform: Option<Platform>,
    pub risk: Option<Risk>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AuditEvent {
    pub id: Uuid,
    pub occurred_at: DateTime<Utc>,
    pub user: Ref,
    pub app: Ref,
    #[schema(value_type = Outcome)]
    pub outcome: String,
    #[schema(value_type = DecisionReason)]
    pub reason: String,
    pub policy: PolicyRef,
    #[schema(required = true)]
    pub matched_rule_name: Option<String>,
    pub context: SigninContext,
    #[schema(value_type = Trace)]
    pub trace: serde_json::Value,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AuditEventPage {
    pub items: Vec<AuditEvent>,
    #[schema(required = true)]
    pub next_cursor: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct AuditCursor {
    t: DateTime<Utc>,
    id: Uuid,
}

fn ctx_str(v: &serde_json::Value, k: &str) -> Option<String> {
    v.get(k).and_then(|x| x.as_str()).map(str::to_string)
}

#[utoipa::path(get, path = "/api/v1/audit-events", tag = "audit",
    params(("user_id" = Option<Uuid>, Query), ("outcome" = Option<Outcome>, Query), ("limit" = Option<i64>, Query), ("cursor" = Option<String>, Query)),
    responses((status = 200, body = AuditEventPage), (status = 422, body = crate::error::Problem)))]
pub async fn list_audit_events(
    State(st): State<AppState>,
    _a: AdminUser,
    ApiQuery(q): ApiQuery<AuditQuery>,
) -> AppResult<Json<AuditEventPage>> {
    let lim = limit(q.limit)?;
    let cur: Option<AuditCursor> = cursor::decode(q.cursor.as_deref())?;
    let outcome = q.outcome.map(|o| o.as_str().to_string());
    let rows = sqlx::query!(
        r#"SELECT e.id, e.occurred_at, e.user_id, u.display_name AS "user_name?", e.app_id, a.display_name AS "app_name?",
                  e.outcome, e.reason, e.policy_id, p.name AS "policy_name?", e.policy_version, e.matched_rule_name, e.context, e.trace
           FROM audit_events e
           LEFT JOIN users u ON u.id = e.user_id
           LEFT JOIN apps a ON a.id = e.app_id
           LEFT JOIN policies p ON p.id = e.policy_id
           WHERE e.type = 'signin'
             AND ($1::uuid IS NULL OR e.user_id = $1)
             AND ($2::text IS NULL OR e.outcome = $2)
             AND ($3::timestamptz IS NULL OR (e.occurred_at, e.id) < ($3, $4::uuid))
           ORDER BY e.occurred_at DESC, e.id DESC
           LIMIT $5"#,
        q.user_id,
        outcome,
        cur.as_ref().map(|c| c.t),
        cur.as_ref().map(|c| c.id),
        lim + 1
    )
    .fetch_all(&st.pool)
    .await?;
    let has_more = rows.len() as i64 > lim;
    let mut items: Vec<AuditEvent> = rows
        .into_iter()
        .take(lim as usize)
        .map(|r| {
            let ctx = r.context.unwrap_or(serde_json::Value::Null);
            AuditEvent {
                id: r.id,
                occurred_at: r.occurred_at,
                user: Ref { id: r.user_id.unwrap_or_default(), display_name: r.user_name.unwrap_or_default() },
                app: Ref { id: r.app_id.unwrap_or_default(), display_name: r.app_name.unwrap_or_default() },
                outcome: r.outcome.unwrap_or_default(),
                reason: r.reason.unwrap_or_default(),
                policy: PolicyRef {
                    id: r.policy_id.unwrap_or_default(),
                    name: r.policy_name.unwrap_or_default(),
                    version: r.policy_version,
                },
                matched_rule_name: r.matched_rule_name,
                context: SigninContext {
                    zone_name: ctx_str(&ctx, "zone_name"),
                    country: ctx_str(&ctx, "country"),
                    platform: ctx_str(&ctx, "platform").and_then(|p| Platform::parse(&p)),
                    risk: ctx_str(&ctx, "risk").and_then(|r| Risk::parse(&r)),
                },
                trace: r.trace.unwrap_or(serde_json::Value::Null),
            }
        })
        .collect();
    let next_cursor = if has_more {
        items.last().map(|l| cursor::encode(&AuditCursor { t: l.occurred_at, id: l.id }))
    } else {
        None
    };
    items.shrink_to_fit();
    Ok(Json(AuditEventPage { items, next_cursor }))
}
