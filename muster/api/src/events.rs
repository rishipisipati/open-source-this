//! SSE fan-out: one bounded broadcast channel of pre-serialized events plus a dirty-device set
//! that the ticker coalesces into one `fleet.delta` per tick.

use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use time::OffsetDateTime;
use tokio::sync::broadcast;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::models::{AlertSummary, DeviceLive, FleetSummary, Rollout, RunStatus, RunStatusCounts};

/// JSON payload of each SSE message; `type` equals the SSE `event:` name.
#[derive(Debug, Serialize, ToSchema)]
#[serde(tag = "type")]
pub enum StreamEvent {
    #[serde(rename = "hello")]
    Hello {
        seq: u64,
        #[serde(with = "time::serde::rfc3339")]
        server_time: OffsetDateTime,
        sample_interval_seconds: u64,
    },
    #[serde(rename = "fleet.delta")]
    FleetDelta {
        seq: u64,
        #[serde(with = "time::serde::rfc3339")]
        ts: OffsetDateTime,
        devices: Vec<DeviceLive>,
        summary: FleetSummary,
    },
    #[serde(rename = "alert.opened")]
    AlertOpened { seq: u64, alert: AlertSummary },
    #[serde(rename = "alert.updated")]
    AlertUpdated { seq: u64, alert: AlertSummary },
    #[serde(rename = "run.result")]
    RunResult {
        seq: u64,
        run_id: Uuid,
        device_id: Uuid,
        status: RunStatus,
        exit_code: Option<i32>,
        status_counts: RunStatusCounts,
    },
    #[serde(rename = "rollout.progress")]
    RolloutProgress { seq: u64, rollout: Rollout },
    #[serde(rename = "resync")]
    Resync { seq: u64, reason: &'static str },
}

impl StreamEvent {
    pub fn name(&self) -> &'static str {
        match self {
            StreamEvent::Hello { .. } => "hello",
            StreamEvent::FleetDelta { .. } => "fleet.delta",
            StreamEvent::AlertOpened { .. } => "alert.opened",
            StreamEvent::AlertUpdated { .. } => "alert.updated",
            StreamEvent::RunResult { .. } => "run.result",
            StreamEvent::RolloutProgress { .. } => "rollout.progress",
            StreamEvent::Resync { .. } => "resync",
        }
    }
}

/// An event serialized once and shared by every subscriber.
#[derive(Debug)]
pub struct Published {
    pub seq: u64,
    pub event: &'static str,
    pub data: String,
}

pub struct Events {
    tx: broadcast::Sender<Arc<Published>>,
    seq: AtomicU64,
    dirty: Mutex<HashSet<Uuid>>,
}

impl Default for Events {
    fn default() -> Self {
        Self::new()
    }
}

impl Events {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(1024);
        Self { tx, seq: AtomicU64::new(0), dirty: Mutex::new(HashSet::new()) }
    }

    pub fn current_seq(&self) -> u64 {
        self.seq.load(Ordering::SeqCst)
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Arc<Published>> {
        self.tx.subscribe()
    }

    /// Serialize a frame without consuming a sequence number (hello / resync for one client).
    pub fn frame(ev: &StreamEvent) -> Published {
        let seq = match ev {
            StreamEvent::Hello { seq, .. } | StreamEvent::Resync { seq, .. } => *seq,
            _ => 0,
        };
        Published { seq, event: ev.name(), data: serde_json::to_string(ev).unwrap_or_default() }
    }

    /// Assign the next sequence number, serialize once and broadcast. No receivers is fine.
    pub fn publish(&self, build: impl FnOnce(u64) -> StreamEvent) {
        let seq = self.seq.fetch_add(1, Ordering::SeqCst) + 1;
        let ev = build(seq);
        match serde_json::to_string(&ev) {
            Ok(data) => {
                let _ = self.tx.send(Arc::new(Published { seq, event: ev.name(), data }));
            }
            Err(e) => tracing::error!(error = %e, "failed to serialize stream event"),
        }
    }

    pub fn mark_dirty(&self, ids: impl IntoIterator<Item = Uuid>) {
        let mut set = self.dirty.lock().unwrap_or_else(|p| p.into_inner());
        set.extend(ids);
    }

    pub fn take_dirty(&self) -> Vec<Uuid> {
        let mut set = self.dirty.lock().unwrap_or_else(|p| p.into_inner());
        set.drain().collect()
    }
}
