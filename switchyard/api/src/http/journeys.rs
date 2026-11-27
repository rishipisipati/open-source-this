//! Journeys: list, create, load, save draft, publish, pause/resume, versions, simulate.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::{Duration, Utc};
use serde_json::json;
use sqlx::PgConnection;
use std::collections::{HashMap, HashSet};

use super::auth::CurrentUser;
use super::{path_id, ApiJson, AppState};
use crate::domain::graph::{self, Graph, Known, NodeType, Validation, FATAL};
use crate::domain::replay::{self, Journey as ReplayJourney, Summary};
use crate::domain::{round4, simulator, stats, Ev};
use crate::error::{AppError, AppResult, FieldErrors, PROBLEM_BASE};
use crate::model::{
    HoldoutArmDto, HoldoutDto, Journey, JourneyCreate, JourneyListItem, JourneyUpdate, JourneyVersion, PublishResult, ReasonCount,
    RevisionRequest, SimEdge, SimMeta, SimNode, SimSource, SimTotals, SimulateRequest, SimulationResult, StatusRequest, Trace,
    TraceCandidate, TraceStepDto,
};
use crate::runner;
use crate::store::{catalog, journeys, profiles};

/// Simulation window (days of real events replayed).
pub const SIM_DAYS: i64 = 14;
pub const SIM_MAX_PROFILES: i64 = 5000;

pub async fn known(conn: &mut PgConnection) -> AppResult<Known> {
    Ok(Known {
        segments: catalog::segments(&mut *conn).await?.into_iter().map(|s| s.id).collect(),
        templates: catalog::templates(&mut *conn, None).await?.into_iter().map(|t| t.id).collect(),
        events: catalog::event_names(&mut *conn).await?.into_iter().collect(),
    })
}

fn check_name(fe: &mut FieldErrors, name: &str) {
    let n = name.trim().chars().count();
    if n == 0 || n > 80 {
        fe.add("name", "Name must be 1 to 80 characters.");
    }
}

fn check_graph(fe: &mut FieldErrors, g: &Graph, prefix: &str) {
    for (k, m) in graph::shape_errors(g, prefix) {
        fe.add(k, m);
    }
}

fn parse_graph(v: serde_json::Value) -> Graph {
    serde_json::from_value(v).unwrap_or_default()
}

async fn load(conn: &mut PgConnection, id: i64) -> AppResult<Journey> {
    let row = journeys::get(&mut *conn, id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Journey {id} does not exist.")))?;
    let graph = parse_graph(row.draft_graph);
    let validation = graph::validate(&graph, &known(conn).await?);
    Ok(Journey {
        id: row.id,
        name: row.name,
        status: row.status,
        live_version: row.live_version,
        has_unpublished_changes: row.has_unpublished_changes,
        updated_at: row.updated_at,
        revision: row.draft_revision,
        active_enrollments: journeys::active_enrollments(&mut *conn, id).await?,
        graph,
        validation,
        versions: journeys::versions(&mut *conn, id).await?,
    })
}

pub async fn list(State(st): State<AppState>, _me: CurrentUser) -> AppResult<Json<Vec<JourneyListItem>>> {
    let rows = journeys::list(&st.pool).await?;
    let mut daily: HashMap<i64, ([i64; 7], i64)> = HashMap::new();
    for (jid, days_ago, entered, converted) in journeys::stats_7d(&st.pool).await? {
        if let Ok(d) = usize::try_from(days_ago) {
            if d < 7 {
                let e = daily.entry(jid).or_default();
                e.0[6 - d] += entered;
                e.1 += converted;
            }
        }
    }
    Ok(Json(
        rows.into_iter()
            .map(|r| {
                let (days, conv) = daily.get(&r.id).copied().unwrap_or_default();
                JourneyListItem {
                    id: r.id,
                    name: r.name,
                    status: r.status,
                    live_version: r.live_version,
                    has_unpublished_changes: r.has_unpublished_changes,
                    updated_at: r.updated_at,
                    entered_7d: days.iter().sum(),
                    converted_7d: conv,
                    entered_daily: days.to_vec(),
                }
            })
            .collect(),
    ))
}

pub async fn create(State(st): State<AppState>, me: CurrentUser, ApiJson(body): ApiJson<JourneyCreate>) -> AppResult<Response> {
    let mut fe = FieldErrors::new();
    check_name(&mut fe, &body.name);
    let g = body.graph.unwrap_or_default();
    check_graph(&mut fe, &g, "graph");
    fe.check()?;
    let v = serde_json::to_value(&g).map_err(AppError::internal)?;
    let mut conn = st.pool.acquire().await?;
    let id = journeys::insert(&mut *conn, body.name.trim(), &v, Some(me.user.id)).await?;
    let j = load(&mut conn, id).await?;
    Ok((StatusCode::CREATED, Json(j)).into_response())
}

pub async fn get(State(st): State<AppState>, _me: CurrentUser, Path(raw): Path<String>) -> AppResult<Json<Journey>> {
    let id = path_id(&raw, "Journey")?;
    let mut conn = st.pool.acquire().await?;
    Ok(Json(load(&mut conn, id).await?))
}

pub async fn save(State(st): State<AppState>, me: CurrentUser, Path(raw): Path<String>, ApiJson(body): ApiJson<JourneyUpdate>) -> AppResult<Json<Journey>> {
    let id = path_id(&raw, "Journey")?;
    let mut fe = FieldErrors::new();
    check_name(&mut fe, &body.name);
    check_graph(&mut fe, &body.graph, "graph");
    fe.check()?;
    let v = serde_json::to_value(&body.graph).map_err(AppError::internal)?;
    let mut conn = st.pool.acquire().await?;
    if !journeys::update_draft(&mut *conn, id, body.name.trim(), &v, body.revision, me.user.id).await? {
        if journeys::exists(&mut *conn, id).await? {
            return Err(AppError::conflict("stale-revision", "Draft changed elsewhere", "This draft was saved elsewhere. Reload to get the latest revision."));
        }
        return Err(AppError::NotFound(format!("Journey {id} does not exist.")));
    }
    Ok(Json(load(&mut conn, id).await?))
}

fn graph_invalid(v: &Validation) -> Response {
    let errors = v.issues.iter().filter(|i| i.severity == "error").count();
    let body = json!({
        "type": format!("{PROBLEM_BASE}graph-invalid"),
        "title": "Graph has errors",
        "status": 422,
        "detail": format!("Fix {errors} issue(s) before publishing; nothing was published."),
        "validation": v,
    });
    (StatusCode::UNPROCESSABLE_ENTITY, [(header::CONTENT_TYPE, "application/problem+json")], body.to_string()).into_response()
}

pub async fn publish(State(st): State<AppState>, me: CurrentUser, Path(raw): Path<String>, ApiJson(body): ApiJson<RevisionRequest>) -> AppResult<Response> {
    let id = path_id(&raw, "Journey")?;
    let mut tx = st.pool.begin().await?;
    let (_, revision, live_version, draft) = journeys::lock(&mut tx, id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Journey {id} does not exist.")))?;
    if i64::from(revision) != body.revision {
        return Err(AppError::conflict("stale-revision", "Draft changed elsewhere", "The draft changed since you loaded it. Reload and publish again."));
    }
    let graph = parse_graph(draft.clone());
    let validation = graph::validate(&graph, &known(&mut tx).await?);
    if !validation.valid {
        return Ok(graph_invalid(&validation));
    }
    if let Some(v) = live_version {
        if journeys::live_graph(&mut tx, id, v).await?.as_ref() == Some(&draft) {
            return Err(AppError::conflict("unchanged", "Nothing to publish", format!("The draft is identical to version {v}.")));
        }
    }
    let (version, status) = journeys::publish(&mut tx, id, &draft, Some(me.user.id), None).await?;
    let previous = journeys::active_on_older_versions(&mut tx, id, version).await?;
    let summary = journeys::version(&mut *tx, id, version)
        .await?
        .map(|v| v.0)
        .ok_or_else(|| AppError::internal("published version missing"))?;
    tx.commit().await?;
    tracing::info!(journey_id = id, version, "journey published");
    Ok((StatusCode::CREATED, Json(PublishResult { journey_id: id, status, version: summary, previous_version_active: previous })).into_response())
}

pub async fn set_status(State(st): State<AppState>, me: CurrentUser, Path(raw): Path<String>, ApiJson(body): ApiJson<StatusRequest>) -> AppResult<Json<Journey>> {
    let id = path_id(&raw, "Journey")?;
    if body.status != "live" && body.status != "paused" {
        return Err(AppError::field("status", "Status must be 'live' or 'paused'."));
    }
    let mut tx = st.pool.begin().await?;
    let (current, ..) = journeys::lock(&mut tx, id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Journey {id} does not exist.")))?;
    match (current.as_str(), body.status.as_str()) {
        ("live", "paused") | ("paused", "live") => {}
        ("draft", _) => return Err(AppError::conflict("bad-transition", "Not published", "Publish the journey before pausing or resuming it.")),
        _ => return Err(AppError::conflict("bad-transition", "Already in that state", format!("The journey is already {current}."))),
    }
    journeys::set_status(&mut tx, id, &body.status, me.user.id).await?;
    tx.commit().await?;
    let mut conn = st.pool.acquire().await?;
    Ok(Json(load(&mut conn, id).await?))
}

pub async fn version(State(st): State<AppState>, _me: CurrentUser, Path((raw, ver)): Path<(String, String)>) -> AppResult<Json<JourneyVersion>> {
    let id = path_id(&raw, "Journey")?;
    let v = ver
        .parse::<i32>()
        .ok()
        .filter(|v| *v >= 1)
        .ok_or_else(|| AppError::NotFound(format!("Version {ver} does not exist.")))?;
    let (summary, graph) = journeys::version(&st.pool, id, v)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Journey {id} has no version {v}.")))?;
    Ok(Json(JourneyVersion { summary, graph: parse_graph(graph) }))
}

// ------------------------------------------------------------------ simulate

struct SimOutput {
    summary: Summary,
    candidates: Vec<TraceCandidate>,
    trace: Option<Trace>,
}

pub async fn simulate(State(st): State<AppState>, _me: CurrentUser, Path(raw): Path<String>, ApiJson(req): ApiJson<SimulateRequest>) -> AppResult<Json<SimulationResult>> {
    let id = path_id(&raw, "Journey")?;
    let mut fe = FieldErrors::new();
    check_graph(&mut fe, &req.graph, "graph");
    if let SimSource::Simulator { profiles, seed } = &req.source {
        if !(10..=SIM_MAX_PROFILES).contains(profiles) {
            fe.add("source.profiles", format!("Simulate 10 to {SIM_MAX_PROFILES} profiles."));
        }
        if !(0..=i64::from(i32::MAX)).contains(seed) {
            fe.add("source.seed", "Seed must be 0 to 2147483647.");
        }
    }
    fe.check()?;
    let mut conn = st.pool.acquire().await?;
    if !journeys::exists(&mut *conn, id).await? {
        return Err(AppError::NotFound(format!("Journey {id} does not exist.")));
    }
    // Bounded concurrency: extra requests wait for a permit.
    let _permit = st.sim_permits.acquire().await.map_err(AppError::internal)?;
    let started = std::time::Instant::now();
    let now = Utc::now();
    let from = now - Duration::days(SIM_DAYS);
    let validation = graph::validate(&req.graph, &known(&mut conn).await?);
    let fatal = validation.issues.iter().any(|i| FATAL.contains(&i.code));
    let compiled = if fatal { None } else { graph::compile(&req.graph) };
    let mut meta = SimMeta { window_from: from, window_to: now, events_replayed: 0, profiles_total: 0, profiles_replayed: 0, elapsed_ms: 0 };
    let Some(g) = compiled else {
        meta.elapsed_ms = i64::try_from(started.elapsed().as_millis()).unwrap_or(i64::MAX);
        return Ok(Json(SimulationResult {
            ran: false,
            validation,
            meta,
            totals: SimTotals::default(),
            nodes: Vec::new(),
            edges: Vec::new(),
            suppression_reasons: Vec::new(),
            holdouts: Vec::new(),
            trace_candidates: Vec::new(),
            trace: None,
        }));
    };
    let inputs = runner::engine_inputs(&mut conn).await?;
    let lookback = ReplayJourney::new(&g, id, &inputs.segments, &inputs.guardrails, &inputs.templates).lookback_days();
    let (pop, mut ledgers) = match req.source {
        SimSource::Real => {
            let mut pop = profiles::Population::from_profiles(profiles::load_profiles(&mut *conn, None).await?);
            profiles::load_events(&mut *conn, &mut pop, from - Duration::days(lookback), now, None).await?;
            let cap_from = from - Duration::hours(inputs.guardrails.cap_window_hours);
            let mut led: HashMap<i64, Vec<crate::domain::guardrails::LedgerEntry>> = HashMap::new();
            for (pid, at, name, oid) in profiles::ledger_rows(&mut *conn, cap_from, Some(id), None).await? {
                led.entry(pid).or_default().push(crate::domain::guardrails::LedgerEntry { at, template_name: name, outbox_id: Some(oid) });
            }
            (pop, led)
        }
        SimSource::Simulator { profiles: n, seed } => {
            let syn = simulator::generate(usize::try_from(n).unwrap_or(10), u64::try_from(seed).unwrap_or(0), now, SIM_DAYS);
            let mut pop = profiles::Population::from_profiles(syn.profiles);
            for e in &syn.events {
                let pid = pop.profiles[e.profile].id;
                pop.push_event(pid, e.name, e.ts);
            }
            (pop, HashMap::new())
        }
    };
    drop(conn);
    meta.profiles_total = i64::try_from(pop.profiles.len()).unwrap_or(0);
    meta.profiles_replayed = meta.profiles_total;
    meta.events_replayed = pop.events.iter().map(|evs| evs.iter().filter(|e| e.ts >= from).count()).sum::<usize>().try_into().unwrap_or(0);
    let source = match req.source {
        SimSource::Real => "real",
        SimSource::Simulator { .. } => "simulator",
    };
    let trace_pid = req.trace_profile_id;
    let graph_for_dto = req.graph;
    let work = tokio::task::spawn_blocking(move || {
        let j = ReplayJourney::new(&g, id, &inputs.segments, &inputs.guardrails, &inputs.templates);
        let mut summary = Summary::new(&g);
        let mut candidates = Vec::new();
        let mut trace = None;
        for (idx, p) in pop.profiles.iter().enumerate() {
            let mut ledger = ledgers.remove(&p.id).unwrap_or_default();
            let full = trace_pid == Some(p.id);
            let evs: &[Ev] = &pop.events[idx];
            let runs = replay::replay_profile(&j, p, evs, &pop.names, from, now, &mut ledger, full);
            if runs.is_empty() {
                continue;
            }
            summary.add(&runs);
            if candidates.len() < 25 {
                if let Some(last) = runs.last() {
                    candidates.push(TraceCandidate { profile_id: p.id, name: p.display_name(), end_node_id: g.nodes[last.state.node].id.clone() });
                }
            }
            if full {
                let steps = runs
                    .iter()
                    .flat_map(|r| r.out.steps.iter())
                    .map(|s| {
                        let n = &g.nodes[s.node];
                        TraceStepDto {
                            at: s.at,
                            node_id: n.id.clone(),
                            node_type: n.node_type.as_str().into(),
                            node_title: n.title.clone(),
                            outcome: s.outcome.as_str().into(),
                            port: s.port,
                            text: s.text.clone(),
                            predicates: s.predicates.clone(),
                            reason: s.reason,
                            caused_by_outbox_id: None,
                            deferred_until: s.deferred_until,
                        }
                    })
                    .collect();
                trace = Some(Trace { source: "simulated", profile_id: p.id, profile_name: p.display_name(), journey_id: id, version: None, steps });
            }
        }
        // A traced profile that never entered still gets an (empty) trace.
        if trace.is_none() {
            if let Some(p) = trace_pid.and_then(|pid| pop.index.get(&pid).map(|i| &pop.profiles[*i])) {
                trace = Some(Trace { source: "simulated", profile_id: p.id, profile_name: p.display_name(), journey_id: id, version: None, steps: Vec::new() });
            }
        }
        (SimOutput { summary, candidates, trace }, g)
    });
    let (out, g) = work.await.map_err(AppError::internal)?;
    let s = &out.summary;
    let nodes = g
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| SimNode {
            node_id: n.id.clone(),
            entered: s.node_entered[i],
            sent: s.node_sent[i],
            suppressed: s.node_suppressed[i],
            deferred: s.node_deferred[i],
            in_progress: s.node_in_progress[i],
        })
        .collect();
    let mut used = HashSet::new();
    let edges = graph_for_dto
        .edges
        .iter()
        .map(|e| {
            let count = match (g.index.get(&e.from), g.index.get(&e.to)) {
                (Some(&f), Some(&t)) => {
                    let pi = g.nodes[f].node_type.ports().iter().position(|p| *p == e.port);
                    match pi {
                        Some(pi) if g.nodes[f].next[pi] == Some(t) && used.insert((f, pi)) => s.port_counts[f][pi],
                        _ => 0,
                    }
                }
                _ => 0,
            };
            let base = g.index.get(&e.from).map_or(0, |f| s.node_entered[*f]);
            #[allow(clippy::cast_precision_loss)]
            let share = if base > 0 { round4(count as f64 / base as f64) } else { 0.0 };
            SimEdge { from: e.from.clone(), port: e.port, to: e.to.clone(), count, share }
        })
        .collect();
    let mut reasons: Vec<ReasonCount> = s.reasons.iter().map(|(r, c)| ReasonCount { reason: *r, count: *c }).collect();
    reasons.sort_by_key(|r| std::cmp::Reverse(r.count));
    let holdouts = s
        .holdouts
        .iter()
        .filter(|(i, _)| g.nodes[**i].node_type == NodeType::Holdout)
        .map(|(i, [t, h])| HoldoutDto {
            node_id: g.nodes[*i].id.clone(),
            treat: HoldoutArmDto { profiles: t.profiles, converted: t.converted, rate: stats::rate(t.converted, t.profiles) },
            held: HoldoutArmDto { profiles: h.profiles, converted: h.converted, rate: stats::rate(h.converted, h.profiles) },
            uplift: g.goal.as_ref().and_then(|_| stats::uplift(t.converted, t.profiles, h.converted, h.profiles)),
        })
        .collect();
    meta.elapsed_ms = i64::try_from(started.elapsed().as_millis()).unwrap_or(i64::MAX);
    tracing::info!(journey_id = id, source, elapsed_ms = meta.elapsed_ms, events = meta.events_replayed, profiles = meta.profiles_replayed, "simulate");
    Ok(Json(SimulationResult {
        ran: true,
        validation,
        meta,
        totals: SimTotals { entered: s.entered, converted: s.converted, sent: s.sent, suppressed: s.suppressed, deferred: s.deferred },
        nodes,
        edges,
        suppression_reasons: reasons,
        holdouts,
        trace_candidates: out.candidates,
        trace: out.trace,
    }))
}
