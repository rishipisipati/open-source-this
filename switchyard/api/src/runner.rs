//! Live runner (ADR §6): a tokio interval tick in the API process advances live enrollments with
//! the same engine as simulate and writes enrollments, the step journal and the outbox.
//! Each phase is one transaction; rows are claimed with FOR UPDATE SKIP LOCKED so replicas are safe;
//! the outbox unique key makes a re-run after a crash a no-op.

use chrono::{DateTime, Duration, Utc};
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use std::collections::HashMap;

use crate::domain::engine::{self, Arm, Ctx, Effect, Input, Output, State, Tpl};
use crate::domain::graph::{self, Compiled, Graph, ReEntry};
use crate::domain::guardrails::{Guardrails, LedgerEntry};
use crate::domain::replay::Journey;
use crate::domain::rules::RuleGroup;
use crate::domain::{ts_string, Channel, History};
use crate::error::AppResult;
use crate::store::live::{self, EnrollmentRow, EnrollmentWrite, OutboxWrite, StepWrite};
use crate::store::profiles::{self, Population};
use crate::store::catalog;

const EVENT_BATCH: i64 = 1000;
const DUE_BATCH: i64 = 500;
/// Longest frequency-cap window (guardrails CHECK), for ledger loads.
const MAX_CAP_HOURS: i64 = 168;

/// Segments, templates and guardrails as the engine needs them (simulate + runner).
pub struct EngineInputs {
    pub segments: HashMap<i64, RuleGroup>,
    pub templates: HashMap<i64, Tpl>,
    pub guardrails: Guardrails,
}

pub async fn engine_inputs(conn: &mut PgConnection) -> AppResult<EngineInputs> {
    let segments = catalog::segments(&mut *conn)
        .await?
        .into_iter()
        .filter_map(|s| serde_json::from_value::<RuleGroup>(s.rules).ok().map(|r| (s.id, r)))
        .collect();
    let templates = catalog::templates(&mut *conn, None)
        .await?
        .into_iter()
        .filter_map(|t| Channel::parse(&t.channel).map(|c| (t.id, Tpl::new(t.id, &t.name, c, t.subject.as_deref(), &t.body))))
        .collect();
    let guardrails = catalog::guardrails(&mut *conn).await?.domain();
    Ok(EngineInputs { segments, templates, guardrails })
}

pub struct Live {
    pub versions: HashMap<(i64, i32), Compiled>,
    /// (journey, current version) of live journeys.
    pub current: Vec<(i64, i32)>,
    pub inputs: EngineInputs,
    pub lookback_days: i64,
}

pub async fn load_live(conn: &mut PgConnection) -> AppResult<Live> {
    let inputs = engine_inputs(&mut *conn).await?;
    let mut versions = HashMap::new();
    let mut current = Vec::new();
    let mut lookback_days = 7;
    for v in live::live_versions(&mut *conn).await? {
        let Some(c) = serde_json::from_value::<Graph>(v.graph).ok().and_then(|g| graph::compile(&g)) else {
            continue;
        };
        let j = Journey::new(&c, v.journey_id, &inputs.segments, &inputs.guardrails, &inputs.templates);
        lookback_days = lookback_days.max(j.lookback_days());
        if v.is_current {
            current.push((v.journey_id, v.version));
        }
        versions.insert((v.journey_id, v.version), c);
    }
    current.sort_unstable();
    Ok(Live { versions, current, inputs, lookback_days })
}

/// An enrollment in memory while a batch runs.
#[derive(Debug, Clone)]
pub struct Enr {
    pub id: Option<i64>,
    pub journey_id: i64,
    pub version: i32,
    pub profile_id: i64,
    pub state: State,
    pub next_seq: i32,
    pub dirty: bool,
    pub out: Output,
}

fn from_row(g: &Compiled, r: &EnrollmentRow) -> Option<Enr> {
    let node = *g.index.get(&r.node_id)?;
    Some(Enr {
        id: Some(r.id),
        journey_id: r.journey_id,
        version: r.version,
        profile_id: r.profile_id,
        state: State {
            node,
            active: r.status == "active",
            wake_at: r.wake_at,
            waiting_event: r.waiting_event.clone(),
            holdout_arm: r.holdout_arm.as_deref().and_then(Arm::parse),
            entered_at: r.entered_at,
            completed_at: r.completed_at,
            converted_at: r.converted_at,
        },
        next_seq: r.next_seq,
        dirty: false,
        out: Output::default(),
    })
}

fn ledgers(rows: Vec<(i64, DateTime<Utc>, String, i64)>) -> HashMap<i64, Vec<LedgerEntry>> {
    let mut m: HashMap<i64, Vec<LedgerEntry>> = HashMap::new();
    for (pid, at, name, id) in rows {
        m.entry(pid).or_default().push(LedgerEntry { at, template_name: name, outbox_id: Some(id) });
    }
    m
}

/// Write enrollments, steps and outbox rows. `sent_now` stores sends as already sent (seed history).
pub async fn persist(conn: &mut PgConnection, enrs: &[Enr], versions: &HashMap<(i64, i32), Compiled>, sent_now: bool) -> AppResult<()> {
    let write = |e: &Enr, g: &Compiled| EnrollmentWrite {
        journey_id: e.journey_id,
        version: e.version,
        profile_id: e.profile_id,
        status: if e.state.active { "active".into() } else { "completed".into() },
        node_id: g.nodes[e.state.node].id.clone(),
        wake_at: e.state.wake_at,
        waiting_event: e.state.waiting_event.clone(),
        holdout_arm: e.state.holdout_arm.map(|a| a.as_str().to_string()),
        entered_at: e.state.entered_at,
        completed_at: e.state.completed_at,
        converted_at: e.state.converted_at,
    };
    let mut new_rows = Vec::new();
    let mut upd_ids = Vec::new();
    let mut upd_rows = Vec::new();
    for e in enrs.iter().filter(|e| e.dirty) {
        let Some(g) = versions.get(&(e.journey_id, e.version)) else { continue };
        match e.id {
            None => new_rows.push(write(e, g)),
            Some(id) => {
                upd_ids.push(id);
                upd_rows.push(write(e, g));
            }
        }
    }
    let new_ids = live::insert_enrollments(&mut *conn, &new_rows).await?;
    live::update_enrollments(&mut *conn, &upd_ids, &upd_rows).await?;
    let mut steps = Vec::new();
    let mut outbox = Vec::new();
    for e in enrs.iter().filter(|e| e.dirty) {
        let Some(g) = versions.get(&(e.journey_id, e.version)) else { continue };
        let id = match e.id {
            Some(id) => id,
            None => match new_ids.get(&(e.journey_id, e.profile_id, e.state.entered_at)) {
                Some(id) => *id,
                None => continue,
            },
        };
        for (k, s) in e.out.steps.iter().enumerate() {
            steps.push(StepWrite {
                enrollment_id: id,
                seq: e.next_seq + i32::try_from(k).unwrap_or(i32::MAX - e.next_seq),
                at: s.at,
                node_id: g.nodes[s.node].id.clone(),
                outcome: s.outcome.as_str().into(),
                port: s.port.map(|p| p.as_str().to_string()),
                detail: json!({
                    "text": s.text,
                    "predicates": s.predicates,
                    "reason": s.reason.map(|r| r.as_str()),
                    "caused_by_outbox_id": s.caused_by_outbox_id,
                    "deferred_until": s.deferred_until.map(ts_string),
                }),
            });
        }
        for f in &e.out.effects {
            let base = |node: usize, at: DateTime<Utc>| OutboxWrite {
                enrollment_id: id,
                journey_id: e.journey_id,
                node_id: g.nodes[node].id.clone(),
                profile_id: e.profile_id,
                created_at: at,
                ..Default::default()
            };
            outbox.push(match f {
                Effect::Send { node, at, template_id, template_name, channel, subject, body } => OutboxWrite {
                    template_id: Some(*template_id),
                    template_name: template_name.clone(),
                    channel: channel.as_str().into(),
                    status: if sent_now { "sent".into() } else { "queued".into() },
                    subject: subject.clone(),
                    body: body.clone(),
                    sent_at: sent_now.then_some(*at + Duration::seconds(5)),
                    ..base(*node, *at)
                },
                Effect::Suppress { node, at, template_id, template_name, channel, reason, reason_text } => OutboxWrite {
                    template_id: *template_id,
                    template_name: template_name.clone(),
                    channel: channel.as_str().into(),
                    status: "suppressed".into(),
                    reason: Some(reason.as_str().into()),
                    reason_text: Some(reason_text.clone()),
                    ..base(*node, *at)
                },
            });
        }
    }
    live::insert_steps(&mut *conn, &steps).await?;
    live::insert_outbox(&mut *conn, &outbox).await?;
    Ok(())
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TickStats {
    pub events: usize,
    pub woke: usize,
    pub entered: usize,
    pub dispatched: u64,
}

/// One runner tick: events (loop while batches are full), due wake-ups, optional segment-only
/// entries, dispatcher.
pub async fn tick(pool: &PgPool, now: DateTime<Utc>, segment_entries: bool) -> AppResult<TickStats> {
    // Postgres keeps microseconds; keep keys (entered_at) exact across the round trip.
    let now = chrono::SubsecRound::trunc_subsecs(now, 6);
    let mut stats = TickStats::default();
    let live = {
        let mut conn = pool.acquire().await?;
        load_live(&mut conn).await?
    };
    loop {
        let n = process_events(pool, &live).await?;
        stats.events += n;
        if i64::try_from(n).unwrap_or(0) < EVENT_BATCH {
            break;
        }
    }
    loop {
        let n = process_due(pool, &live, now).await?;
        stats.woke += n;
        if i64::try_from(n).unwrap_or(0) < DUE_BATCH {
            break;
        }
    }
    if segment_entries {
        stats.entered = segment_entry_pass(pool, &live, now).await?;
    }
    stats.dispatched = live::dispatch(pool, 1000).await?;
    Ok(stats)
}

async fn process_events(pool: &PgPool, live: &Live) -> AppResult<usize> {
    let mut tx = pool.begin().await?;
    let mut evs = live::claim_events(&mut tx, EVENT_BATCH).await?;
    if evs.is_empty() {
        tx.commit().await?;
        return Ok(0);
    }
    let n = evs.len();
    let ids: Vec<i64> = evs.iter().map(|e| e.id).collect();
    if !live.current.is_empty() {
        evs.sort_by_key(|e| (e.ts, e.id));
        let mut pids: Vec<i64> = evs.iter().map(|e| e.profile_id).collect();
        pids.sort_unstable();
        pids.dedup();
        let min_ts = evs.iter().map(|e| e.ts).min().unwrap_or_else(Utc::now);
        let mut pop = Population::from_profiles(profiles::load_profiles(&mut *tx, Some(&pids)).await?);
        profiles::load_events_for(&mut *tx, &mut pop, &pids, min_ts - Duration::days(live.lookback_days)).await?;
        let mut ledger = ledgers(profiles::ledger_rows(&mut *tx, min_ts - Duration::hours(MAX_CAP_HOURS), None, Some(&pids)).await?);
        let jids: Vec<i64> = live.current.iter().map(|c| c.0).collect();
        let mut enrs: HashMap<i64, Vec<Enr>> = HashMap::new();
        for r in live::lock_enrollments(&mut tx, &pids, &jids).await? {
            if let Some(e) = live.versions.get(&(r.journey_id, r.version)).and_then(|g| from_row(g, &r)) {
                enrs.entry(r.profile_id).or_default().push(e);
            }
        }
        let inp = &live.inputs;
        for ev in &evs {
            let Some(&idx) = pop.index.get(&ev.profile_id) else { continue };
            let profile = &pop.profiles[idx];
            let history = History::new(&pop.events[idx], &pop.names);
            let led = ledger.entry(ev.profile_id).or_default();
            let list = enrs.entry(ev.profile_id).or_default();
            for e in list.iter_mut() {
                let Some(g) = live.versions.get(&(e.journey_id, e.version)) else { continue };
                let before = (e.state.clone(), e.out.steps.len());
                engine::convert(g, &mut e.state, &ev.name, ev.ts, true, &mut e.out);
                let mut ctx = Ctx { journey_id: e.journey_id, profile, history, guardrails: &inp.guardrails, templates: &inp.templates, ledger: &mut *led, full: true };
                engine::step(g, &mut e.state, Input::Event(&ev.name), &mut ctx, ev.ts, &mut e.out);
                if before != (e.state.clone(), e.out.steps.len()) {
                    e.dirty = true;
                }
            }
            for (jid, ver) in &live.current {
                let Some(g) = live.versions.get(&(*jid, *ver)) else { continue };
                if g.entry_config().1 != Some(ev.name.as_str()) || list.iter().any(|e| e.journey_id == *jid && e.state.active) {
                    continue;
                }
                let prev = list.iter().rev().find(|e| e.journey_id == *jid).map(|e| &e.state);
                if !engine::may_reenter(g, prev) {
                    continue;
                }
                let mut preds = Vec::new();
                if !engine::entry_allowed(g, &inp.segments, profile, &history, ev.ts, Some(&mut preds)) {
                    continue;
                }
                let mut out = Output::default();
                let mut ctx = Ctx { journey_id: *jid, profile, history, guardrails: &inp.guardrails, templates: &inp.templates, ledger: &mut *led, full: true };
                let state = engine::enter(g, &mut ctx, ev.ts, preds, &mut out);
                list.push(Enr { id: None, journey_id: *jid, version: *ver, profile_id: ev.profile_id, state, next_seq: 0, dirty: true, out });
            }
        }
        let all: Vec<Enr> = enrs.into_values().flatten().collect();
        persist(&mut tx, &all, &live.versions, false).await?;
    }
    live::mark_processed(&mut tx, &ids).await?;
    tx.commit().await?;
    Ok(n)
}

async fn process_due(pool: &PgPool, live: &Live, now: DateTime<Utc>) -> AppResult<usize> {
    let mut tx = pool.begin().await?;
    let rows = live::claim_due(&mut tx, now, DUE_BATCH).await?;
    if rows.is_empty() {
        tx.commit().await?;
        return Ok(0);
    }
    let n = rows.len();
    let mut pids: Vec<i64> = rows.iter().map(|r| r.profile_id).collect();
    pids.sort_unstable();
    pids.dedup();
    let mut pop = Population::from_profiles(profiles::load_profiles(&mut *tx, Some(&pids)).await?);
    profiles::load_events_for(&mut *tx, &mut pop, &pids, now - Duration::days(live.lookback_days)).await?;
    let mut ledger = ledgers(profiles::ledger_rows(&mut *tx, now - Duration::hours(MAX_CAP_HOURS), None, Some(&pids)).await?);
    let inp = &live.inputs;
    let mut all = Vec::new();
    for r in &rows {
        let Some(g) = live.versions.get(&(r.journey_id, r.version)) else { continue };
        let (Some(mut e), Some(&idx)) = (from_row(g, r), pop.index.get(&r.profile_id)) else { continue };
        let led = ledger.entry(r.profile_id).or_default();
        let history = History::new(&pop.events[idx], &pop.names);
        let mut ctx = Ctx { journey_id: e.journey_id, profile: &pop.profiles[idx], history, guardrails: &inp.guardrails, templates: &inp.templates, ledger: &mut *led, full: true };
        engine::step(g, &mut e.state, Input::Wake, &mut ctx, now, &mut e.out);
        e.dirty = true;
        all.push(e);
    }
    persist(&mut tx, &all, &live.versions, false).await?;
    tx.commit().await?;
    Ok(n)
}

/// Segment-only entries (trigger_event null): enter profiles whose segment matches now.
async fn segment_entry_pass(pool: &PgPool, live: &Live, now: DateTime<Utc>) -> AppResult<usize> {
    let targets: Vec<(i64, i32)> = live
        .current
        .iter()
        .copied()
        .filter(|k| live.versions.get(k).is_some_and(|g| matches!(g.entry_config(), (Some(_), None, _))))
        .collect();
    if targets.is_empty() {
        return Ok(0);
    }
    let mut tx = pool.begin().await?;
    if !live::try_lock(&mut tx, 4243).await? {
        tx.commit().await?;
        return Ok(0);
    }
    let mut pop = Population::from_profiles(profiles::load_profiles(&mut *tx, None).await?);
    profiles::load_events(&mut *tx, &mut pop, now - Duration::days(live.lookback_days), now, None).await?;
    let mut ledger = ledgers(profiles::ledger_rows(&mut *tx, now - Duration::hours(MAX_CAP_HOURS), None, None).await?);
    let inp = &live.inputs;
    let mut all = Vec::new();
    for (jid, ver) in targets {
        let Some(g) = live.versions.get(&(jid, ver)) else { continue };
        let latest = live::latest_status(&mut tx, jid).await?;
        let never = g.entry_config().2 == ReEntry::Never;
        for (idx, p) in pop.profiles.iter().enumerate() {
            match latest.get(&p.id).map(String::as_str) {
                Some("active") => continue,
                Some(_) if never => continue,
                _ => {}
            }
            let history = History::new(&pop.events[idx], &pop.names);
            let mut preds = Vec::new();
            if !engine::entry_allowed(g, &inp.segments, p, &history, now, Some(&mut preds)) {
                continue;
            }
            let led = ledger.entry(p.id).or_default();
            let mut out = Output::default();
            let mut ctx = Ctx { journey_id: jid, profile: p, history, guardrails: &inp.guardrails, templates: &inp.templates, ledger: &mut *led, full: true };
            let state = engine::enter(g, &mut ctx, now, preds, &mut out);
            all.push(Enr { id: None, journey_id: jid, version: ver, profile_id: p.id, state, next_seq: 0, dirty: true, out });
        }
    }
    let n = all.len();
    persist(&mut tx, &all, &live.versions, false).await?;
    tx.commit().await?;
    Ok(n)
}

/// Background loop: tick every 10 s; segment-only entries hourly.
pub async fn run_forever(pool: PgPool) {
    let mut interval = tokio::time::interval(std::time::Duration::from_secs(10));
    let mut last_segment: Option<std::time::Instant> = None;
    loop {
        interval.tick().await;
        let seg = last_segment.is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(3600));
        match tick(&pool, Utc::now(), seg).await {
            Ok(s) => {
                if seg {
                    last_segment = Some(std::time::Instant::now());
                }
                if s != TickStats::default() {
                    tracing::info!(events = s.events, woke = s.woke, entered = s.entered, dispatched = s.dispatched, "runner tick");
                }
            }
            Err(e) => tracing::warn!(error = %e, "runner tick failed"),
        }
    }
}
