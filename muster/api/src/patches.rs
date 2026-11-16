//! Patch catalogue, rollouts (rings + circuit breaker) and the ticker's rollout progression.

use std::collections::{HashMap, HashSet};

use axum::extract::State;
use axum::http::StatusCode;
use axum::{Extension, Json};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{is_unique_violation, AppError, AppResult, Problem};
use crate::events::StreamEvent;
use crate::extract::{
    cursor_ts, cursor_uuid, decode_cursor, encode_cursor, fmt_ts, page_limit, ApiJson, ApiPath, ApiQuery,
};
use crate::models::{
    FailedDevice, ItemList, Os, Page, Patch, PatchSeverity, PatchStatus, Ring, RingProgress, RingState, Rollout,
    RolloutCreate, RolloutDetail, RolloutState, RolloutThresholds,
};
use crate::monitors::fmt_pct;
use crate::state::AppState;

#[utoipa::path(get, path = "/api/patches", tag = "patches", operation_id = "listPatches",
    responses((status = 200, description = "Patches.", body = ItemList<Patch>),
              (status = 401, description = "No valid session.", body = Problem)))]
pub async fn list_patches(State(state): State<AppState>) -> AppResult<Json<ItemList<Patch>>> {
    let rows = sqlx::query!(
        r#"SELECT p.id, p.kb, p.title, p.severity AS "severity: PatchSeverity", p.os AS "os: Os", p.released_at,
                  (SELECT count(*) FROM device_patches dp WHERE dp.patch_id = p.id) AS "devices_needing!",
                  EXISTS (SELECT 1 FROM rollouts r WHERE r.patch_id = p.id
                          AND r.state IN ('draft', 'running', 'paused', 'halted')) AS "active!",
                  (SELECT r.id FROM rollouts r WHERE r.patch_id = p.id ORDER BY r.created_at DESC LIMIT 1) AS latest_rollout_id
           FROM patches p
           ORDER BY CASE p.severity WHEN 'critical' THEN 0 WHEN 'important' THEN 1 WHEN 'moderate' THEN 2 ELSE 3 END,
                    p.released_at DESC"#
    )
    .fetch_all(&state.db)
    .await?;
    let items = rows
        .into_iter()
        .map(|r| Patch {
            id: r.id,
            kb: r.kb,
            title: r.title,
            severity: r.severity,
            released_at: r.released_at,
            os: r.os,
            devices_needing: r.devices_needing,
            status: if r.active {
                PatchStatus::InRollout
            } else if r.devices_needing == 0 {
                PatchStatus::Deployed
            } else {
                PatchStatus::Available
            },
            latest_rollout_id: r.latest_rollout_id,
        })
        .collect();
    Ok(Json(ItemList { items }))
}

struct RolloutRow {
    id: Uuid,
    patch_id: Uuid,
    patch_kb: String,
    patch_title: String,
    state: RolloutState,
    created_at: OffsetDateTime,
    started_at: Option<OffsetDateTime>,
    completed_at: Option<OffsetDateTime>,
    halt_count: i32,
    current_ring: Option<Ring>,
    halt_reason: Option<String>,
}

async fn fetch_rollouts(
    db: &PgPool,
    ids: Option<&[Uuid]>,
    before: Option<(OffsetDateTime, Uuid)>,
    limit: i64,
) -> AppResult<Vec<Rollout>> {
    let (b_ts, b_id) = before.map_or((None, None), |(t, i)| (Some(t), Some(i)));
    let rows = sqlx::query_as!(
        RolloutRow,
        r#"SELECT r.id, r.patch_id, p.kb AS patch_kb, p.title AS patch_title, r.state AS "state: RolloutState",
                  r.created_at, r.started_at, r.completed_at, r.halt_count, r.current_ring AS "current_ring: Ring",
                  r.halt_reason
           FROM rollouts r JOIN patches p ON p.id = r.patch_id
           WHERE ($1::uuid[] IS NULL OR r.id = ANY($1))
             AND ($2::timestamptz IS NULL OR (r.created_at, r.id) < ($2, $3::uuid))
           ORDER BY r.created_at DESC, r.id DESC
           LIMIT $4"#,
        ids as Option<&[Uuid]>,
        b_ts,
        b_id,
        limit
    )
    .fetch_all(db)
    .await?;
    let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let rings = sqlx::query!(
        r#"SELECT rr.rollout_id, rr.ring AS "ring: Ring", rr.share_pct, rr.failure_threshold_pct,
                  rr.state AS "state: RingState",
                  count(t.id) AS "device_count!",
                  count(*) FILTER (WHERE t.status = 'installed') AS "installed!",
                  count(*) FILTER (WHERE t.status = 'failed') AS "failed!"
           FROM rollout_rings rr
           LEFT JOIN rollout_targets t ON t.rollout_id = rr.rollout_id AND t.ring = rr.ring
           WHERE rr.rollout_id = ANY($1)
           GROUP BY rr.rollout_id, rr.ring
           ORDER BY rr.rollout_id, CASE rr.ring WHEN 'canary' THEN 0 WHEN 'early' THEN 1 ELSE 2 END"#,
        &ids
    )
    .fetch_all(db)
    .await?;
    let mut by_rollout: HashMap<Uuid, Vec<RingProgress>> = HashMap::new();
    for r in rings {
        by_rollout.entry(r.rollout_id).or_default().push(RingProgress {
            ring: r.ring,
            share_pct: r.share_pct,
            device_count: r.device_count,
            installed: r.installed,
            failed: r.failed,
            pending: r.device_count - r.installed - r.failed,
            failure_threshold_pct: r.failure_threshold_pct,
            state: r.state,
        });
    }
    Ok(rows
        .into_iter()
        .map(|r| Rollout {
            rings: by_rollout.remove(&r.id).unwrap_or_default(),
            id: r.id,
            patch_id: r.patch_id,
            patch_kb: r.patch_kb,
            patch_title: r.patch_title,
            state: r.state,
            created_at: r.created_at,
            started_at: r.started_at,
            completed_at: r.completed_at,
            halt_count: r.halt_count,
            current_ring: r.current_ring,
            halt_reason: r.halt_reason,
        })
        .collect())
}

async fn fetch_detail(db: &PgPool, id: Uuid) -> AppResult<RolloutDetail> {
    let rollout = fetch_rollouts(db, Some(&[id]), None, 1).await?.into_iter().next().ok_or_else(|| not_found(id))?;
    let failed_devices = sqlx::query_as!(
        FailedDevice,
        r#"SELECT t.device_id, d.hostname, t.ring AS "ring: Ring",
                  COALESCE(NULLIF(t.error, ''), 'Install failed') AS "error!",
                  COALESCE(t.finished_at, now()) AS "at!"
           FROM rollout_targets t JOIN devices d ON d.id = t.device_id
           WHERE t.rollout_id = $1 AND t.status = 'failed'
           ORDER BY t.finished_at DESC NULLS LAST LIMIT 200"#,
        id
    )
    .fetch_all(db)
    .await?;
    Ok(RolloutDetail { rollout, failed_devices })
}

fn not_found(id: Uuid) -> AppError {
    AppError::NotFound(format!("No rollout with id {id}."))
}

fn publish(state: &AppState, rollout: &Rollout) {
    let r = rollout.clone();
    state.events.publish(|seq| StreamEvent::RolloutProgress { seq, rollout: r });
}

/// Deterministic ring assignment: order by sha256(device_id); Canary ceil(5%) (at least 1),
/// Early ceil(25%), Broad the rest.
pub fn assign_rings(device_ids: &[Uuid]) -> Vec<(Uuid, Ring)> {
    let mut ids: Vec<(Vec<u8>, Uuid)> =
        device_ids.iter().map(|id| (Sha256::digest(id.as_bytes()).to_vec(), *id)).collect();
    ids.sort();
    let n = ids.len();
    let canary = n.div_ceil(20).max(1).min(n);
    let early = n.div_ceil(4).min(n - canary);
    ids.into_iter()
        .enumerate()
        .map(|(i, (_, id))| {
            let ring = if i < canary {
                Ring::Canary
            } else if i < canary + early {
                Ring::Early
            } else {
                Ring::Broad
            };
            (id, ring)
        })
        .collect()
}

#[derive(Debug, Deserialize)]
pub struct PageQuery {
    pub cursor: Option<String>,
    pub limit: Option<i64>,
}

#[utoipa::path(get, path = "/api/rollouts", tag = "patches", operation_id = "listRollouts",
    params(("cursor" = Option<String>, Query, description = "Keyset cursor"),
           ("limit" = Option<i64>, Query, description = "Page size 1..500, default 50")),
    responses((status = 200, description = "Rollouts page.", body = Page<Rollout>),
              (status = 401, description = "No valid session.", body = Problem)))]
pub async fn list_rollouts(
    State(state): State<AppState>,
    ApiQuery(q): ApiQuery<PageQuery>,
) -> AppResult<Json<Page<Rollout>>> {
    let limit = page_limit(q.limit)?;
    let before = match q.cursor.as_deref() {
        Some(c) => {
            let p = decode_cursor(c, 2)?;
            Some((cursor_ts(&p[0])?, cursor_uuid(&p[1])?))
        }
        None => None,
    };
    let mut items = fetch_rollouts(&state.db, None, before, limit + 1).await?;
    let total = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM rollouts"#).fetch_one(&state.db).await?;
    let next_cursor = if items.len() as i64 > limit {
        items.truncate(limit as usize);
        items.last().map(|r| encode_cursor(&[fmt_ts(r.created_at), r.id.to_string()]))
    } else {
        None
    };
    Ok(Json(Page { items, next_cursor, total }))
}

#[utoipa::path(post, path = "/api/rollouts", tag = "patches", operation_id = "createRollout",
    request_body = RolloutCreate,
    responses((status = 201, description = "Draft rollout.", body = RolloutDetail),
              (status = 401, description = "No valid session.", body = Problem),
              (status = 403, description = "Bad origin.", body = Problem),
              (status = 404, description = "Patch not found.", body = Problem),
              (status = 409, description = "An active rollout exists.", body = Problem),
              (status = 422, description = "Validation failed.", body = Problem)))]
pub async fn create_rollout(
    State(state): State<AppState>,
    Extension(user): Extension<AuthUser>,
    ApiJson(body): ApiJson<RolloutCreate>,
) -> AppResult<(StatusCode, Json<RolloutDetail>)> {
    let mut tx = state.db.begin().await?;
    let kb = sqlx::query_scalar!("SELECT kb FROM patches WHERE id = $1 FOR UPDATE", body.patch_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("No patch with id {}.", body.patch_id)))?;
    let active = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM rollouts WHERE patch_id = $1
                          AND state IN ('draft', 'running', 'paused', 'halted')) AS "e!""#,
        body.patch_id
    )
    .fetch_one(&mut *tx)
    .await?;
    if active {
        return Err(AppError::InvalidState(format!("{kb} already has an active rollout. Open it instead.")));
    }
    let devices = sqlx::query_scalar!("SELECT device_id FROM device_patches WHERE patch_id = $1", body.patch_id)
        .fetch_all(&mut *tx)
        .await?;
    if devices.is_empty() {
        return Err(AppError::InvalidState(format!("No devices need {kb}, so there is nothing to roll out.")));
    }
    let id = sqlx::query_scalar!(
        "INSERT INTO rollouts (patch_id, created_by) VALUES ($1, $2) RETURNING id",
        body.patch_id,
        user.user_id
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| {
        if is_unique_violation(&e) {
            AppError::InvalidState(format!("{kb} already has an active rollout."))
        } else {
            e.into()
        }
    })?;
    let rings: Vec<&str> = Ring::ALL.iter().map(|r| r.as_str()).collect();
    let shares: Vec<i32> = Ring::ALL.iter().map(|r| r.share_pct()).collect();
    sqlx::query!(
        r#"INSERT INTO rollout_rings (rollout_id, ring, share_pct)
           SELECT $1, ring, share FROM UNNEST($2::text[], $3::int4[]) AS t(ring, share)"#,
        id,
        &rings as &[&str],
        &shares
    )
    .execute(&mut *tx)
    .await?;
    let assigned = assign_rings(&devices);
    let ids: Vec<Uuid> = assigned.iter().map(|(d, _)| *d).collect();
    let target_rings: Vec<&str> = assigned.iter().map(|(_, r)| r.as_str()).collect();
    sqlx::query!(
        r#"INSERT INTO rollout_targets (rollout_id, device_id, ring)
           SELECT $1, d, r FROM UNNEST($2::uuid[], $3::text[]) AS t(d, r)"#,
        id,
        &ids,
        &target_rings as &[&str]
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    tracing::info!(rollout_id = %id, %kb, devices = ids.len(), "rollout approved");
    let detail = fetch_detail(&state.db, id).await?;
    publish(&state, &detail.rollout);
    Ok((StatusCode::CREATED, Json(detail)))
}

#[utoipa::path(get, path = "/api/rollouts/{rollout_id}", tag = "patches", operation_id = "getRollout",
    params(("rollout_id" = Uuid, Path, description = "Rollout id")),
    responses((status = 200, description = "Rollout detail.", body = RolloutDetail),
              (status = 401, description = "No valid session.", body = Problem),
              (status = 404, description = "Not found.", body = Problem)))]
pub async fn get_rollout(State(state): State<AppState>, ApiPath(id): ApiPath<Uuid>) -> AppResult<Json<RolloutDetail>> {
    Ok(Json(fetch_detail(&state.db, id).await?))
}

async fn lock_rollout(conn: &mut PgConnection, id: Uuid) -> AppResult<(RolloutState, Option<Ring>)> {
    let r = sqlx::query!(
        r#"SELECT state AS "state: RolloutState", current_ring AS "current_ring: Ring" FROM rollouts WHERE id = $1 FOR UPDATE"#,
        id
    )
    .fetch_optional(conn)
    .await?
    .ok_or_else(|| not_found(id))?;
    Ok((r.state, r.current_ring))
}

fn invalid(state: RolloutState, action: &str) -> AppError {
    AppError::InvalidState(format!("This rollout is {state}, so it can't be {action}."))
}

#[utoipa::path(patch, path = "/api/rollouts/{rollout_id}", tag = "patches", operation_id = "updateRolloutThresholds",
    params(("rollout_id" = Uuid, Path, description = "Rollout id")),
    request_body = RolloutThresholds,
    responses((status = 200, description = "Rollout detail.", body = RolloutDetail),
              (status = 401, description = "No valid session.", body = Problem),
              (status = 403, description = "Bad origin.", body = Problem),
              (status = 404, description = "Not found.", body = Problem),
              (status = 409, description = "Not editable in this state.", body = Problem),
              (status = 422, description = "Validation failed.", body = Problem)))]
pub async fn update_thresholds(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<RolloutThresholds>,
) -> AppResult<Json<RolloutDetail>> {
    if body.rings.is_empty() || body.rings.len() > 3 {
        return Err(AppError::validation("rings", "Send between 1 and 3 rings."));
    }
    let mut seen = HashSet::new();
    for (i, r) in body.rings.iter().enumerate() {
        if !seen.insert(r.ring) {
            return Err(AppError::validation(&format!("rings[{i}].ring"), "Each ring can appear only once."));
        }
        if !r.failure_threshold_pct.is_finite() || !(0.0..=100.0).contains(&r.failure_threshold_pct) {
            return Err(AppError::validation(
                &format!("rings[{i}].failure_threshold_pct"),
                "Enter a number between 0 and 100.",
            ));
        }
    }
    let mut tx = state.db.begin().await?;
    let (st, _) = lock_rollout(&mut tx, id).await?;
    if !matches!(st, RolloutState::Draft | RolloutState::Paused | RolloutState::Halted) {
        return Err(invalid(st, "edited"));
    }
    let rings: Vec<&str> = body.rings.iter().map(|r| r.ring.as_str()).collect();
    let pcts: Vec<f32> = body.rings.iter().map(|r| (r.failure_threshold_pct * 10.0).round() / 10.0).collect();
    sqlx::query!(
        r#"UPDATE rollout_rings rr SET failure_threshold_pct = u.pct
           FROM UNNEST($2::text[], $3::real[]) AS u(ring, pct)
           WHERE rr.rollout_id = $1 AND rr.ring = u.ring"#,
        id,
        &rings as &[&str],
        &pcts
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    let detail = fetch_detail(&state.db, id).await?;
    publish(&state, &detail.rollout);
    Ok(Json(detail))
}

macro_rules! rollout_action_doc {
    ($name:ident, $path:literal, $op:literal, $summary:literal) => {
        #[utoipa::path(post, path = $path, tag = "patches", operation_id = $op, summary = $summary,
            params(("rollout_id" = Uuid, Path, description = "Rollout id")),
            responses((status = 200, description = "Rollout detail.", body = RolloutDetail),
                      (status = 401, description = "No valid session.", body = Problem),
                      (status = 403, description = "Bad origin.", body = Problem),
                      (status = 404, description = "Not found.", body = Problem),
                      (status = 409, description = "Not allowed in this state.", body = Problem)))]
        pub async fn $name(
            State(state): State<AppState>,
            ApiPath(id): ApiPath<Uuid>,
        ) -> AppResult<Json<RolloutDetail>> {
            let mut tx = state.db.begin().await?;
            let (st, ring) = lock_rollout(&mut tx, id).await?;
            transition(&mut tx, id, stringify!($name), st, ring).await?;
            tx.commit().await?;
            let detail = fetch_detail(&state.db, id).await?;
            tracing::info!(rollout_id = %id, action = stringify!($name), "rollout transition");
            publish(&state, &detail.rollout);
            Ok(Json(detail))
        }
    };
}

rollout_action_doc!(start, "/api/rollouts/{rollout_id}/start", "startRollout", "Start a draft rollout (Canary begins)");
rollout_action_doc!(pause, "/api/rollouts/{rollout_id}/pause", "pauseRollout", "Pause a running rollout");
rollout_action_doc!(resume, "/api/rollouts/{rollout_id}/resume", "resumeRollout", "Resume a paused or halted rollout");
rollout_action_doc!(
    cancel,
    "/api/rollouts/{rollout_id}/cancel",
    "cancelRollout",
    "Cancel a draft, paused or halted rollout"
);

async fn transition(
    conn: &mut PgConnection,
    id: Uuid,
    action: &str,
    st: RolloutState,
    ring: Option<Ring>,
) -> AppResult<()> {
    match (action, st) {
        ("start", RolloutState::Draft) => {
            sqlx::query!(
                "UPDATE rollouts SET state = 'running', started_at = now(), current_ring = 'canary' WHERE id = $1",
                id
            )
            .execute(&mut *conn)
            .await?;
            sqlx::query!(
                "UPDATE rollout_rings SET state = 'running', started_at = now() WHERE rollout_id = $1 AND ring = 'canary'",
                id
            )
            .execute(&mut *conn)
            .await?;
        }
        ("start", s) => return Err(invalid(s, "started")),
        ("pause", RolloutState::Running) => {
            sqlx::query!("UPDATE rollouts SET state = 'paused' WHERE id = $1", id).execute(&mut *conn).await?;
        }
        ("pause", s) => return Err(invalid(s, "paused")),
        ("resume", RolloutState::Paused) => {
            sqlx::query!("UPDATE rollouts SET state = 'running' WHERE id = $1", id).execute(&mut *conn).await?;
        }
        ("resume", RolloutState::Halted) => {
            let ring = ring.unwrap_or(Ring::Canary);
            // Re-baseline the breaker: only failures after this resume count toward the threshold.
            sqlx::query!(
                r#"UPDATE rollout_rings rr SET state = 'running',
                       breaker_baseline_failed = (SELECT count(*) FROM rollout_targets t
                                                  WHERE t.rollout_id = rr.rollout_id AND t.ring = rr.ring
                                                    AND t.status = 'failed')
                   WHERE rr.rollout_id = $1 AND rr.ring = $2"#,
                id,
                ring.as_str()
            )
            .execute(&mut *conn)
            .await?;
            sqlx::query!("UPDATE rollouts SET state = 'running', current_ring = $2 WHERE id = $1", id, ring.as_str())
                .execute(&mut *conn)
                .await?;
        }
        ("resume", s) => return Err(invalid(s, "resumed")),
        ("cancel", RolloutState::Draft | RolloutState::Paused | RolloutState::Halted) => {
            sqlx::query!("UPDATE rollouts SET state = 'cancelled' WHERE id = $1", id).execute(&mut *conn).await?;
            // Released-but-undelivered installs are withdrawn; in-flight ones still report back.
            sqlx::query!(
                "UPDATE rollout_targets SET status = 'pending' WHERE rollout_id = $1 AND status = 'queued'",
                id
            )
            .execute(&mut *conn)
            .await?;
        }
        ("cancel", s) => return Err(invalid(s, "cancelled")),
        (other, _) => return Err(AppError::Internal(format!("unknown rollout action {other}"))),
    }
    Ok(())
}

/// Circuit-breaker decision for one ring.
#[derive(Debug, PartialEq)]
pub enum RingVerdict {
    Halt(String),
    Complete,
    Continue,
}

pub fn ring_verdict(
    ring: Ring,
    device_count: i64,
    failed: i64,
    baseline: i64,
    active: i64,
    threshold: f32,
) -> RingVerdict {
    let counted = (failed - baseline).max(0);
    if device_count > 0 {
        let pct = counted as f64 * 100.0 / device_count as f64;
        if pct > f64::from(threshold) {
            return RingVerdict::Halt(format!(
                "Rollout halted at {}: {counted} of {device_count} devices failed ({pct:.1}%), over the {}% limit.",
                ring.label(),
                fmt_pct(threshold)
            ));
        }
    }
    if active == 0 {
        RingVerdict::Complete
    } else {
        RingVerdict::Continue
    }
}

/// One ticker pass: release the current ring, apply the breaker, advance rings; then emit
/// `rollout.progress` for every rollout whose counts or state changed since the last pass.
pub async fn advance_rollouts(state: &AppState, last: &mut HashMap<Uuid, Rollout>) -> AppResult<()> {
    let running = sqlx::query_scalar!("SELECT id FROM rollouts WHERE state = 'running'").fetch_all(&state.db).await?;
    for id in running {
        let mut tx = state.db.begin().await?;
        let (st, ring) = lock_rollout(&mut tx, id).await?;
        if st != RolloutState::Running {
            continue;
        }
        let ring = ring.unwrap_or(Ring::Canary);
        let released = sqlx::query_scalar!(
            "UPDATE rollout_targets SET status = 'queued' WHERE rollout_id = $1 AND ring = $2 AND status = 'pending' RETURNING device_id",
            id,
            ring.as_str()
        )
        .fetch_all(&mut *tx)
        .await?;
        let c = sqlx::query!(
            r#"SELECT rr.failure_threshold_pct, rr.breaker_baseline_failed,
                      count(t.id) AS "total!",
                      count(*) FILTER (WHERE t.status = 'failed') AS "failed!",
                      count(*) FILTER (WHERE t.status IN ('pending', 'queued', 'installing')) AS "active!"
               FROM rollout_rings rr
               LEFT JOIN rollout_targets t ON t.rollout_id = rr.rollout_id AND t.ring = rr.ring
               WHERE rr.rollout_id = $1 AND rr.ring = $2
               GROUP BY rr.rollout_id, rr.ring"#,
            id,
            ring.as_str()
        )
        .fetch_optional(&mut *tx)
        .await?;
        let Some(c) = c else {
            continue;
        };
        match ring_verdict(
            ring,
            c.total,
            c.failed,
            i64::from(c.breaker_baseline_failed),
            c.active,
            c.failure_threshold_pct,
        ) {
            RingVerdict::Halt(reason) => {
                tracing::warn!(rollout_id = %id, %reason, "circuit breaker tripped");
                sqlx::query!(
                    "UPDATE rollouts SET state = 'halted', halt_reason = $2, halt_count = halt_count + 1 WHERE id = $1",
                    id,
                    reason
                )
                .execute(&mut *tx)
                .await?;
                sqlx::query!(
                    "UPDATE rollout_rings SET state = 'halted' WHERE rollout_id = $1 AND ring = $2",
                    id,
                    ring.as_str()
                )
                .execute(&mut *tx)
                .await?;
                // Withdraw released installs that no device has picked up yet.
                sqlx::query!(
                    "UPDATE rollout_targets SET status = 'pending' WHERE rollout_id = $1 AND status = 'queued'",
                    id
                )
                .execute(&mut *tx)
                .await?;
            }
            RingVerdict::Complete => {
                sqlx::query!(
                    "UPDATE rollout_rings SET state = 'completed', completed_at = now() WHERE rollout_id = $1 AND ring = $2",
                    id,
                    ring.as_str()
                )
                .execute(&mut *tx)
                .await?;
                match ring.next() {
                    Some(next) => {
                        sqlx::query!("UPDATE rollouts SET current_ring = $2 WHERE id = $1", id, next.as_str())
                            .execute(&mut *tx)
                            .await?;
                        sqlx::query!(
                            "UPDATE rollout_rings SET state = 'running', started_at = now() WHERE rollout_id = $1 AND ring = $2",
                            id,
                            next.as_str()
                        )
                        .execute(&mut *tx)
                        .await?;
                    }
                    None => {
                        sqlx::query!("UPDATE rollouts SET state = 'completed', completed_at = now() WHERE id = $1", id)
                            .execute(&mut *tx)
                            .await?;
                        tracing::info!(rollout_id = %id, "rollout completed");
                    }
                }
            }
            RingVerdict::Continue => {}
        }
        tx.commit().await?;
        if !released.is_empty() {
            state.nudge_devices(&released);
        }
    }

    // Emit progress for live rollouts and for any that just left the live states.
    let mut ids = sqlx::query_scalar!("SELECT id FROM rollouts WHERE state IN ('running', 'paused', 'halted')")
        .fetch_all(&state.db)
        .await?;
    for id in last.keys() {
        if !ids.contains(id) {
            ids.push(*id);
        }
    }
    if ids.is_empty() {
        return Ok(());
    }
    let current = fetch_rollouts(&state.db, Some(&ids), None, ids.len() as i64).await?;
    let mut next = HashMap::new();
    for r in current {
        if last.get(&r.id) != Some(&r) {
            publish(state, &r);
        }
        if matches!(r.state, RolloutState::Running | RolloutState::Paused | RolloutState::Halted) {
            next.insert(r.id, r);
        }
    }
    *last = next;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rings_split_5_25_rest() {
        let ids: Vec<Uuid> = (0..238).map(|_| Uuid::new_v4()).collect();
        let a = assign_rings(&ids);
        let count = |r: Ring| a.iter().filter(|(_, x)| *x == r).count();
        assert_eq!(count(Ring::Canary), 12);
        assert_eq!(count(Ring::Early), 60);
        assert_eq!(count(Ring::Broad), 166);
        let one = assign_rings(&ids[..1]);
        assert_eq!(one[0].1, Ring::Canary);
        // Deterministic.
        assert_eq!(assign_rings(&ids), a);
    }

    #[test]
    fn breaker_counts_only_after_baseline() {
        let v = ring_verdict(Ring::Early, 30, 4, 0, 4, 10.0);
        assert_eq!(
            v,
            RingVerdict::Halt("Rollout halted at Early: 4 of 30 devices failed (13.3%), over the 10% limit.".into())
        );
        assert_eq!(ring_verdict(Ring::Early, 30, 4, 4, 4, 10.0), RingVerdict::Continue);
        assert_eq!(ring_verdict(Ring::Early, 30, 6, 4, 0, 10.0), RingVerdict::Complete);
        assert_eq!(ring_verdict(Ring::Canary, 12, 1, 0, 0, 10.0), RingVerdict::Complete);
    }
}
