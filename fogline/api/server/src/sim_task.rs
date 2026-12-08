//! Simulator control. A running simulation is a tokio task that serializes each
//! `engine::sim` payload to bytes, puts the real GSI token in it and calls
//! `ingest::accept` (the exact function behind `POST /api/gsi`), sleeping
//! `FOGLINE_SIM_PACKET_MS / speed` between packets (500 ms at 1x, like Dota).

use crate::auth::derive_gsi_token;
use crate::error::{ApiError, ApiResult};
use crate::ingest;
use crate::state::{lock, read, AppState, Control, EndReason, LiveStatus, SimulatorStatus, Source};
use chrono::Utc;
use fogline_engine::sim::{Profile, SimConfig, Simulator, PRE_GAME_S, SIM_HEROES};
use std::time::Duration;
use tokio::sync::oneshot;

pub const SPEEDS: [u32; 5] = [1, 2, 5, 10, 20];
pub const MAX_SEED: u64 = (1u64 << 53) - 1;
/// A real game that sent packets this recently blocks the simulator.
pub const REAL_GAME_GRACE_MS: u64 = 120_000;
/// The simulator waits while the ingest queue has less free room than this, so a fast
/// run never makes `accept` drop packets.
const QUEUE_HEADROOM: usize = 64;

pub fn validate_speed(v: Option<&serde_json::Value>) -> ApiResult<u32> {
    match v.and_then(serde_json::Value::as_u64) {
        Some(s) if SPEEDS.contains(&(s as u32)) && s <= 20 => Ok(s as u32),
        _ => Err(ApiError::field(
            "speed",
            "Choose a speed of 1, 2, 5, 10 or 20.",
        )),
    }
}

pub async fn current_token(state: &AppState) -> ApiResult<String> {
    let nonce = sqlx::query_scalar!("SELECT gsi_token_nonce FROM app_settings WHERE id = 1")
        .fetch_one(&state.db)
        .await?;
    derive_gsi_token(&state.secret, &nonce)
}

pub async fn start(state: &AppState, body: &serde_json::Value) -> ApiResult<SimulatorStatus> {
    let mut errors = Vec::new();
    let speed = validate_speed(body.get("speed"));
    let seed = match body.get("seed") {
        None | Some(serde_json::Value::Null) => None,
        Some(v) => match v.as_u64() {
            Some(s) if s <= MAX_SEED => Some(s),
            _ => {
                errors.push(fogline_engine::moments::FieldError {
                    field: "seed".into(),
                    message: "Enter a whole number from 0 to 9,007,199,254,740,991.".into(),
                });
                None
            }
        },
    };
    let hero_id = match body.get("hero_id") {
        None | Some(serde_json::Value::Null) => None,
        Some(v) => match v.as_i64() {
            Some(h) if SIM_HEROES.contains(&(h as i32)) => Some(h as i32),
            _ => {
                errors.push(fogline_engine::moments::FieldError {
                    field: "hero_id".into(),
                    message: "Pick one of the simulator's heroes (2, 5, 8, 11, 26, 44).".into(),
                });
                None
            }
        },
    };
    let speed = match speed {
        Ok(s) => s,
        Err(ApiError::Validation(mut e)) => {
            e.append(&mut errors);
            return Err(ApiError::Validation(e));
        }
        Err(e) => return Err(e),
    };
    if !errors.is_empty() {
        return Err(ApiError::Validation(errors));
    }
    if lock(&state.sim).running {
        return Err(ApiError::Conflict(
            "The simulator is already running",
            "Stop it before starting another run.".into(),
        ));
    }
    let conn = state.connection();
    // Only a recorded real match blocks the simulator. Dota also sends heartbeat packets
    // from the main menu and hero select, and those must not lock the simulator out.
    let real_match_live = {
        let live = read(&state.live);
        live.status == LiveStatus::Live && live.match_info.as_ref().is_some_and(|m| !m.simulated)
    };
    if real_match_live
        && conn.source == Some(Source::Game)
        && conn
            .last_packet_age_ms
            .is_some_and(|a| a < REAL_GAME_GRACE_MS)
    {
        let age_s = conn.last_packet_age_ms.unwrap_or(0) / 1000;
        return Err(ApiError::Conflict(
            "A match is in progress",
            format!("A real Dota match sent packets {age_s} s ago. Stop it before running the simulator."),
        ));
    }
    let seed = match seed {
        Some(s) => s,
        None => {
            let b: [u8; 8] = crate::auth::random_bytes()?;
            u64::from_le_bytes(b) & MAX_SEED
        }
    };
    let token = current_token(state).await?;
    let key = format!("sim-{seed}-{}", Utc::now().timestamp_millis());
    let sim = Simulator::new(SimConfig {
        seed,
        hero_id,
        profile: Profile::normal(),
        match_key: key.clone(),
        token,
    })
    .map_err(|e| ApiError::field("hero_id", e.to_string()))?;
    let run = {
        let mut s = lock(&state.sim);
        if s.running {
            return Err(ApiError::Conflict(
                "The simulator is already running",
                "Stop it before starting another run.".into(),
            ));
        }
        s.running = true;
        s.speed = speed;
        s.seed = Some(seed);
        s.hero_id = Some(sim.hero_id());
        s.match_key = Some(key);
        s.match_id = None;
        s.t = Some(-PRE_GAME_S);
        s.duration_s = Some(sim.planned_duration());
        s.run += 1;
        s.run
    };
    let task_state = state.clone();
    let handle = tokio::spawn(async move { run_sim(task_state, sim, seed, run).await });
    {
        let mut s = lock(&state.sim);
        if s.run == run && s.running {
            s.task = Some(handle);
        }
    }
    Ok(state.sim_status())
}

async fn run_sim(state: AppState, sim: Simulator, seed: u64, run: u64) {
    let base_ms = state.cfg.sim_packet_interval_ms.max(1);
    for pkt in sim {
        while state.ingest_tx.capacity() < QUEUE_HEADROOM {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let speed = {
            let mut s = lock(&state.sim);
            if s.run != run || !s.running {
                return;
            }
            s.t = Some(pkt.clock_time);
            s.speed.max(1)
        };
        match serde_json::to_vec(&pkt.payload) {
            Ok(bytes) => {
                if let Err(e) =
                    ingest::accept(&state, &bytes, Source::Simulator, Some(seed), Utc::now())
                {
                    tracing::warn!(error = %e, "simulator packet rejected");
                }
            }
            Err(e) => tracing::warn!(error = %e, "simulator payload did not serialize"),
        }
        tokio::time::sleep(Duration::from_micros(base_ms * 1000 / u64::from(speed))).await;
    }
    let mut s = lock(&state.sim);
    if s.run == run {
        s.running = false;
        s.task = None;
    }
}

pub fn set_speed(state: &AppState, body: &serde_json::Value) -> ApiResult<SimulatorStatus> {
    let speed = validate_speed(body.get("speed"))?;
    {
        let mut s = lock(&state.sim);
        if !s.running {
            return Err(ApiError::Conflict(
                "The simulator is not running",
                "Start a simulated match first.".into(),
            ));
        }
        s.speed = speed;
    }
    Ok(state.sim_status())
}

/// Stops the task and finalizes the partial simulated match as a timeout (or discards
/// it under 2 minutes of game time). Idempotent.
pub async fn stop(state: &AppState) -> SimulatorStatus {
    let handle = {
        let mut s = lock(&state.sim);
        s.running = false;
        s.run += 1;
        s.task.take()
    };
    if let Some(h) = handle {
        h.abort();
    }
    let live_sim = {
        let v = read(&state.live);
        v.status == LiveStatus::Live && v.match_info.as_ref().is_some_and(|m| m.simulated)
    };
    if live_sim {
        let (tx, rx) = oneshot::channel();
        if state
            .control_tx
            .send(Control::StopLive {
                reason: EndReason::Timeout,
                only_simulated: true,
                reply: tx,
            })
            .is_ok()
        {
            let _ = tokio::time::timeout(Duration::from_secs(20), rx).await;
        }
    }
    state.sim_status()
}
