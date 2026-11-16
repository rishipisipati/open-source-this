//! Alert inbox, explanation and triage (ack / resolve / reopen).

use axum::extract::State;
use axum::{Extension, Json};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{is_unique_violation, AppError, AppResult, Problem};
use crate::events::StreamEvent;
use crate::extract::{
    cursor_ts, cursor_uuid, decode_cursor, encode_cursor, fmt_ts, like_pattern, page_limit, ApiPath, ApiQuery,
};
use crate::models::{
    AlertDetail, AlertEventKind, AlertRule, AlertState, AlertSummary, Comparator, EvidencePoint, Hysteresis, Metric,
    Page, ResolvedBy, Severity, TimelineEntry,
};
use crate::monitors::{hysteresis_prefix, rule_text};
use crate::state::AppState;

pub async fn fetch_summaries(db: &PgPool, ids: &[Uuid]) -> AppResult<Vec<AlertSummary>> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let rows = sqlx::query_as!(
        AlertSummary,
        r#"SELECT a.id, a.device_id, d.hostname, d.client_id, c.name AS client_name, a.monitor_id, a.monitor_name,
                  a.metric AS "metric: Metric", a.severity AS "severity: Severity", a.state AS "state: AlertState",
                  a.opened_at, a.acknowledged_at, a.resolved_at, a.resolved_by AS "resolved_by: ResolvedBy", a.last_value
           FROM alerts a JOIN devices d ON d.id = a.device_id JOIN clients c ON c.id = d.client_id
           WHERE a.id = ANY($1)"#,
        ids
    )
    .fetch_all(db)
    .await?;
    Ok(rows)
}

async fn fetch_summary(db: &PgPool, id: Uuid) -> AppResult<AlertSummary> {
    fetch_summaries(db, &[id]).await?.into_iter().next().ok_or_else(|| not_found(id))
}

fn not_found(id: Uuid) -> AppError {
    AppError::NotFound(format!("No alert with id {id}."))
}

/// Open and acknowledged alerts for a device, severity then age.
pub async fn open_for_device(db: &PgPool, device_id: Uuid) -> AppResult<Vec<AlertSummary>> {
    let rows = sqlx::query_as!(
        AlertSummary,
        r#"SELECT a.id, a.device_id, d.hostname, d.client_id, c.name AS client_name, a.monitor_id, a.monitor_name,
                  a.metric AS "metric: Metric", a.severity AS "severity: Severity", a.state AS "state: AlertState",
                  a.opened_at, a.acknowledged_at, a.resolved_at, a.resolved_by AS "resolved_by: ResolvedBy", a.last_value
           FROM alerts a JOIN devices d ON d.id = a.device_id JOIN clients c ON c.id = d.client_id
           WHERE a.device_id = $1 AND a.state <> 'resolved'
           ORDER BY CASE a.severity WHEN 'critical' THEN 0 WHEN 'warning' THEN 1 ELSE 2 END, a.opened_at DESC"#,
        device_id
    )
    .fetch_all(db)
    .await?;
    Ok(rows)
}

/// Re-derive online/degraded after alert changes (offline stays offline until the next check-in).
pub async fn refresh_device_status(conn: &mut PgConnection, device_id: Uuid) -> AppResult<()> {
    sqlx::query!(
        r#"UPDATE devices SET status = CASE
               WHEN status = 'offline' THEN 'offline'
               WHEN EXISTS (SELECT 1 FROM alerts WHERE device_id = $1 AND state <> 'resolved'
                            AND severity IN ('critical', 'warning')) THEN 'degraded'
               ELSE 'online' END
           WHERE id = $1"#,
        device_id
    )
    .execute(conn)
    .await?;
    Ok(())
}

#[utoipa::path(get, path = "/api/alerts", tag = "alerts", operation_id = "listAlerts",
    params(
        ("state" = Option<Vec<AlertState>>, Query, description = "Repeatable. Default open."),
        ("severity" = Option<Vec<Severity>>, Query, description = "Repeatable."),
        ("client_id" = Option<Uuid>, Query, description = "Client filter"),
        ("q" = Option<String>, Query, description = "Hostname or monitor name substring."),
        ("cursor" = Option<String>, Query, description = "Keyset cursor"),
        ("limit" = Option<i64>, Query, description = "Page size 1..500, default 50"),
    ),
    responses((status = 200, description = "Alerts page.", body = Page<AlertSummary>),
              (status = 401, description = "No valid session.", body = Problem),
              (status = 422, description = "Validation failed.", body = Problem)))]
pub async fn list(
    State(state): State<AppState>,
    ApiQuery(params): ApiQuery<Vec<(String, String)>>,
) -> AppResult<Json<Page<AlertSummary>>> {
    let mut states: Vec<String> = Vec::new();
    let mut severities: Vec<String> = Vec::new();
    let mut client_id = None;
    let mut q = None;
    let mut cursor = None;
    let mut limit = None;
    for (k, v) in &params {
        match k.as_str() {
            "state" => {
                let s = AlertState::parse(v)
                    .ok_or_else(|| AppError::validation("state", "Use open, acknowledged or resolved."))?;
                states.push(s.as_str().into());
            }
            "severity" => {
                let s = Severity::parse(v)
                    .ok_or_else(|| AppError::validation("severity", "Use critical, warning or info."))?;
                severities.push(s.as_str().into());
            }
            "client_id" => {
                client_id = Some(Uuid::parse_str(v).map_err(|_| AppError::validation("client_id", "Not a valid id."))?)
            }
            "q" => q = Some(v.trim().to_string()).filter(|s| !s.is_empty()),
            "cursor" => cursor = Some(v.clone()),
            "limit" => {
                limit = Some(
                    v.parse::<i64>().map_err(|_| AppError::validation("limit", "Enter a number between 1 and 500."))?,
                )
            }
            _ => {}
        }
    }
    if states.is_empty() {
        states.push("open".into());
    }
    let limit = page_limit(limit)?;
    if q.as_ref().is_some_and(|s| s.chars().count() > 64) {
        return Err(AppError::validation("q", "Use at most 64 characters."));
    }
    let pattern = q.as_deref().map(like_pattern);
    let sev = if severities.is_empty() { None } else { Some(severities) };
    let (c_rank, c_ts, c_id) = match cursor.as_deref() {
        Some(c) => {
            let p = decode_cursor(c, 3)?;
            let rank: i32 =
                p[0].parse().map_err(|_| AppError::validation("cursor", "This page link is no longer valid."))?;
            (Some(rank), Some(cursor_ts(&p[1])?), Some(cursor_uuid(&p[2])?))
        }
        None => (None, None, None),
    };
    let mut items = sqlx::query_as!(
        AlertSummary,
        r#"SELECT a.id, a.device_id, d.hostname, d.client_id, c.name AS client_name, a.monitor_id, a.monitor_name,
                  a.metric AS "metric: Metric", a.severity AS "severity: Severity", a.state AS "state: AlertState",
                  a.opened_at, a.acknowledged_at, a.resolved_at, a.resolved_by AS "resolved_by: ResolvedBy", a.last_value
           FROM alerts a JOIN devices d ON d.id = a.device_id JOIN clients c ON c.id = d.client_id
           WHERE a.state = ANY($1)
             AND ($2::text[] IS NULL OR a.severity = ANY($2))
             AND ($3::uuid IS NULL OR d.client_id = $3)
             AND ($4::text IS NULL OR d.hostname ILIKE $4 ESCAPE '\' OR a.monitor_name ILIKE $4 ESCAPE '\')
             AND ($5::int4 IS NULL
                  OR (CASE a.severity WHEN 'critical' THEN 0 WHEN 'warning' THEN 1 ELSE 2 END) > $5
                  OR ((CASE a.severity WHEN 'critical' THEN 0 WHEN 'warning' THEN 1 ELSE 2 END) = $5
                      AND (a.opened_at < $6 OR (a.opened_at = $6 AND a.id < $7))))
           ORDER BY CASE a.severity WHEN 'critical' THEN 0 WHEN 'warning' THEN 1 ELSE 2 END, a.opened_at DESC, a.id DESC
           LIMIT $8"#,
        &states,
        sev.as_deref(),
        client_id,
        pattern,
        c_rank,
        c_ts,
        c_id,
        limit + 1
    )
    .fetch_all(&state.db)
    .await?;
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM alerts a JOIN devices d ON d.id = a.device_id
           WHERE a.state = ANY($1)
             AND ($2::text[] IS NULL OR a.severity = ANY($2))
             AND ($3::uuid IS NULL OR d.client_id = $3)
             AND ($4::text IS NULL OR d.hostname ILIKE $4 ESCAPE '\' OR a.monitor_name ILIKE $4 ESCAPE '\')"#,
        &states,
        sev.as_deref(),
        client_id,
        pattern
    )
    .fetch_one(&state.db)
    .await?;
    let next_cursor = if items.len() as i64 > limit {
        items.truncate(limit as usize);
        items.last().map(|a| encode_cursor(&[a.severity.rank().to_string(), fmt_ts(a.opened_at), a.id.to_string()]))
    } else {
        None
    };
    Ok(Json(Page { items, next_cursor, total }))
}

#[utoipa::path(get, path = "/api/alerts/{alert_id}", tag = "alerts", operation_id = "getAlert",
    params(("alert_id" = Uuid, Path, description = "Alert id")),
    responses((status = 200, description = "Alert detail.", body = AlertDetail),
              (status = 401, description = "No valid session.", body = Problem),
              (status = 404, description = "Not found.", body = Problem)))]
pub async fn detail(State(state): State<AppState>, ApiPath(id): ApiPath<Uuid>) -> AppResult<Json<AlertDetail>> {
    let summary = fetch_summary(&state.db, id).await?;
    let snap = sqlx::query!(
        r#"SELECT a.comparator AS "comparator: Comparator", a.threshold, a.breach_count, a.clear_count,
                  u.display_name AS "resolver?", ms.consecutive_healthy AS "healthy?"
           FROM alerts a
           LEFT JOIN users u ON u.id = a.resolved_by_user
           LEFT JOIN monitor_state ms ON ms.device_id = a.device_id AND ms.monitor_id = a.monitor_id
           WHERE a.id = $1"#,
        id
    )
    .fetch_one(&state.db)
    .await?;
    let prefix = hysteresis_prefix(snap.breach_count, snap.clear_count);
    let (healthy, suffix) = match (summary.state, summary.resolved_by) {
        (AlertState::Resolved, Some(ResolvedBy::Auto)) => {
            (snap.clear_count, format!("Resolved automatically after {} healthy samples.", snap.clear_count))
        }
        (AlertState::Resolved, _) => {
            (0, format!("Resolved manually by {}.", snap.resolver.as_deref().unwrap_or("a technician")))
        }
        _ => {
            let h = snap.healthy.unwrap_or(0).clamp(0, snap.clear_count);
            (h, format!("Currently {h} of {} healthy.", snap.clear_count))
        }
    };
    let evidence = sqlx::query_as!(
        EvidencePoint,
        "SELECT ts, value, breached FROM alert_evidence WHERE alert_id = $1 ORDER BY ts",
        id
    )
    .fetch_all(&state.db)
    .await?;
    let timeline = sqlx::query_as!(
        TimelineEntry,
        r#"SELECT e.at, e.kind AS "kind: AlertEventKind", COALESCE(u.display_name, 'auto') AS "actor!"
           FROM alert_events e LEFT JOIN users u ON u.id = e.actor_user
           WHERE e.alert_id = $1 ORDER BY e.at, e.id"#,
        id
    )
    .fetch_all(&state.db)
    .await?;
    let rule = AlertRule {
        metric: summary.metric,
        comparator: snap.comparator,
        threshold: snap.threshold,
        breach_count: snap.breach_count,
        clear_count: snap.clear_count,
        text: rule_text(summary.metric, snap.comparator, snap.threshold, snap.breach_count),
    };
    let hysteresis = Hysteresis {
        breach_count: snap.breach_count,
        clear_count: snap.clear_count,
        consecutive_healthy: healthy,
        text: format!("{prefix} {suffix}"),
    };
    Ok(Json(AlertDetail { summary, rule, hysteresis, evidence, timeline }))
}

struct Locked {
    device_id: Uuid,
    monitor_id: Uuid,
    state: AlertState,
    resolved_by: Option<ResolvedBy>,
}

/// Lock the alert's device row first (same order as ingest), then the alert row.
async fn lock_alert(conn: &mut PgConnection, id: Uuid) -> AppResult<Locked> {
    let device_id = sqlx::query_scalar!("SELECT device_id FROM alerts WHERE id = $1", id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| not_found(id))?;
    sqlx::query!("SELECT id FROM devices WHERE id = $1 FOR UPDATE", device_id).fetch_optional(&mut *conn).await?;
    let row = sqlx::query!(
        r#"SELECT monitor_id, state AS "state: AlertState", resolved_by AS "resolved_by: ResolvedBy"
           FROM alerts WHERE id = $1 FOR UPDATE"#,
        id
    )
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| not_found(id))?;
    Ok(Locked { device_id, monitor_id: row.monitor_id, state: row.state, resolved_by: row.resolved_by })
}

async fn add_event(conn: &mut PgConnection, id: Uuid, kind: AlertEventKind, actor: Option<Uuid>) -> AppResult<()> {
    sqlx::query!("INSERT INTO alert_events (alert_id, kind, actor_user) VALUES ($1, $2, $3)", id, kind.as_str(), actor)
        .execute(conn)
        .await?;
    Ok(())
}

async fn finish(state: &AppState, id: Uuid, device_id: Uuid, changed: bool) -> AppResult<Json<AlertSummary>> {
    let alert = fetch_summary(&state.db, id).await?;
    if changed {
        state.events.mark_dirty([device_id]);
        let a = alert.clone();
        state.events.publish(|seq| StreamEvent::AlertUpdated { seq, alert: a });
    }
    Ok(Json(alert))
}

#[utoipa::path(post, path = "/api/alerts/{alert_id}/ack", tag = "alerts", operation_id = "acknowledgeAlert",
    params(("alert_id" = Uuid, Path, description = "Alert id")),
    responses((status = 200, description = "Updated alert.", body = AlertSummary),
              (status = 401, description = "No valid session.", body = Problem),
              (status = 403, description = "Bad origin.", body = Problem),
              (status = 404, description = "Not found.", body = Problem),
              (status = 409, description = "Resolved alerts can't be acknowledged.", body = Problem)))]
pub async fn ack(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    ApiPath(id): ApiPath<Uuid>,
) -> AppResult<Json<AlertSummary>> {
    let mut tx = state.db.begin().await?;
    let locked = lock_alert(&mut tx, id).await?;
    let changed = match locked.state {
        AlertState::Resolved => {
            return Err(AppError::InvalidState("This alert is resolved, so it can't be acknowledged.".into()))
        }
        AlertState::Acknowledged => false,
        AlertState::Open => {
            sqlx::query!(
                "UPDATE alerts SET state = 'acknowledged', acknowledged_at = now(), acknowledged_by = $2 WHERE id = $1",
                id,
                user.user_id
            )
            .execute(&mut *tx)
            .await?;
            add_event(&mut tx, id, AlertEventKind::Acknowledged, Some(user.user_id)).await?;
            true
        }
    };
    tx.commit().await?;
    finish(&state, id, locked.device_id, changed).await
}

#[utoipa::path(post, path = "/api/alerts/{alert_id}/resolve", tag = "alerts", operation_id = "resolveAlert",
    params(("alert_id" = Uuid, Path, description = "Alert id")),
    responses((status = 200, description = "Updated alert.", body = AlertSummary),
              (status = 401, description = "No valid session.", body = Problem),
              (status = 403, description = "Bad origin.", body = Problem),
              (status = 404, description = "Not found.", body = Problem),
              (status = 409, description = "Already resolved.", body = Problem)))]
pub async fn resolve(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    ApiPath(id): ApiPath<Uuid>,
) -> AppResult<Json<AlertSummary>> {
    let mut tx = state.db.begin().await?;
    let locked = lock_alert(&mut tx, id).await?;
    if locked.state == AlertState::Resolved {
        return Err(AppError::InvalidState("This alert is already resolved.".into()));
    }
    sqlx::query!(
        r#"UPDATE alerts SET state = 'resolved', resolved_at = now(), resolved_by = 'user', resolved_by_user = $2
           WHERE id = $1"#,
        id,
        user.user_id
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        r#"UPDATE monitor_state SET consecutive_breaches = 0, consecutive_healthy = 0, updated_at = now()
           WHERE device_id = $1 AND monitor_id = $2"#,
        locked.device_id,
        locked.monitor_id
    )
    .execute(&mut *tx)
    .await?;
    add_event(&mut tx, id, AlertEventKind::Resolved, Some(user.user_id)).await?;
    refresh_device_status(&mut tx, locked.device_id).await?;
    tx.commit().await?;
    finish(&state, id, locked.device_id, true).await
}

#[utoipa::path(post, path = "/api/alerts/{alert_id}/reopen", tag = "alerts", operation_id = "reopenAlert",
    params(("alert_id" = Uuid, Path, description = "Alert id")),
    responses((status = 200, description = "Updated alert.", body = AlertSummary),
              (status = 401, description = "No valid session.", body = Problem),
              (status = 403, description = "Bad origin.", body = Problem),
              (status = 404, description = "Not found.", body = Problem),
              (status = 409, description = "Auto-resolved, or a newer alert is open.", body = Problem)))]
pub async fn reopen(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    ApiPath(id): ApiPath<Uuid>,
) -> AppResult<Json<AlertSummary>> {
    let mut tx = state.db.begin().await?;
    let locked = lock_alert(&mut tx, id).await?;
    let changed = match (locked.state, locked.resolved_by) {
        (AlertState::Open, _) => false,
        (AlertState::Acknowledged, _) => {
            sqlx::query!(
                "UPDATE alerts SET state = 'open', acknowledged_at = NULL, acknowledged_by = NULL WHERE id = $1",
                id
            )
            .execute(&mut *tx)
            .await?;
            true
        }
        (AlertState::Resolved, Some(ResolvedBy::Auto)) | (AlertState::Resolved, None) => {
            return Err(AppError::InvalidState("This alert resolved automatically, so it can't be reopened.".into()))
        }
        (AlertState::Resolved, Some(ResolvedBy::User)) => {
            let res = sqlx::query!(
                r#"UPDATE alerts SET state = 'open', resolved_at = NULL, resolved_by = NULL, resolved_by_user = NULL,
                       acknowledged_at = NULL, acknowledged_by = NULL
                   WHERE id = $1"#,
                id
            )
            .execute(&mut *tx)
            .await;
            match res {
                Ok(_) => {}
                Err(e) if is_unique_violation(&e) => {
                    return Err(AppError::InvalidState(
                        "A newer alert is already open for this device and monitor.".into(),
                    ))
                }
                Err(e) => return Err(e.into()),
            }
            true
        }
    };
    if changed {
        add_event(&mut tx, id, AlertEventKind::Reopened, Some(user.user_id)).await?;
        refresh_device_status(&mut tx, locked.device_id).await?;
    }
    tx.commit().await?;
    finish(&state, id, locked.device_id, changed).await
}
