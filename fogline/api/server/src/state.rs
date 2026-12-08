//! Shared application state: DB pool, config, in-memory live view, connection stats,
//! SSE broadcast, ingest queue and simulator control.

use crate::auth::LoginLimiter;
use crate::config::Config;
use chrono::{DateTime, Utc};
use fogline_engine::bench::CurveBenchmark;
use fogline_engine::constants::HeroRef;
use fogline_engine::derive::{ItemEvent, Snapshot};
use fogline_engine::moments::{Moment, Thresholds};
use serde::Serialize;
use sqlx::PgPool;
use std::ops::Deref;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, mpsc, oneshot};

/// Lock helpers that recover from poisoning (the data is plain state; a panic elsewhere
/// must not take the server down with it).
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
pub fn read<T>(m: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    m.read().unwrap_or_else(|e| e.into_inner())
}
pub fn write<T>(m: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    m.write().unwrap_or_else(|e| e.into_inner())
}

pub const INGEST_QUEUE: usize = 1024;
pub const EVENTS_CAPACITY: usize = 1024;
/// `/api/live` goes back to idle this long after a match ended.
pub const LIVE_IDLE_AFTER: Duration = Duration::from_secs(30 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Game,
    Simulator,
}

/// One accepted GSI packet on its way to the ingest worker.
#[derive(Debug)]
pub struct IngestMsg {
    pub value: serde_json::Value,
    pub source: Source,
    pub sim_seed: Option<u64>,
    pub received_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndReason {
    PostGame,
    Timeout,
    Superseded,
}

impl EndReason {
    pub fn as_str(self) -> &'static str {
        match self {
            EndReason::PostGame => "post_game",
            EndReason::Timeout => "timeout",
            EndReason::Superseded => "superseded",
        }
    }
}

/// Out-of-band requests to the ingest worker (never dropped, unlike packets).
#[derive(Debug)]
pub enum Control {
    /// Finalize the live match as timed out if its last packet is too old.
    Sweep,
    /// Process every queued packet, then finalize the live match (simulator stop).
    StopLive {
        reason: EndReason,
        only_simulated: bool,
        reply: oneshot::Sender<()>,
    },
}

/// A server-sent event: name + JSON data.
#[derive(Debug, Clone)]
pub struct Event {
    pub name: &'static str,
    pub data: String,
}

#[derive(Default)]
pub struct ConnState {
    pub packets_total: AtomicU64,
    pub packets_dropped: AtomicU64,
    pub last: Mutex<Option<(DateTime<Utc>, Instant, Source)>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Connection {
    pub state: &'static str,
    pub last_packet_at: Option<DateTime<Utc>>,
    pub last_packet_age_ms: Option<u64>,
    pub source: Option<Source>,
    pub packets_total: u64,
    pub packets_dropped: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LiveStatus {
    #[default]
    Idle,
    Live,
    Ended,
}

#[derive(Debug, Clone, Serialize)]
pub struct LiveMatch {
    pub id: i64,
    pub dota_match_id: String,
    pub hero: HeroRef,
    pub team: Option<&'static str>,
    pub started_at: DateTime<Utc>,
    pub simulated: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct LiveSeries {
    pub start_t: i32,
    pub step_s: i32,
    pub net_worth: Vec<i32>,
    pub lh_per_min: Vec<f32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Ended {
    pub result: String,
    pub duration_s: i32,
}

/// In-memory state of the current or just-ended match, written by the ingest worker.
#[derive(Debug, Clone, Default)]
pub struct LiveView {
    pub status: LiveStatus,
    pub match_info: Option<LiveMatch>,
    pub latest: Option<Snapshot>,
    pub series: Option<LiveSeries>,
    pub items: Vec<ItemEvent>,
    pub moments: Vec<Moment>,
    pub benchmark: Option<CurveBenchmark>,
    pub ended: Option<Ended>,
    pub ended_at: Option<Instant>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SimulatorStatus {
    pub running: bool,
    pub speed: u32,
    pub seed: Option<u64>,
    pub hero_id: Option<i32>,
    pub match_id: Option<i64>,
    pub t: Option<i32>,
    pub duration_s: Option<i32>,
}

pub struct SimControl {
    pub running: bool,
    pub speed: u32,
    pub seed: Option<u64>,
    pub hero_id: Option<i32>,
    pub match_key: Option<String>,
    pub match_id: Option<i64>,
    pub t: Option<i32>,
    pub duration_s: Option<i32>,
    pub task: Option<tokio::task::JoinHandle<()>>,
    pub run: u64,
}

impl Default for SimControl {
    fn default() -> Self {
        SimControl {
            running: false,
            speed: 10,
            seed: None,
            hero_id: None,
            match_key: None,
            match_id: None,
            t: None,
            duration_s: None,
            task: None,
            run: 0,
        }
    }
}

pub struct Inner {
    pub db: PgPool,
    pub cfg: Config,
    pub secret: [u8; 32],
    /// sha256 of the current GSI token (cached; the DB holds the same value).
    pub gsi_hash: RwLock<[u8; 32]>,
    pub thresholds: RwLock<Thresholds>,
    pub conn: ConnState,
    pub live: RwLock<LiveView>,
    pub events: broadcast::Sender<Event>,
    pub ingest_tx: mpsc::Sender<IngestMsg>,
    pub control_tx: mpsc::UnboundedSender<Control>,
    pub sim: Mutex<SimControl>,
    pub limiter: Mutex<LoginLimiter>,
}

#[derive(Clone)]
pub struct AppState(pub Arc<Inner>);

impl Deref for AppState {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

impl AppState {
    pub fn emit<T: Serialize>(&self, name: &'static str, data: &T) {
        if let Ok(data) = serde_json::to_string(data) {
            // No receivers is fine.
            let _ = self.events.send(Event { name, data });
        }
    }

    pub fn connection(&self) -> Connection {
        let last = *lock(&self.conn.last);
        let in_match = read(&self.live).status == LiveStatus::Live;
        let (at, age, source) = match last {
            Some((at, instant, src)) => (
                Some(at),
                Some(instant.elapsed().as_millis() as u64),
                Some(src),
            ),
            None => (None, None, None),
        };
        let receiving_ms = if in_match { 5_000 } else { 35_000 };
        let state = match age {
            Some(a) if a <= receiving_ms => "receiving",
            Some(a) if a <= 120_000 => "stale",
            _ => "not_connected",
        };
        Connection {
            state,
            last_packet_at: at,
            last_packet_age_ms: age,
            source,
            packets_total: self.conn.packets_total.load(Ordering::Relaxed),
            packets_dropped: self.conn.packets_dropped.load(Ordering::Relaxed),
        }
    }

    pub fn sim_status(&self) -> SimulatorStatus {
        let s = lock(&self.sim);
        SimulatorStatus {
            running: s.running,
            speed: s.speed,
            seed: s.seed,
            hero_id: s.hero_id,
            match_id: s.match_id,
            t: s.t,
            duration_s: s.duration_s,
        }
    }
}
