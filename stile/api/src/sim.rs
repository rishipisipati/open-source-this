//! Live classroom simulator: one tokio task per running class. Each tick (2 s) draws a seeded
//! ChaCha stream for (seed, class, tick), lets every simulated student decide an action from its
//! hidden state, and executes it through the same service functions as the HTTP handlers.

use chrono::Utc;
use serde_json::{Map, Value};
use sqlx::PgPool;
use std::collections::HashMap;
use std::time::Duration;
use tokio::sync::{watch, Mutex};
use tokio::task::JoinHandle;

use crate::domain::rational::Rational;
use crate::domain::simulator::{apply, decide, tick_rng, Action, OpenProblem, Outcome, Profile, SimState, TICK_MS, WORKSPACES};
use crate::domain::skills::SkillCode;
use crate::error::{AppError, AppResult};
use crate::service;
use crate::store::{catalog, classes};

/// Hidden state as stored in `sim_students.hidden`: {skill_code: p, ..., "learn": f, "target": n}.
pub fn profile_to_json(p: &Profile) -> Value {
    let mut m = Map::new();
    for s in SkillCode::ALL {
        m.insert(s.code().into(), Value::from((p.known[s.index()] * 10_000.0).round() / 10_000.0));
    }
    m.insert("learn".into(), Value::from((p.learn * 10_000.0).round() / 10_000.0));
    m.insert("target".into(), Value::from(p.target));
    Value::Object(m)
}

pub fn profile_from_json(v: &Value, pace: f64) -> Profile {
    let mut known = [0.3; 8];
    for s in SkillCode::ALL {
        if let Some(x) = v.get(s.code()).and_then(Value::as_f64) {
            known[s.index()] = x.clamp(0.0, 1.0);
        }
    }
    Profile {
        known,
        learn: v.get("learn").and_then(Value::as_f64).unwrap_or(0.06),
        target: v.get("target").and_then(Value::as_u64).and_then(|t| u32::try_from(t).ok()).unwrap_or(4),
        pace,
    }
}

struct World {
    class_id: i64,
    seed: i64,
    tick: i64,
    ws_ids: [i64; WORKSPACES],
    students: Vec<SimState>,
}

async fn load(pool: &PgPool, class_id: i64) -> AppResult<World> {
    let sim = classes::simulator(pool, class_id).await?.ok_or_else(|| AppError::internal("simulator row missing"))?;
    let mut ws_ids = [0i64; WORKSPACES];
    for w in catalog::workspaces(pool).await? {
        if let Some(slot) = usize::try_from(w.position - 1).ok().and_then(|i| ws_ids.get_mut(i)) {
            *slot = w.id;
        }
    }
    let counts = classes::sim_solved_counts(pool, class_id).await?;
    let rows = classes::sim_students(pool, class_id).await?;
    let students = rows
        .into_iter()
        .map(|r| {
            let mut solved_in_ws = [0u32; WORKSPACES];
            for (_, pos, n) in counts.iter().filter(|c| c.0 == r.user_id) {
                if let Some(slot) = usize::try_from(*pos - 1).ok().and_then(|i| solved_in_ws.get_mut(i)) {
                    *slot = u32::try_from(*n).unwrap_or(0);
                }
            }
            let ws_pos = r.workspace_position.and_then(|p| usize::try_from(p).ok()).unwrap_or(1);
            let open = match (r.problem_id, r.solved, r.current_line, r.solution_num, r.solution_den, r.next_line_no) {
                (Some(id), Some(false), Some(current), Some(num), Some(den), Some(line_no)) => Some(OpenProblem {
                    problem_id: id,
                    workspace_pos: ws_pos,
                    current,
                    solution: Rational::new(num, den).unwrap_or(Rational::ZERO),
                    line_no,
                    errors_on_line: u32::try_from(r.errors_on_line).unwrap_or(0),
                    hints_on_line: u8::try_from(r.hints_on_line).unwrap_or(0),
                    events_on_line: u32::try_from(r.events_on_line).unwrap_or(0),
                }),
                _ => None,
            };
            SimState {
                user_id: r.user_id,
                profile: profile_from_json(&r.hidden, f64::from(r.pace)),
                ws_pos,
                solved_in_ws,
                open,
                idle_until: 0,
            }
        })
        .collect();
    Ok(World { class_id, seed: sim.seed, tick: sim.ticks, ws_ids, students })
}

async fn execute(pool: &PgPool, ws_ids: &[i64; WORKSPACES], st: &SimState, action: Action) -> AppResult<Outcome> {
    let now = Utc::now();
    let mut tx = pool.begin().await?;
    let outcome = match action {
        Action::Nothing => return Ok(Outcome::Failed),
        Action::Start { workspace_pos, seed } => {
            let ws = ws_ids.get(workspace_pos.clamp(1, WORKSPACES) - 1).copied().unwrap_or(1);
            let (row, _) = service::start_problem(&mut tx, st.user_id, ws, seed, now).await?;
            Outcome::Started(OpenProblem {
                problem_id: row.id,
                workspace_pos,
                current: row.current_line.clone(),
                solution: Rational::new(row.solution_num, row.solution_den).unwrap_or(Rational::ZERO),
                line_no: row.next_line_no,
                errors_on_line: 0,
                hints_on_line: 0,
                events_on_line: 0,
            })
        }
        Action::Step(text) => {
            let Some(o) = &st.open else { return Ok(Outcome::Failed) };
            let res = service::submit_step(&mut tx, st.user_id, o.problem_id, o.line_no.into(), &text, now).await?;
            let skill = res
                .mastery
                .first()
                .map(|m| m.skill.id)
                .or(res.step.skill.as_ref().map(|s| s.id))
                .and_then(SkillCode::from_id);
            if res.step.verdict == "accepted" {
                Outcome::Accepted { text, solved: res.solved, skill }
            } else {
                Outcome::Rejected { error: res.step.reason.as_deref() != Some("no_progress"), skill }
            }
        }
        Action::Hint(level) => {
            let Some(o) = &st.open else { return Ok(Outcome::Failed) };
            let res = service::request_hint(&mut tx, st.user_id, o.problem_id, i32::from(level), now).await?;
            Outcome::Hinted { level, skill: res.mastery.first().and_then(|m| SkillCode::from_id(m.skill.id)) }
        }
    };
    tx.commit().await?;
    Ok(outcome)
}

/// One tick; Ok(false) when the stored desired state says stop.
async fn tick(pool: &PgPool, w: &mut World) -> AppResult<bool> {
    if !classes::is_running(pool, w.class_id).await? {
        return Ok(false);
    }
    w.tick += 1;
    let mut rng = tick_rng(w.seed, w.class_id, w.tick);
    for st in &mut w.students {
        let action = decide(&mut rng, st, w.tick);
        if action == Action::Nothing {
            continue;
        }
        match execute(pool, &w.ws_ids, st, action).await {
            Ok(outcome) => apply(st, outcome),
            Err(e) => tracing::warn!(error = %e, user_id = st.user_id, "simulated action failed"),
        }
    }
    classes::set_ticks(pool, w.class_id, w.tick).await?;
    let ids: Vec<i64> = w.students.iter().map(|s| s.user_id).collect();
    let hidden: Vec<String> = w.students.iter().map(|s| profile_to_json(&s.profile).to_string()).collect();
    classes::save_hidden(pool, &ids, &hidden).await?;
    Ok(true)
}

async fn run(pool: PgPool, class_id: i64, mut stop: watch::Receiver<bool>) {
    let mut world = match load(&pool, class_id).await {
        Ok(w) => w,
        Err(e) => {
            tracing::error!(error = %e, class_id, "simulator failed to load");
            return;
        }
    };
    let mut interval = tokio::time::interval(Duration::from_millis(TICK_MS));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    interval.tick().await;
    loop {
        tokio::select! {
            _ = stop.changed() => break,
            _ = interval.tick() => {}
        }
        if *stop.borrow() {
            break;
        }
        match tick(&pool, &mut world).await {
            Ok(true) => {}
            Ok(false) => break,
            Err(e) => tracing::warn!(error = %e, class_id, "simulator tick failed"),
        }
    }
    tracing::info!(class_id, ticks = world.tick, "simulator stopped");
}

type Task = (JoinHandle<()>, watch::Sender<bool>);

/// Running simulator tasks, keyed by class.
#[derive(Default)]
pub struct SimManager {
    tasks: Mutex<HashMap<i64, Task>>,
}

impl SimManager {
    pub async fn is_running(&self, class_id: i64) -> bool {
        self.tasks.lock().await.get(&class_id).is_some_and(|(h, _)| !h.is_finished())
    }

    /// Spawn the class task unless it is already running.
    pub async fn start(&self, pool: PgPool, class_id: i64) {
        let mut tasks = self.tasks.lock().await;
        if tasks.get(&class_id).is_some_and(|(h, _)| !h.is_finished()) {
            return;
        }
        let (tx, rx) = watch::channel(false);
        let handle = tokio::spawn(run(pool, class_id, rx));
        tasks.insert(class_id, (handle, tx));
    }

    /// Signal the class task and wait until it has stopped.
    pub async fn stop(&self, class_id: i64) {
        let entry = self.tasks.lock().await.remove(&class_id);
        if let Some((handle, tx)) = entry {
            let _ = tx.send(true);
            let _ = handle.await;
        }
    }

    /// Stop every local task (graceful shutdown); returns the classes that were running here.
    pub async fn stop_all(&self) -> Vec<i64> {
        let all: Vec<_> = self.tasks.lock().await.drain().collect();
        let mut out = Vec::new();
        for (class_id, (handle, tx)) in all {
            let _ = tx.send(true);
            let _ = handle.await;
            out.push(class_id);
        }
        out
    }
}
