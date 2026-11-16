//! Fleet snapshot, health bands, summary and the SSE stream.

use std::convert::Infallible;
use std::time::Duration;

use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::Json;
use futures_util::stream::{self, Stream};
use sqlx::PgPool;
use time::OffsetDateTime;
use tokio::sync::broadcast::error::RecvError;
use uuid::Uuid;

use crate::error::{AppResult, Problem};
use crate::events::{Events, StreamEvent};
use crate::models::{
    DeviceLive, DeviceStatus, DeviceTile, FleetSnapshot, FleetSummary, OpenAlertCounts, Os, Role, Severity,
};
use crate::state::AppState;

/// Band from the worst of cpu, mem and disk used: <60 = 0, 60-75 = 1, 75-85 = 2, 85-93 = 3,
/// >=93 or any open critical alert = 4.
pub fn health(cpu: f32, mem: f32, disk_free: f32, has_critical: bool) -> u8 {
    if has_critical {
        return 4;
    }
    let worst = cpu.max(mem).max(100.0 - disk_free);
    match worst {
        w if w >= 93.0 => 4,
        w if w >= 85.0 => 3,
        w if w >= 75.0 => 2,
        w if w >= 60.0 => 1,
        _ => 0,
    }
}

pub struct TileRow {
    pub id: Uuid,
    pub hostname: String,
    pub client_id: Uuid,
    pub os: Os,
    pub role: Role,
    pub tags: Vec<String>,
    pub status: DeviceStatus,
    pub cpu: Option<f32>,
    pub mem: Option<f32>,
    pub disk_free: Option<f32>,
    pub last_seen: Option<OffsetDateTime>,
    pub open_alert_count: i64,
    pub worst_rank: Option<i32>,
}

impl TileRow {
    pub fn into_tile(self) -> DeviceTile {
        let worst = self.worst_rank.and_then(Severity::from_rank);
        let (cpu, mem, disk_free) = (self.cpu.unwrap_or(0.0), self.mem.unwrap_or(0.0), self.disk_free.unwrap_or(100.0));
        DeviceTile {
            live: DeviceLive {
                id: self.id,
                status: self.status,
                cpu,
                mem,
                disk_free,
                health: health(cpu, mem, disk_free, worst == Some(Severity::Critical)),
                open_alert_count: self.open_alert_count,
                worst_severity: worst,
                last_seen: self.last_seen,
            },
            hostname: self.hostname,
            client_id: self.client_id,
            os: self.os,
            role: self.role,
            tags: self.tags,
        }
    }
}

/// Tiles for all devices (ids = None) or the given ids, ordered by hostname.
pub async fn fetch_tiles(db: &PgPool, ids: Option<&[Uuid]>) -> AppResult<Vec<DeviceTile>> {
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
           WHERE ($1::uuid[] IS NULL OR d.id = ANY($1))
           ORDER BY d.hostname"#,
        ids as Option<&[Uuid]>
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(TileRow::into_tile).collect())
}

pub async fn summary(db: &PgPool) -> AppResult<FleetSummary> {
    let d = sqlx::query!(
        r#"SELECT count(*) AS "total!",
                  count(*) FILTER (WHERE status = 'online') AS "online!",
                  count(*) FILTER (WHERE status = 'degraded') AS "degraded!",
                  count(*) FILTER (WHERE status = 'offline') AS "offline!"
           FROM devices"#
    )
    .fetch_one(db)
    .await?;
    let a = sqlx::query!(
        r#"SELECT count(*) FILTER (WHERE severity = 'critical') AS "critical!",
                  count(*) FILTER (WHERE severity = 'warning') AS "warning!",
                  count(*) FILTER (WHERE severity = 'info') AS "info!",
                  count(*) AS "total!"
           FROM alerts WHERE state <> 'resolved'"#
    )
    .fetch_one(db)
    .await?;
    Ok(FleetSummary {
        total: d.total,
        online: d.online,
        degraded: d.degraded,
        offline: d.offline,
        open_alerts: OpenAlertCounts { critical: a.critical, warning: a.warning, info: a.info, total: a.total },
    })
}

#[utoipa::path(get, path = "/api/fleet", tag = "fleet", operation_id = "getFleetSnapshot",
    responses((status = 200, description = "Snapshot.", body = FleetSnapshot),
              (status = 401, description = "No valid session.", body = Problem)))]
pub async fn snapshot(State(state): State<AppState>) -> AppResult<Json<FleetSnapshot>> {
    // Read seq first: anything published after this is newer than the snapshot.
    let seq = state.events.current_seq();
    let devices = fetch_tiles(&state.db, None).await?;
    let summary = summary(&state.db).await?;
    let tags = sqlx::query_scalar!(r#"SELECT DISTINCT unnest(tags) AS "tag!" FROM devices ORDER BY 1"#)
        .fetch_all(&state.db)
        .await?;
    Ok(Json(FleetSnapshot {
        seq,
        generated_at: OffsetDateTime::now_utc(),
        sample_interval_seconds: state.config.checkin_seconds,
        summary,
        tags,
        devices,
    }))
}

/// Coalesce devices marked dirty since the last tick into one fleet.delta.
pub async fn emit_delta(state: &AppState) -> AppResult<()> {
    let ids = state.events.take_dirty();
    if ids.is_empty() {
        return Ok(());
    }
    let devices: Vec<DeviceLive> = match fetch_tiles(&state.db, Some(&ids)).await {
        Ok(tiles) => tiles.into_iter().map(|t| t.live).collect(),
        Err(e) => {
            state.events.mark_dirty(ids);
            return Err(e);
        }
    };
    let summary = summary(&state.db).await?;
    let ts = OffsetDateTime::now_utc();
    state.events.publish(|seq| StreamEvent::FleetDelta { seq, ts, devices, summary });
    Ok(())
}

fn to_sse(seq: u64, event: &'static str, data: String) -> Event {
    Event::default().event(event).id(seq.to_string()).data(data)
}

#[utoipa::path(get, path = "/api/fleet/stream", tag = "fleet", operation_id = "streamFleet",
    responses((status = 200, description = "Event stream.", body = StreamEvent, content_type = "text/event-stream"),
              (status = 401, description = "No valid session.", body = Problem)))]
pub async fn stream(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = state.events.subscribe();
    let seq = state.events.current_seq();
    let mut first = vec![Events::frame(&StreamEvent::Hello {
        seq,
        server_time: OffsetDateTime::now_utc(),
        sample_interval_seconds: state.config.checkin_seconds,
    })];
    let last_id = headers.get("last-event-id").and_then(|v| v.to_str().ok()).and_then(|v| v.trim().parse::<u64>().ok());
    if last_id.is_some_and(|id| id < seq) {
        first.push(Events::frame(&StreamEvent::Resync { seq, reason: "gap" }));
    }
    let initial = stream::iter(first.into_iter().map(|f| Ok(to_sse(f.seq, f.event, f.data))));
    let events = state.events.clone();
    let live = stream::unfold((rx, events), |(mut rx, events)| async move {
        match rx.recv().await {
            Ok(p) => Some((Ok(to_sse(p.seq, p.event, p.data.clone())), (rx, events))),
            Err(RecvError::Lagged(_)) => {
                let f = Events::frame(&StreamEvent::Resync { seq: events.current_seq(), reason: "lagged" });
                Some((Ok(to_sse(f.seq, f.event, f.data)), (rx, events)))
            }
            Err(RecvError::Closed) => None,
        }
    });
    use futures_util::StreamExt;
    Sse::new(initial.chain(live)).keep_alive(KeepAlive::new().interval(Duration::from_secs(15)).text("ping"))
}

#[cfg(test)]
mod tests {
    use super::health;

    #[test]
    fn health_bands() {
        assert_eq!(health(10.0, 20.0, 90.0, false), 0);
        assert_eq!(health(60.0, 20.0, 90.0, false), 1);
        assert_eq!(health(10.0, 80.0, 90.0, false), 2);
        assert_eq!(health(10.0, 20.0, 10.0, false), 3); // 90% used
        assert_eq!(health(93.0, 20.0, 90.0, false), 4);
        assert_eq!(health(1.0, 1.0, 99.0, true), 4);
    }
}
