//! Clients, device search, device detail and bucketed samples.

use std::collections::HashMap;

use axum::extract::State;
use axum::Json;
use serde::Deserialize;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::error::{AppError, AppResult, Problem};
use crate::extract::{cursor_uuid, decode_cursor, encode_cursor, like_pattern, page_limit, ApiPath, ApiQuery};
use crate::fleet::{fetch_tiles, TileRow};
use crate::models::{
    Client, ClientTally, DeviceDetail, DeviceRunResult, DeviceStatus, DeviceTile, ItemList, Os, Page, PatchRef,
    PatchSeverity, Role, RunStatus, SamplePoint, SampleSeries, ThresholdLine,
};
use crate::state::AppState;

#[utoipa::path(get, path = "/api/clients", tag = "devices", operation_id = "listClients",
    responses((status = 200, description = "All clients.", body = ItemList<Client>),
              (status = 401, description = "No valid session.", body = Problem)))]
pub async fn list_clients(State(state): State<AppState>) -> AppResult<Json<ItemList<Client>>> {
    let clients = sqlx::query!("SELECT id, name, slug FROM clients ORDER BY name").fetch_all(&state.db).await?;
    let tiles = fetch_tiles(&state.db, None).await?;
    let alert_counts = sqlx::query!(
        r#"SELECT d.client_id, count(*) AS "open!", count(*) FILTER (WHERE a.severity = 'critical') AS "critical!"
           FROM alerts a JOIN devices d ON d.id = a.device_id
           WHERE a.state <> 'resolved' GROUP BY d.client_id"#
    )
    .fetch_all(&state.db)
    .await?;
    let mut agg: HashMap<Uuid, (i64, u8, ClientTally)> = HashMap::new();
    for t in &tiles {
        let e = agg.entry(t.client_id).or_default();
        e.0 += 1;
        e.1 = e.1.max(t.live.health);
        match t.live.status {
            DeviceStatus::Online => e.2.online += 1,
            DeviceStatus::Degraded => e.2.degraded += 1,
            DeviceStatus::Offline => e.2.offline += 1,
        }
    }
    for a in alert_counts {
        let e = agg.entry(a.client_id).or_default();
        e.2.open_alerts = a.open;
        e.2.critical_alerts = a.critical;
    }
    let items = clients
        .into_iter()
        .map(|c| {
            let (device_count, worst_health, tally) = agg.remove(&c.id).unwrap_or_default();
            Client { id: c.id, name: c.name, slug: c.slug, device_count, worst_health, tally }
        })
        .collect();
    Ok(Json(ItemList { items }))
}

#[derive(Debug, Deserialize)]
pub struct DeviceQuery {
    pub q: Option<String>,
    pub client_id: Option<Uuid>,
    pub os: Option<Os>,
    pub status: Option<DeviceStatus>,
    pub tag: Option<String>,
    pub cursor: Option<String>,
    pub limit: Option<i64>,
}

#[utoipa::path(get, path = "/api/devices", tag = "devices", operation_id = "listDevices",
    params(
        ("q" = Option<String>, Query, description = "Case-insensitive hostname substring."),
        ("client_id" = Option<Uuid>, Query, description = "Client filter"),
        ("os" = Option<Os>, Query, description = "OS filter"),
        ("status" = Option<DeviceStatus>, Query, description = "Status filter"),
        ("tag" = Option<String>, Query, description = "Tag filter"),
        ("cursor" = Option<String>, Query, description = "Keyset cursor"),
        ("limit" = Option<i64>, Query, description = "Page size 1..500, default 50"),
    ),
    responses((status = 200, description = "Devices ordered by hostname.", body = Page<DeviceTile>),
              (status = 401, description = "No valid session.", body = Problem),
              (status = 422, description = "Validation failed.", body = Problem)))]
pub async fn list_devices(
    State(state): State<AppState>,
    ApiQuery(q): ApiQuery<DeviceQuery>,
) -> AppResult<Json<Page<DeviceTile>>> {
    let limit = page_limit(q.limit)?;
    let search = q.q.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if search.is_some_and(|s| s.chars().count() > 64) {
        return Err(AppError::validation("q", "Use at most 64 characters."));
    }
    let pattern = search.map(like_pattern);
    let tag = q.tag.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let (c_host, c_id) = match q.cursor.as_deref() {
        Some(c) => {
            let p = decode_cursor(c, 2)?;
            (Some(p[1].clone()), Some(cursor_uuid(&p[0])?))
        }
        None => (None, None),
    };
    let os = q.os.map(Os::as_str);
    let status = q.status.map(DeviceStatus::as_str);
    let rows = sqlx::query_as!(
        TileRow,
        r#"SELECT d.id, d.hostname, d.client_id, d.os AS "os: Os", d.role AS "role: Role", d.tags,
                  d.status AS "status: DeviceStatus", d.cpu, d.mem, d.disk_free, d.last_seen,
                  a.cnt AS "open_alert_count!", a.worst AS worst_rank
           FROM devices d
           CROSS JOIN LATERAL (
               SELECT count(*) AS cnt,
                      min(CASE severity WHEN 'critical' THEN 0 WHEN 'warning' THEN 1 ELSE 2 END) AS worst
               FROM alerts WHERE device_id = d.id AND state <> 'resolved') a
           WHERE ($1::text IS NULL OR d.hostname ILIKE $1 ESCAPE '\')
             AND ($2::uuid IS NULL OR d.client_id = $2)
             AND ($3::text IS NULL OR d.os = $3)
             AND ($4::text IS NULL OR d.status = $4)
             AND ($5::text IS NULL OR d.tags @> ARRAY[$5::text])
             AND ($6::text IS NULL OR (d.hostname, d.id) > ($6, $7::uuid))
           ORDER BY d.hostname, d.id
           LIMIT $8"#,
        pattern,
        q.client_id,
        os,
        status,
        tag,
        c_host,
        c_id,
        limit + 1
    )
    .fetch_all(&state.db)
    .await?;
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM devices d
           WHERE ($1::text IS NULL OR d.hostname ILIKE $1 ESCAPE '\')
             AND ($2::uuid IS NULL OR d.client_id = $2)
             AND ($3::text IS NULL OR d.os = $3)
             AND ($4::text IS NULL OR d.status = $4)
             AND ($5::text IS NULL OR d.tags @> ARRAY[$5::text])"#,
        pattern,
        q.client_id,
        os,
        status,
        tag
    )
    .fetch_one(&state.db)
    .await?;
    let mut items: Vec<DeviceTile> = rows.into_iter().map(TileRow::into_tile).collect();
    let next_cursor = if items.len() as i64 > limit {
        items.truncate(limit as usize);
        items.last().map(|t| encode_cursor(&[t.live.id.to_string(), t.hostname.clone()]))
    } else {
        None
    };
    Ok(Json(Page { items, next_cursor, total }))
}

#[utoipa::path(get, path = "/api/devices/{device_id}", tag = "devices", operation_id = "getDevice",
    params(("device_id" = Uuid, Path, description = "Device id")),
    responses((status = 200, description = "Device detail.", body = DeviceDetail),
              (status = 401, description = "No valid session.", body = Problem),
              (status = 404, description = "Not found.", body = Problem)))]
pub async fn get_device(State(state): State<AppState>, ApiPath(id): ApiPath<Uuid>) -> AppResult<Json<DeviceDetail>> {
    let not_found = || AppError::NotFound(format!("No device with id {id}. It may have been removed."));
    let tile = fetch_tiles(&state.db, Some(&[id])).await?.into_iter().next().ok_or_else(not_found)?;
    let extra = sqlx::query!(
        r#"SELECT c.name AS client_name, d.agent_version, d.uptime_seconds
           FROM devices d JOIN clients c ON c.id = d.client_id WHERE d.id = $1"#,
        id
    )
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(not_found)?;
    let open_alerts = crate::alerts::open_for_device(&state.db, id).await?;
    let recent_runs = sqlx::query_as!(
        DeviceRunResult,
        r#"SELECT r.run_id, runs.script_name, r.status AS "status: RunStatus", r.exit_code, r.started_at, r.finished_at
           FROM run_results r JOIN runs ON runs.id = r.run_id
           WHERE r.device_id = $1 ORDER BY r.queued_at DESC LIMIT 10"#,
        id
    )
    .fetch_all(&state.db)
    .await?;
    let pending_patches = sqlx::query_as!(
        PatchRef,
        r#"SELECT p.id, p.kb, p.title, p.severity AS "severity: PatchSeverity", p.released_at
           FROM device_patches dp JOIN patches p ON p.id = dp.patch_id
           WHERE dp.device_id = $1
           ORDER BY CASE p.severity WHEN 'critical' THEN 0 WHEN 'important' THEN 1 WHEN 'moderate' THEN 2 ELSE 3 END,
                    p.released_at DESC"#,
        id
    )
    .fetch_all(&state.db)
    .await?;
    Ok(Json(DeviceDetail {
        tile,
        client_name: extra.client_name,
        agent_version: extra.agent_version,
        uptime_seconds: extra.uptime_seconds,
        open_alerts,
        recent_runs,
        pending_patches,
    }))
}

#[derive(Debug, Deserialize)]
pub struct SamplesQuery {
    pub window: Option<String>,
    pub points: Option<i64>,
}

#[utoipa::path(get, path = "/api/devices/{device_id}/samples", tag = "devices", operation_id = "getDeviceSamples",
    params(("device_id" = Uuid, Path, description = "Device id"),
           ("window" = Option<String>, Query, description = "1h, 6h or 24h (default 24h)"),
           ("points" = Option<i64>, Query, description = "Target buckets 12..720 (default 288)")),
    responses((status = 200, description = "Sample series.", body = SampleSeries),
              (status = 401, description = "No valid session.", body = Problem),
              (status = 404, description = "Not found.", body = Problem)))]
pub async fn get_samples(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(q): ApiQuery<SamplesQuery>,
) -> AppResult<Json<SampleSeries>> {
    let window_secs: i64 = match q.window.as_deref().unwrap_or("24h") {
        "1h" => 3600,
        "6h" => 6 * 3600,
        "24h" => 24 * 3600,
        _ => return Err(AppError::validation("window", "Use 1h, 6h or 24h.")),
    };
    let points = q.points.unwrap_or(288).clamp(12, 720);
    let bucket_seconds = ((window_secs + points - 1) / points).max(1);
    let dev = sqlx::query!("SELECT client_id, tags FROM devices WHERE id = $1", id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("No device with id {id}. It may have been removed.")))?;
    let until = OffsetDateTime::now_utc();
    let since = until - time::Duration::seconds(window_secs);
    let points = sqlx::query_as!(
        SamplePoint,
        r#"SELECT date_bin(make_interval(secs => $2), ts, TIMESTAMPTZ '2000-01-01 00:00:00+00') AS "ts!",
                  max(cpu) AS "cpu!", max(mem) AS "mem!", min(disk_free) AS "disk_free!"
           FROM samples WHERE device_id = $1 AND ts >= $3
           GROUP BY 1 ORDER BY 1"#,
        id,
        bucket_seconds as f64,
        since
    )
    .fetch_all(&state.db)
    .await?;
    let thresholds = state
        .monitors
        .get()
        .iter()
        .filter(|m| m.applies(dev.client_id, &dev.tags))
        .map(|m| ThresholdLine { monitor_id: m.id, metric: m.metric, comparator: m.comparator, threshold: m.threshold })
        .collect();
    Ok(Json(SampleSeries { device_id: id, since, until, bucket_seconds, points, thresholds }))
}
