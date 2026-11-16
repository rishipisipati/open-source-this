//! The ingest service: the only write path for device data. `POST /api/agent/checkin` and the
//! built-in simulator both call [`checkin`].

use std::collections::HashMap;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{header, HeaderMap};
use axum::Json;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::auth::hash_token;
use crate::error::{AppError, AppResult, FieldError, Problem};
use crate::events::StreamEvent;
use crate::extract::cap;
use crate::models::{CheckinRequest, CheckinResponse, Job, JobKind, Language, Metric, RunStatus};
use crate::state::AppState;

/// Stored output is capped at 64 KiB per stream.
pub const OUTPUT_CAP: usize = 64 * 1024;
/// Check-in interval while a device has jobs in flight.
pub const BUSY_CHECKIN_SECONDS: u64 = 5;
const EVIDENCE_BEFORE: i64 = 10;
const MAX_JOBS_PER_CHECKIN: i64 = 20;

pub fn round1(v: f32) -> f32 {
    (v * 10.0).round() / 10.0
}

fn validate(req: &CheckinRequest) -> AppResult<()> {
    let mut errors = Vec::new();
    let mut err = |field: &str, message: &str| errors.push(FieldError { field: field.into(), message: message.into() });
    for (name, v) in [
        ("metrics.cpu", req.metrics.cpu),
        ("metrics.mem", req.metrics.mem),
        ("metrics.disk_free", req.metrics.disk_free),
    ] {
        if !v.is_finite() || !(0.0..=100.0).contains(&v) {
            err(name, "Must be a percentage between 0 and 100.");
        }
    }
    if req.agent_version.len() > 32 {
        err("agent_version", "At most 32 characters.");
    }
    if req.uptime_seconds < 0 {
        err("uptime_seconds", "Must be zero or more.");
    }
    if req.pending_patches.len() > 200 || req.pending_patches.iter().any(|kb| kb.len() > 64) {
        err("pending_patches", "At most 200 KB ids of up to 64 characters.");
    }
    if req.results.len() > 50 {
        err("results", "At most 50 results per check-in.");
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(AppError::Validation(errors))
    }
}

fn metric_value(m: Metric, cpu: f32, mem: f32, disk_free: f32) -> f32 {
    match m {
        Metric::Cpu => cpu,
        Metric::Mem => mem,
        Metric::DiskFree => disk_free,
    }
}

/// What changed, so events can be published after commit.
#[derive(Default)]
struct Changes {
    opened: Vec<Uuid>,
    resolved: Vec<Uuid>,
    run_results: Vec<(Uuid, Uuid, RunStatus, Option<i32>)>,
}

/// Process one check-in for `device_id` in a single transaction and return the jobs to run.
pub async fn checkin(state: &AppState, device_id: Uuid, req: CheckinRequest) -> AppResult<CheckinResponse> {
    validate(&req)?;
    let (cpu, mem, disk_free) = (round1(req.metrics.cpu), round1(req.metrics.mem), round1(req.metrics.disk_free));
    let now = OffsetDateTime::now_utc();
    let mut changes = Changes::default();
    let mut tx = state.db.begin().await?;

    let dev = sqlx::query!("SELECT client_id, tags FROM devices WHERE id = $1 FOR UPDATE", device_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AppError::Unauthorized)?;

    sqlx::query!(
        "INSERT INTO samples (device_id, ts, cpu, mem, disk_free) VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING",
        device_id,
        now,
        cpu,
        mem,
        disk_free
    )
    .execute(&mut *tx)
    .await?;

    // ---- job results (bulk, scoped to this device so a token can only report its own jobs)
    let (mut s_ids, mut s_status, mut s_exit, mut s_out, mut s_err, mut s_trunc) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (mut p_ids, mut p_status, mut p_err) = (Vec::new(), Vec::new(), Vec::new());
    for r in &req.results {
        let (out, t1) = cap(&r.stdout, OUTPUT_CAP);
        let (errs, t2) = cap(&r.stderr, OUTPUT_CAP);
        s_ids.push(r.job_id);
        s_status.push(r.status.as_str());
        s_exit.push(r.exit_code);
        s_out.push(out);
        s_err.push(errs);
        s_trunc.push(t1 || t2);
        p_ids.push(r.job_id);
        p_status.push(r.status.as_str());
        let msg = if r.stderr.trim().is_empty() {
            format!("Install failed (exit code {})", r.exit_code.unwrap_or(1))
        } else {
            cap(r.stderr.trim(), 500).0
        };
        p_err.push(msg);
    }
    if !s_ids.is_empty() {
        let updated = sqlx::query!(
            r#"UPDATE run_results r SET
                   status = u.status,
                   exit_code = CASE WHEN u.status = 'running' THEN r.exit_code ELSE u.exit_code END,
                   started_at = COALESCE(r.started_at, $2),
                   finished_at = CASE WHEN u.status IN ('succeeded', 'failed') THEN $2::timestamptz ELSE NULL END,
                   stdout = u.stdout, stderr = u.stderr, truncated = u.truncated
               FROM UNNEST($3::uuid[], $4::text[], $5::int4[], $6::text[], $7::text[], $8::bool[])
                    AS u(id, status, exit_code, stdout, stderr, truncated)
               WHERE r.id = u.id AND r.device_id = $1 AND r.status IN ('queued', 'running')
               RETURNING r.run_id, r.status AS "status: RunStatus", r.exit_code"#,
            device_id,
            now,
            &s_ids,
            &s_status as &[&str],
            &s_exit as &[Option<i32>],
            &s_out,
            &s_err,
            &s_trunc
        )
        .fetch_all(&mut *tx)
        .await?;
        changes.run_results.extend(updated.into_iter().map(|u| (u.run_id, device_id, u.status, u.exit_code)));

        let installed = sqlx::query!(
            r#"UPDATE rollout_targets t SET
                   status = CASE u.status WHEN 'succeeded' THEN 'installed' WHEN 'failed' THEN 'failed' ELSE 'installing' END,
                   error = CASE WHEN u.status = 'failed' THEN u.err ELSE NULL END,
                   finished_at = CASE WHEN u.status = 'running' THEN NULL ELSE $2::timestamptz END
               FROM UNNEST($3::uuid[], $4::text[], $5::text[]) AS u(id, status, err)
               WHERE t.id = u.id AND t.device_id = $1 AND t.status IN ('queued', 'installing')
               RETURNING t.rollout_id, t.status"#,
            device_id,
            now,
            &p_ids,
            &p_status as &[&str],
            &p_err
        )
        .fetch_all(&mut *tx)
        .await?;
        if installed.iter().any(|t| t.status == "installed") {
            let rollout_ids: Vec<Uuid> =
                installed.iter().filter(|t| t.status == "installed").map(|t| t.rollout_id).collect();
            sqlx::query!(
                r#"DELETE FROM device_patches dp USING rollouts r
                   WHERE dp.device_id = $1 AND r.id = ANY($2) AND dp.patch_id = r.patch_id"#,
                device_id,
                &rollout_ids
            )
            .execute(&mut *tx)
            .await?;
        }
    }

    // ---- pending patches: replace this device's set (unknown KB ids are ignored)
    sqlx::query!(
        r#"DELETE FROM device_patches dp USING patches p
           WHERE dp.device_id = $1 AND dp.patch_id = p.id AND NOT (p.kb = ANY($2))"#,
        device_id,
        &req.pending_patches
    )
    .execute(&mut *tx)
    .await?;
    if !req.pending_patches.is_empty() {
        sqlx::query!(
            r#"INSERT INTO device_patches (device_id, patch_id)
               SELECT $1, id FROM patches WHERE kb = ANY($2) ON CONFLICT DO NOTHING"#,
            device_id,
            &req.pending_patches
        )
        .execute(&mut *tx)
        .await?;
    }

    // ---- monitors + hysteresis
    let monitors = state.monitors.get();
    let unresolved: HashMap<Uuid, Uuid> =
        sqlx::query!("SELECT id, monitor_id FROM alerts WHERE device_id = $1 AND state <> 'resolved'", device_id)
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .map(|r| (r.monitor_id, r.id))
            .collect();
    let counters: HashMap<Uuid, (i32, i32)> = sqlx::query!(
        "SELECT monitor_id, consecutive_breaches, consecutive_healthy FROM monitor_state WHERE device_id = $1",
        device_id
    )
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(|r| (r.monitor_id, (r.consecutive_breaches, r.consecutive_healthy)))
    .collect();

    let (mut st_ids, mut st_b, mut st_h) = (Vec::new(), Vec::new(), Vec::new());
    let (mut lv_ids, mut lv_vals) = (Vec::new(), Vec::new());
    for m in monitors.iter() {
        let applies = m.applies(dev.client_id, &dev.tags);
        let alert = unresolved.get(&m.id).copied();
        if !applies && alert.is_none() {
            continue;
        }
        let value = metric_value(m.metric, cpu, mem, disk_free);
        let breached = m.breached(value);
        let (b0, h0) = counters.get(&m.id).copied().unwrap_or((0, 0));
        // Counters saturate at N / M so steady state writes nothing.
        let (b, h) =
            if breached { ((b0 + 1).min(m.breach_count.max(1)), 0) } else { (0, (h0 + 1).min(m.clear_count.max(1))) };
        if (b, h) != (b0, h0) || !counters.contains_key(&m.id) {
            st_ids.push(m.id);
            st_b.push(b);
            st_h.push(h);
        }
        match alert {
            None if applies && breached && b >= m.breach_count => {
                let id = sqlx::query_scalar!(
                    r#"INSERT INTO alerts (device_id, monitor_id, monitor_name, metric, comparator, threshold,
                                           breach_count, clear_count, severity, state, last_value, opened_at)
                       VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'open', $10, $11)
                       ON CONFLICT DO NOTHING RETURNING id"#,
                    device_id,
                    m.id,
                    m.name,
                    m.metric.as_str(),
                    m.comparator.as_str(),
                    m.threshold,
                    m.breach_count,
                    m.clear_count,
                    m.severity.as_str(),
                    value,
                    now
                )
                .fetch_optional(&mut *tx)
                .await?;
                if let Some(id) = id {
                    copy_evidence(&mut tx, id, device_id, m, EVIDENCE_BEFORE + i64::from(m.breach_count)).await?;
                    sqlx::query!("INSERT INTO alert_events (alert_id, at, kind) VALUES ($1, $2, 'opened')", id, now)
                        .execute(&mut *tx)
                        .await?;
                    changes.opened.push(id);
                }
            }
            Some(id) if !breached && h >= m.clear_count => {
                sqlx::query!(
                    r#"UPDATE alerts SET state = 'resolved', resolved_at = $2, resolved_by = 'auto', last_value = $3
                       WHERE id = $1 AND state <> 'resolved'"#,
                    id,
                    now,
                    value
                )
                .execute(&mut *tx)
                .await?;
                copy_evidence(&mut tx, id, device_id, m, i64::from(m.clear_count)).await?;
                sqlx::query!("INSERT INTO alert_events (alert_id, at, kind) VALUES ($1, $2, 'resolved')", id, now)
                    .execute(&mut *tx)
                    .await?;
                changes.resolved.push(id);
            }
            Some(id) => {
                lv_ids.push(id);
                lv_vals.push(value);
            }
            None => {}
        }
    }
    if !st_ids.is_empty() {
        sqlx::query!(
            r#"INSERT INTO monitor_state (device_id, monitor_id, consecutive_breaches, consecutive_healthy, updated_at)
               SELECT $1, u.m, u.b, u.h, $5 FROM UNNEST($2::uuid[], $3::int4[], $4::int4[]) AS u(m, b, h)
               ON CONFLICT (device_id, monitor_id) DO UPDATE SET
                   consecutive_breaches = EXCLUDED.consecutive_breaches,
                   consecutive_healthy = EXCLUDED.consecutive_healthy,
                   updated_at = EXCLUDED.updated_at"#,
            device_id,
            &st_ids,
            &st_b,
            &st_h,
            now
        )
        .execute(&mut *tx)
        .await?;
    }
    if !lv_ids.is_empty() {
        sqlx::query!(
            "UPDATE alerts a SET last_value = u.v FROM UNNEST($1::uuid[], $2::real[]) AS u(id, v) WHERE a.id = u.id",
            &lv_ids,
            &lv_vals
        )
        .execute(&mut *tx)
        .await?;
    }

    // ---- latest metrics + status (online, or degraded with an open warning/critical alert)
    sqlx::query!(
        r#"UPDATE devices SET cpu = $2, mem = $3, disk_free = $4, last_seen = $5, agent_version = $6, uptime_seconds = $7,
               status = CASE WHEN EXISTS (SELECT 1 FROM alerts WHERE device_id = $1 AND state <> 'resolved'
                                          AND severity IN ('critical', 'warning'))
                             THEN 'degraded' ELSE 'online' END
           WHERE id = $1"#,
        device_id,
        cpu,
        mem,
        disk_free,
        now,
        req.agent_version,
        req.uptime_seconds
    )
    .execute(&mut *tx)
    .await?;

    // ---- job pickup: queued script results and released patch installs
    let scripts = sqlx::query!(
        r#"UPDATE run_results r SET status = 'running', dispatched_at = $2, started_at = $2
           FROM runs WHERE runs.id = r.run_id AND r.id IN (
               SELECT id FROM run_results WHERE device_id = $1 AND status = 'queued' AND dispatched_at IS NULL
               ORDER BY queued_at LIMIT $3)
           RETURNING r.id, r.run_id, runs.language AS "language: Language", runs.body"#,
        device_id,
        now,
        MAX_JOBS_PER_CHECKIN
    )
    .fetch_all(&mut *tx)
    .await?;
    let patches = sqlx::query!(
        r#"UPDATE rollout_targets t SET status = 'installing', dispatched_at = $2
           FROM rollouts ro JOIN patches p ON p.id = ro.patch_id
           WHERE t.rollout_id = ro.id AND t.device_id = $1 AND t.status = 'queued' AND ro.state = 'running'
           RETURNING t.id, p.kb"#,
        device_id,
        now
    )
    .fetch_all(&mut *tx)
    .await?;
    let busy = sqlx::query_scalar!(
        r#"SELECT (EXISTS (SELECT 1 FROM run_results WHERE device_id = $1 AND status = 'running')
                OR EXISTS (SELECT 1 FROM rollout_targets WHERE device_id = $1 AND status = 'installing')) AS "busy!""#,
        device_id
    )
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;

    // ---- publish after commit
    let mut jobs = Vec::with_capacity(scripts.len() + patches.len());
    for s in scripts {
        changes.run_results.push((s.run_id, device_id, RunStatus::Running, None));
        jobs.push(Job {
            job_id: s.id,
            kind: JobKind::Script,
            patch_kb: None,
            language: Some(s.language),
            body: Some(s.body),
        });
    }
    for p in patches {
        jobs.push(Job { job_id: p.id, kind: JobKind::Patch, patch_kb: Some(p.kb), language: None, body: None });
    }
    publish(state, device_id, changes).await;

    Ok(CheckinResponse {
        server_time: now,
        next_checkin_seconds: if busy { BUSY_CHECKIN_SECONDS } else { state.config.checkin_seconds },
        jobs,
    })
}

async fn copy_evidence(
    tx: &mut sqlx::PgConnection,
    alert_id: Uuid,
    device_id: Uuid,
    m: &crate::monitors::MonitorDef,
    n: i64,
) -> AppResult<()> {
    let rows = sqlx::query!(
        "SELECT ts, cpu, mem, disk_free FROM samples WHERE device_id = $1 ORDER BY ts DESC LIMIT $2",
        device_id,
        n
    )
    .fetch_all(&mut *tx)
    .await?;
    let ts: Vec<OffsetDateTime> = rows.iter().map(|r| r.ts).collect();
    let vals: Vec<f32> = rows.iter().map(|r| metric_value(m.metric, r.cpu, r.mem, r.disk_free)).collect();
    let breached: Vec<bool> = vals.iter().map(|v| m.breached(*v)).collect();
    sqlx::query!(
        r#"INSERT INTO alert_evidence (alert_id, ts, value, breached)
           SELECT $1, u.ts, u.v, u.b FROM UNNEST($2::timestamptz[], $3::real[], $4::bool[]) AS u(ts, v, b)
           ON CONFLICT DO NOTHING"#,
        alert_id,
        &ts,
        &vals,
        &breached
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

async fn publish(state: &AppState, device_id: Uuid, changes: Changes) {
    state.events.mark_dirty([device_id]);
    if !changes.opened.is_empty() || !changes.resolved.is_empty() {
        let ids: Vec<Uuid> = changes.opened.iter().chain(changes.resolved.iter()).copied().collect();
        match crate::alerts::fetch_summaries(&state.db, &ids).await {
            Ok(alerts) => {
                for alert in alerts {
                    if changes.opened.contains(&alert.id) {
                        state.events.publish(|seq| StreamEvent::AlertOpened { seq, alert });
                    } else {
                        state.events.publish(|seq| StreamEvent::AlertUpdated { seq, alert });
                    }
                }
            }
            Err(e) => tracing::warn!(error = ?e, "could not load alerts for events"),
        }
    }
    for (run_id, device_id, status, exit_code) in changes.run_results {
        match crate::runs::status_counts(&state.db, run_id).await {
            Ok(status_counts) => state.events.publish(|seq| StreamEvent::RunResult {
                seq,
                run_id,
                device_id,
                status,
                exit_code,
                status_counts,
            }),
            Err(e) => tracing::warn!(error = ?e, "could not load run counts for event"),
        }
    }
}

#[utoipa::path(post, path = "/api/agent/checkin", tag = "agent", operation_id = "agentCheckin",
    security(("deviceToken" = [])),
    request_body = CheckinRequest,
    responses((status = 200, description = "Accepted; jobs to execute.", body = CheckinResponse),
              (status = 401, description = "Unknown device token.", body = Problem),
              (status = 422, description = "Validation failed.", body = Problem)))]
pub async fn checkin_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> AppResult<Json<CheckinResponse>> {
    // Authenticate before looking at the body: an unknown token never learns about validation.
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|t| !t.is_empty() && t.len() <= 256)
        .ok_or(AppError::Unauthorized)?;
    let hash = hash_token(token);
    let device_id = sqlx::query_scalar!("SELECT id FROM devices WHERE agent_token_hash = $1", &hash)
        .fetch_optional(&state.db)
        .await?
        .ok_or(AppError::Unauthorized)?;
    let req: CheckinRequest =
        serde_json::from_slice(&body).map_err(|e| AppError::validation("body", format!("Invalid check-in: {e}")))?;
    Ok(Json(checkin(&state, device_id, req).await?))
}

#[cfg(test)]
mod tests {
    use super::round1;

    #[test]
    fn rounds_to_one_decimal() {
        assert_eq!(round1(96.24), 96.2);
        assert_eq!(round1(0.05), 0.1);
    }
}
