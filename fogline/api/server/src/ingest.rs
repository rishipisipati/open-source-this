//! GSI ingest: `accept` (token check + enqueue, shared by `POST /api/gsi` and the
//! simulator), the single ingest worker, and the match lifecycle (start, ticks, end,
//! timeout, supersede, reopen, resume after restart).
//!
//! `Ingestor` is the state machine. The worker runs it in live mode (writes each game
//! second as it completes, updates the live view, emits SSE events). The seeder runs the
//! very same `Ingestor::process` in batch mode: ticks are buffered and written with one
//! UNNEST statement per table at finalization, and live-only work is skipped.

use crate::auth::{random_bytes, token_matches};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::state::{
    lock, read, write, AppState, Control, EndReason, Ended, IngestMsg, LiveMatch, LiveSeries,
    LiveStatus, LiveView, Source,
};
use chrono::{DateTime, Utc};
use fogline_engine::bench::{self, BenchContext, CurveBenchmark};
use fogline_engine::derive::{self, ItemEvent};
use fogline_engine::gsi::{Packet, Phase, Team};
use fogline_engine::moments::{Kind, Moment, Thresholds};
use fogline_engine::tick::{Frame, Inventory, Normalizer, Pushed, SecondBuffer, Tick};
use serde_json::Value;
use sqlx::PgPool;
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use tracing::{debug, info, warn};

/// Matches with fewer in-game seconds than this are discarded on timeout or stop.
pub const MIN_IN_GAME_S: usize = 120;
pub const SWEEP_EVERY: Duration = Duration::from_secs(30);

/// Token check, connection bookkeeping and enqueue. Never waits for the database.
/// Called by `POST /api/gsi` after reading the body and by the simulator task.
pub fn accept(
    state: &AppState,
    bytes: &[u8],
    source: Source,
    sim_seed: Option<u64>,
    received_at: DateTime<Utc>,
) -> ApiResult<()> {
    let value: Value =
        serde_json::from_slice(bytes).map_err(|e| ApiError::BadJson(e.to_string()))?;
    let token = value
        .get("auth")
        .and_then(|a| a.get("token"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let expected = *read(&state.gsi_hash);
    if token.is_empty() || !token_matches(token, &expected) {
        return Err(ApiError::BadGsiToken);
    }
    state.conn.packets_total.fetch_add(1, Ordering::Relaxed);
    *lock(&state.conn.last) = Some((received_at, Instant::now(), source));
    let msg = IngestMsg {
        value,
        source,
        sim_seed,
        received_at,
    };
    if state.ingest_tx.try_send(msg).is_err() {
        // Queue full (or worker gone): drop and count; the next packet carries full state.
        state.conn.packets_dropped.fetch_add(1, Ordering::Relaxed);
    }
    Ok(())
}

/// Benchmarks as of match start (your other complete matches on this hero).
#[derive(Debug, Clone, Default)]
pub struct StartBench {
    pub context: BenchContext,
    pub curve: CurveBenchmark,
}

pub async fn load_start_bench(db: &PgPool, hero_id: i32, exclude: i64) -> sqlx::Result<StartBench> {
    let rows = db::agg_rows(db, Some(hero_id), Some(exclude)).await?;
    let curves = db::nw_curves(db, hero_id, Some(exclude)).await?;
    let items = db::hero_item_rows(db, hero_id, Some(exclude)).await?;
    Ok(StartBench {
        context: bench::context(&rows, &items),
        curve: bench::curve_benchmark(hero_id, &rows, &curves),
    })
}

struct Current {
    id: i64,
    key: String,
    hero_id: i32,
    hero_name: String,
    team: Option<Team>,
    simulated: bool,
    started_at: DateTime<Utc>,
    last_packet_at: DateTime<Utc>,
    norm: Normalizer,
    buf: SecondBuffer,
    /// Payload of the pending second (the one that becomes its tick).
    pending_raw: Option<Value>,
    pending_abilities: Option<Value>,
    last_abilities: Option<Value>,
    ticks: Vec<Tick>,
    inventory: Vec<(i32, Inventory)>,
    // Rows not yet written (batch mode keeps everything here until finalization).
    unsaved_ticks: Vec<Tick>,
    unsaved_inventory: Vec<(i32, Inventory)>,
    unsaved_abilities: Vec<(i32, Value)>,
    unsaved_raw: Vec<(i32, DateTime<Utc>, Value)>,
    bench: StartBench,
    sent_items: usize,
    sent_moments: HashMap<(Kind, i32), Moment>,
}

pub enum Mode {
    Live(AppState),
    /// Seeding: no live view, no events, no raw payloads, one bulk write per table.
    Batch {
        thresholds: Thresholds,
    },
}

pub struct Ingestor {
    db: PgPool,
    mode: Mode,
    raw_keep: i64,
    current: Option<Current>,
    /// A match key that was already complete: late packets for it are ignored.
    ignored_key: Option<String>,
}

impl Ingestor {
    pub fn new(db: PgPool, mode: Mode, raw_keep: i64) -> Ingestor {
        Ingestor {
            db,
            mode,
            raw_keep,
            current: None,
            ignored_key: None,
        }
    }

    fn live(&self) -> Option<&AppState> {
        match &self.mode {
            Mode::Live(s) => Some(s),
            Mode::Batch { .. } => None,
        }
    }

    fn thresholds(&self) -> Thresholds {
        match &self.mode {
            Mode::Live(s) => *read(&s.thresholds),
            Mode::Batch { thresholds } => *thresholds,
        }
    }

    pub fn current_id(&self) -> Option<i64> {
        self.current.as_ref().map(|c| c.id)
    }

    /// Picks up a match left `live` by a previous run (restart): rebuilds the in-memory
    /// state from its ticks; the sweeper finalizes it if no packet comes back.
    pub async fn resume(&mut self) -> anyhow_lite::Result<()> {
        let row = sqlx::query!(
            r#"SELECT id, dota_match_id, hero_id, hero_name, team::text AS team, simulated, started_at, last_packet_at
               FROM matches WHERE status = 'live'"#
        )
        .fetch_optional(&self.db)
        .await?;
        if let Some(r) = row {
            info!(match_id = r.id, "resuming live match after restart");
            let cur = self
                .load_current(
                    r.id,
                    r.dota_match_id,
                    r.hero_id.into(),
                    r.hero_name,
                    r.team.as_deref().and_then(Team::parse),
                    r.simulated,
                    r.started_at,
                    r.last_packet_at,
                )
                .await?;
            self.current = Some(cur);
            self.publish_start();
            self.publish_second(None);
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn load_current(
        &self,
        id: i64,
        key: String,
        hero_id: i32,
        hero_name: String,
        team: Option<Team>,
        simulated: bool,
        started_at: DateTime<Utc>,
        last_packet_at: DateTime<Utc>,
    ) -> sqlx::Result<Current> {
        let ticks = db::load_ticks(&self.db, id).await?;
        let inventory = db::load_inventory(&self.db, id).await?;
        let bench = load_start_bench(&self.db, hero_id, id).await?;
        let last_inv = inventory.last().map(|e| e.1.clone()).unwrap_or_default();
        Ok(Current {
            id,
            key,
            hero_id,
            hero_name,
            team,
            simulated,
            started_at,
            last_packet_at,
            norm: Normalizer::resume(ticks.last().copied(), last_inv),
            buf: SecondBuffer::default(),
            pending_raw: None,
            pending_abilities: None,
            last_abilities: None,
            sent_items: derive::first_purchases(&inventory).len(),
            ticks,
            inventory,
            unsaved_ticks: Vec::new(),
            unsaved_inventory: Vec::new(),
            unsaved_abilities: Vec::new(),
            unsaved_raw: Vec::new(),
            bench,
            sent_moments: HashMap::new(),
        })
    }

    /// Handles one packet. Errors are logged by the caller; state stays consistent
    /// because every write is an idempotent upsert.
    pub async fn process(
        &mut self,
        value: Value,
        source: Source,
        sim_seed: Option<u64>,
        received_at: DateTime<Utc>,
    ) -> anyhow_lite::Result<()> {
        let pkt = Packet::from_value(value.clone());
        let phase = pkt.phase();
        if phase == Phase::Other {
            return Ok(());
        }
        let current_key = self.current.as_ref().map(|c| c.key.clone());
        let key = match pkt.match_key() {
            Some(k) => k.to_string(),
            None => match &current_key {
                Some(k) => k.clone(),
                None => {
                    let r: [u8; 12] =
                        random_bytes().map_err(|e| anyhow_lite::Error(e.to_string()))?;
                    format!(
                        "local-{}",
                        r.iter().map(|b| format!("{b:02x}")).collect::<String>()
                    )
                }
            },
        };
        if self.ignored_key.as_deref() == Some(key.as_str()) {
            return Ok(());
        }
        if current_key.as_deref() != Some(key.as_str()) {
            if phase == Phase::PostGame || !pkt.has_game_sections() {
                return Ok(()); // end of a match we never saw start, or no hero yet
            }
            if self.current.is_some() {
                self.finalize(EndReason::Superseded, None, received_at)
                    .await?;
            }
            if !self
                .start(&key, &pkt, source, sim_seed, received_at)
                .await?
            {
                self.ignored_key = Some(key);
                return Ok(());
            }
        }
        let Some(cur) = self.current.as_mut() else {
            return Ok(());
        };
        cur.last_packet_at = received_at;
        if let Some(frame) = cur.norm.frame(&pkt) {
            let abilities = pkt.abilities.0.clone().map(Value::Object);
            match cur.buf.push(frame) {
                Pushed::Started | Pushed::Replaced => {}
                Pushed::Finished(done) => {
                    let raw = cur.pending_raw.take();
                    let ab = cur.pending_abilities.take();
                    self.commit_second(*done, raw, ab, received_at).await?;
                }
                Pushed::Late(f) => debug!(t = f.tick.t, "late packet ignored"),
            }
            if let Some(cur) = self.current.as_mut() {
                if cur.buf.pending_t().is_some() {
                    cur.pending_raw = Some(value);
                    cur.pending_abilities = abilities;
                }
            }
        }
        if phase == Phase::PostGame || pkt.win_team().is_some() {
            self.finalize(EndReason::PostGame, pkt.win_team(), received_at)
                .await?;
        }
        Ok(())
    }

    /// Creates (or reopens) the match row. `false` when the key belongs to a finished match.
    async fn start(
        &mut self,
        key: &str,
        pkt: &Packet,
        source: Source,
        sim_seed: Option<u64>,
        received_at: DateTime<Utc>,
    ) -> anyhow_lite::Result<bool> {
        let hero_id = pkt.hero_id().unwrap_or(0);
        let hero_name = pkt
            .hero_name()
            .unwrap_or("npc_dota_hero_unknown")
            .to_string();
        let team = pkt.team();
        let simulated = source == Source::Simulator;
        let seed = sim_seed.map(|s| s as i64);
        let inserted = sqlx::query_scalar!(
            r#"INSERT INTO matches (dota_match_id, status, simulated, sim_seed, hero_id, hero_name, team, steam_id, started_at, last_packet_at)
               VALUES ($1, 'live', $2, $3, $4, $5, ($6::text)::team_side, $7, $8, $8)
               ON CONFLICT (dota_match_id) DO NOTHING RETURNING id"#,
            key,
            simulated,
            seed,
            hero_id.clamp(0, i32::from(i16::MAX)) as i16,
            hero_name,
            team.map(Team::as_str),
            pkt.steam_id(),
            received_at
        )
        .fetch_optional(&self.db)
        .await?;
        let id = match inserted {
            Some(id) => id,
            None => {
                let ex = sqlx::query!(
                    r#"SELECT id, status::text AS "status!", ended_reason, started_at FROM matches WHERE dota_match_id = $1"#,
                    key
                )
                .fetch_one(&self.db)
                .await?;
                let reopenable = ex.status == "live"
                    || (ex.status == "incomplete" && ex.ended_reason.as_deref() == Some("timeout"));
                if !reopenable {
                    return Ok(false);
                }
                info!(match_id = ex.id, "reopening match");
                sqlx::query!(
                    "UPDATE matches SET status = 'live', ended_at = NULL, ended_reason = NULL, result = 'unknown', last_packet_at = $2 WHERE id = $1",
                    ex.id,
                    received_at
                )
                .execute(&self.db)
                .await?;
                for q in [
                    sqlx::query!("DELETE FROM moments WHERE match_id = $1", ex.id),
                    sqlx::query!("DELETE FROM match_items WHERE match_id = $1", ex.id),
                    sqlx::query!("DELETE FROM match_deaths WHERE match_id = $1", ex.id),
                    sqlx::query!("DELETE FROM match_curves WHERE match_id = $1", ex.id),
                ] {
                    q.execute(&self.db).await?;
                }
                let cur = self
                    .load_current(
                        ex.id,
                        key.to_string(),
                        hero_id,
                        hero_name,
                        team,
                        simulated,
                        ex.started_at,
                        received_at,
                    )
                    .await?;
                self.current = Some(cur);
                self.publish_start();
                return Ok(true);
            }
        };
        info!(match_id = id, key, hero_id, simulated, "match started");
        let bench = load_start_bench(&self.db, hero_id, id).await?;
        self.current = Some(Current {
            id,
            key: key.to_string(),
            hero_id,
            hero_name,
            team,
            simulated,
            started_at: received_at,
            last_packet_at: received_at,
            norm: Normalizer::default(),
            buf: SecondBuffer::default(),
            pending_raw: None,
            pending_abilities: None,
            last_abilities: None,
            ticks: Vec::new(),
            inventory: Vec::new(),
            unsaved_ticks: Vec::new(),
            unsaved_inventory: Vec::new(),
            unsaved_abilities: Vec::new(),
            unsaved_raw: Vec::new(),
            bench,
            sent_items: 0,
            sent_moments: HashMap::new(),
        });
        self.publish_start();
        Ok(true)
    }

    /// A game second is complete: keep it in memory, write it (live) and update the view.
    async fn commit_second(
        &mut self,
        frame: Frame,
        raw: Option<Value>,
        abilities: Option<Value>,
        received_at: DateTime<Utc>,
    ) -> anyhow_lite::Result<()> {
        let live = matches!(self.mode, Mode::Live(_));
        let Some(cur) = self.current.as_mut() else {
            return Ok(());
        };
        let t = frame.tick.t;
        if cur.ticks.last().is_some_and(|last| last.t >= t) {
            return Ok(());
        }
        cur.ticks.push(frame.tick);
        cur.unsaved_ticks.push(frame.tick);
        if cur.inventory.last().map(|e| &e.1) != Some(&frame.inventory) {
            cur.inventory.push((t, frame.inventory.clone()));
            cur.unsaved_inventory.push((t, frame.inventory));
        }
        if let Some(ab) = abilities {
            if cur.last_abilities.as_ref() != Some(&ab) {
                cur.last_abilities = Some(ab.clone());
                cur.unsaved_abilities.push((t, ab));
            }
        }
        if live {
            if let Some(raw) = raw {
                cur.unsaved_raw.push((t, received_at, raw));
            }
            self.flush_writes().await?;
            self.publish_second(Some(t));
        }
        Ok(())
    }

    async fn flush_writes(&mut self) -> sqlx::Result<()> {
        let Some(cur) = self.current.as_mut() else {
            return Ok(());
        };
        db::upsert_ticks(&self.db, cur.id, &cur.unsaved_ticks).await?;
        db::upsert_inventory(&self.db, cur.id, &cur.unsaved_inventory).await?;
        db::upsert_abilities(&self.db, cur.id, &cur.unsaved_abilities).await?;
        db::upsert_raw(&self.db, cur.id, &cur.unsaved_raw).await?;
        sqlx::query!(
            "UPDATE matches SET last_packet_at = $2 WHERE id = $1",
            cur.id,
            cur.last_packet_at
        )
        .execute(&self.db)
        .await?;
        cur.unsaved_ticks.clear();
        cur.unsaved_inventory.clear();
        cur.unsaved_abilities.clear();
        cur.unsaved_raw.clear();
        Ok(())
    }

    /// Ends the current match. Post-game -> complete; timeout/superseded -> incomplete.
    /// Timed-out matches with under 2 minutes of game time are deleted.
    pub async fn finalize(
        &mut self,
        reason: EndReason,
        win: Option<Team>,
        now: DateTime<Utc>,
    ) -> anyhow_lite::Result<()> {
        if let Some(cur) = self.current.as_mut() {
            if let Some(f) = cur.buf.take() {
                let raw = cur.pending_raw.take();
                let ab = cur.pending_abilities.take();
                let at = cur.last_packet_at;
                // Commit without publishing in batch mode; live mode publishes the last second.
                self.commit_second(f, raw, ab, at).await?;
            }
        }
        self.flush_writes().await?;
        let Some(cur) = self.current.take() else {
            return Ok(());
        };
        let in_game = cur.ticks.iter().filter(|t| t.t >= 0).count();
        if reason != EndReason::PostGame && in_game < MIN_IN_GAME_S {
            info!(match_id = cur.id, in_game, "discarding short match");
            sqlx::query!("DELETE FROM matches WHERE id = $1", cur.id)
                .execute(&self.db)
                .await?;
            if let Some(state) = self.live() {
                *write(&state.live) = LiveView::default();
                state.emit("match", &serde_json::json!({ "kind": "ended", "match_id": cur.id, "result": "unknown", "duration_s": 0, "ended_reason": "discarded" }));
                state.emit("resync", &serde_json::json!({}));
            }
            return Ok(());
        }
        let thresholds = self.thresholds();
        let analysis = fogline_engine::analyze(
            &cur.ticks,
            &cur.inventory,
            &thresholds,
            &cur.bench.context,
            false,
        );
        let (status, result) = match reason {
            EndReason::PostGame => (
                "complete",
                match (win, cur.team) {
                    (Some(w), Some(t)) if w == t => "win",
                    (Some(_), Some(_)) => "loss",
                    _ => "unknown",
                },
            ),
            _ => ("incomplete", "unknown"),
        };
        let ended_at = if matches!(self.mode, Mode::Batch { .. }) {
            cur.last_packet_at
        } else {
            now
        };
        db::write_finalization(
            &self.db,
            db::FinalizeArgs {
                match_id: cur.id,
                hero_id: cur.hero_id,
                analysis: &analysis,
                status,
                result,
                reason: reason.as_str(),
                ended_at,
                last_packet_at: cur.last_packet_at,
                thresholds: &thresholds,
            },
        )
        .await?;
        info!(
            match_id = cur.id,
            status,
            result,
            reason = reason.as_str(),
            moments = analysis.moments.len(),
            "match finalized"
        );
        if let Some(state) = self.live() {
            db::prune_raw(&self.db, self.raw_keep).await?;
            {
                let mut v = write(&state.live);
                v.status = LiveStatus::Ended;
                v.ended = Some(Ended {
                    result: result.to_string(),
                    duration_s: analysis.series.duration,
                });
                v.ended_at = Some(Instant::now());
                for m in v.moments.iter_mut() {
                    m.open = false;
                }
            }
            state.emit(
                "match",
                &serde_json::json!({ "kind": "ended", "match_id": cur.id, "result": result, "duration_s": analysis.series.duration, "ended_reason": reason.as_str() }),
            );
            let mut sim = lock(&state.sim);
            if sim.match_id == Some(cur.id) {
                sim.t = Some(analysis.series.duration);
            }
        }
        Ok(())
    }

    fn publish_start(&mut self) {
        let Some(state) = self.live().cloned() else {
            return;
        };
        let Some(cur) = self.current.as_ref() else {
            return;
        };
        let hero = derive::hero_ref(cur.hero_id, &cur.hero_name);
        {
            let mut v = write(&state.live);
            *v = LiveView {
                status: LiveStatus::Live,
                match_info: Some(LiveMatch {
                    id: cur.id,
                    dota_match_id: cur.key.clone(),
                    hero,
                    team: cur.team.map(Team::as_str),
                    started_at: cur.started_at,
                    simulated: cur.simulated,
                }),
                benchmark: Some(cur.bench.curve.clone()),
                ..LiveView::default()
            };
        }
        {
            let mut sim = lock(&state.sim);
            if sim.match_key.as_deref() == Some(cur.key.as_str()) {
                sim.match_id = Some(cur.id);
            }
        }
        state.emit(
            "match",
            &serde_json::json!({ "kind": "started", "match_id": cur.id }),
        );
        state.emit("resync", &serde_json::json!({}));
    }

    /// Recomputes the live view from the in-memory series (O(n), well under 1 ms) and
    /// sends tick/item/moment events. `t = None` rebuilds without a tick event.
    fn publish_second(&mut self, t: Option<i32>) {
        let Some(state) = self.live().cloned() else {
            return;
        };
        let thresholds = *read(&state.thresholds);
        let Some(cur) = self.current.as_mut() else {
            return;
        };
        let Some(last) = cur.ticks.last().copied() else {
            return;
        };
        let an = fogline_engine::analyze(
            &cur.ticks,
            &cur.inventory,
            &thresholds,
            &cur.bench.context,
            true,
        );
        let lh_rate = an.series.lh_per_min();
        let items: Vec<ItemEvent> =
            derive::item_events(&an.purchases, &cur.bench.context.item_medians);
        let inv = cur
            .inventory
            .last()
            .map(|e| e.1.clone())
            .unwrap_or_default();
        let latest = derive::snapshot(&last, &inv, true);
        if t.is_some() {
            let rate = if last.t >= 0 {
                lh_rate.last().copied().unwrap_or(0.0)
            } else {
                0.0
            };
            state.emit("tick", &derive::live_tick(&last, rate));
            for it in items.iter().skip(cur.sent_items) {
                state.emit("item", it);
            }
        }
        cur.sent_items = items.len();
        for m in &an.moments {
            if cur.sent_moments.get(&m.key()) != Some(m) {
                if t.is_some() {
                    state.emit("moment", m);
                }
                cur.sent_moments.insert(m.key(), m.clone());
            }
        }
        let mut v = write(&state.live);
        v.latest = Some(latest);
        v.series = Some(LiveSeries {
            start_t: 0,
            step_s: 1,
            net_worth: an.series.net_worth.clone(),
            lh_per_min: lh_rate,
        });
        v.items = items;
        v.moments = an.moments;
        drop(v);
        let mut sim = lock(&state.sim);
        if sim.match_id == Some(cur.id) {
            sim.t = Some(last.t);
        }
    }

    /// Timeout sweep: finalize when the last packet is older than the timeout.
    pub async fn sweep(&mut self, timeout_s: i64, now: DateTime<Utc>) -> anyhow_lite::Result<()> {
        let stale = self
            .current
            .as_ref()
            .is_some_and(|c| (now - c.last_packet_at).num_seconds() > timeout_s);
        if stale {
            warn!("live match timed out");
            self.finalize(EndReason::Timeout, None, now).await?;
        }
        Ok(())
    }

    pub fn current_is_simulated(&self) -> bool {
        self.current.as_ref().is_some_and(|c| c.simulated)
    }
}

/// The single ingest worker: packets in arrival order, plus control messages.
pub async fn run_worker(
    state: AppState,
    mut rx: mpsc::Receiver<IngestMsg>,
    mut control: mpsc::UnboundedReceiver<Control>,
) {
    let mut ing = Ingestor::new(
        state.db.clone(),
        Mode::Live(state.clone()),
        state.cfg.raw_keep_matches,
    );
    if let Err(e) = ing.resume().await {
        warn!(error = %e, "could not resume live match");
    }
    loop {
        tokio::select! {
            msg = rx.recv() => {
                let Some(msg) = msg else { break };
                if let Err(e) = ing.process(msg.value, msg.source, msg.sim_seed, msg.received_at).await {
                    warn!(error = %e, "ingest failed for one packet");
                }
            }
            c = control.recv() => {
                let Some(c) = c else { break };
                match c {
                    Control::Sweep => {
                        if let Err(e) = ing.sweep(state.cfg.match_timeout_s, Utc::now()).await {
                            warn!(error = %e, "sweep failed");
                        }
                    }
                    Control::StopLive { reason, only_simulated, reply } => {
                        // Packets queued before the stop belong to this match: process them first.
                        while let Ok(msg) = rx.try_recv() {
                            if let Err(e) = ing.process(msg.value, msg.source, msg.sim_seed, msg.received_at).await {
                                warn!(error = %e, "ingest failed for one packet");
                            }
                        }
                        if ing.current_id().is_some() && (!only_simulated || ing.current_is_simulated()) {
                            if let Err(e) = ing.finalize(reason, None, Utc::now()).await {
                                warn!(error = %e, "finalize on stop failed");
                            }
                        }
                        let _ = reply.send(());
                    }
                }
            }
        }
    }
}

/// Sends a sweep request every 30 s.
pub async fn run_sweeper(state: AppState) {
    let mut iv = tokio::time::interval(SWEEP_EVERY);
    loop {
        iv.tick().await;
        if state.control_tx.send(Control::Sweep).is_err() {
            break;
        }
    }
}

/// Minimal error type for the worker (keeps `anyhow` out of the dependency tree).
pub mod anyhow_lite {
    #[derive(Debug)]
    pub struct Error(pub String);
    impl std::fmt::Display for Error {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(&self.0)
        }
    }
    impl From<sqlx::Error> for Error {
        fn from(e: sqlx::Error) -> Self {
            Error(e.to_string())
        }
    }
    pub type Result<T> = std::result::Result<T, Error>;
}
