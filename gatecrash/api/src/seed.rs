//! Demo seed (SEED_DEMO=true): the demo admin from env, then `seed_demo` for domain data.
//! Runs in one transaction under an advisory lock, so several API tasks starting together are safe.

use chrono::{DateTime, Duration, Utc};
use sqlx::{PgConnection, PgPool};

use crate::domain::import::{self, Format, ValidRow};
use crate::domain::rasch::{eap, p_correct};
use crate::domain::ride::{self, Commit, Gate, PoolItem, RideState};
use crate::domain::rng::{splitmix64, Rng, STREAM_SIM};

use crate::config::Config;
use crate::error::{AppError, AppResult};
use crate::http::auth::hash_new_password;
use crate::store::users;

pub async fn ensure_seeded(pool: &PgPool, cfg: &Config) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    sqlx::query!("SELECT pg_advisory_xact_lock(4242)").execute(&mut *tx).await?;
    let admin_id = ensure_admin(&mut tx, cfg).await?;
    seed_demo(&mut tx, cfg, admin_id).await?;
    tx.commit().await?;
    Ok(())
}

/// Create the demo admin when DEMO_ADMIN_EMAIL + DEMO_ADMIN_PASSWORD are set and the user is
/// missing. The password policy (>= 12 chars) is enforced by `hash_new_password`.
async fn ensure_admin(conn: &mut PgConnection, cfg: &Config) -> AppResult<Option<i64>> {
    let (Some(email), Some(password)) = (&cfg.demo_admin_email, &cfg.demo_admin_password) else {
        return Ok(None);
    };
    if let Some(id) = users::id_by_email(&mut *conn, email).await? {
        return Ok(Some(id));
    }
    let pw = password.clone();
    let hash = tokio::task::spawn_blocking(move || hash_new_password(&pw))
        .await
        .map_err(AppError::internal)??;
    let id = users::insert(&mut *conn, email, &cfg.demo_admin_name, &hash).await?;
    tracing::info!(email = %email, "created demo admin");
    Ok(Some(id))
}

/// Demo banks (original items) as JSON: {"banks":[{"name", "items":[ImportRow-like]}]}.
pub const BANKS_JSON: &str = include_str!("../seed/banks.json");

/// Parse and validate the demo banks with the same rules as an import.
pub fn demo_banks() -> AppResult<Vec<(String, Vec<ValidRow>)>> {
    let v: serde_json::Value = serde_json::from_str(BANKS_JSON).map_err(AppError::internal)?;
    let banks = v.get("banks").and_then(|b| b.as_array()).ok_or_else(|| AppError::internal("banks.json: no banks"))?;
    let mut out = Vec::new();
    for b in banks {
        let name = b.get("name").and_then(|n| n.as_str()).unwrap_or("Demo").to_string();
        let file = serde_json::json!({ "items": b.get("items") }).to_string();
        let val = import::validate(Format::Json, file.as_bytes()).map_err(|e| AppError::internal(e.0))?;
        if !val.ok() {
            return Err(AppError::internal(format!("banks.json {name}: {:?}", val.errors)));
        }
        out.push((name, val.valid));
    }
    Ok(out)
}


use crate::domain::fluency::{self, Fluency};
use crate::domain::speedrun;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Demo Classic rides: (bank index, simulated true θ, pips, days ago, max gates before quitting).
const DEMO_RIDES: [(usize, f64, i32, i64, i32); 6] =
    [(0, 0.4, 5, 9, 18), (0, 0.9, 5, 3, 26), (1, -0.3, 3, 8, 14), (1, 0.5, 5, 2, 22), (2, 0.2, 5, 6, 20), (2, 0.8, 4, 1, 24)];

/// Demo Speedrun runs on the default course: (bank index, days ago, P(wrong), pace = gate time / item par).
/// Paces improve per attempt so PBs, medals, a comeback and the ghost all show up; the 4-day gap before the
/// last Web run locks in items that became Fluent on run 3.
const DEMO_RUNS: [(usize, i64, f64, f64); 7] = [
    (0, 12, 0.12, 1.85),
    (0, 9, 0.05, 1.45),
    (0, 5, 0.03, 1.22),
    (0, 1, 0.0, 1.08),
    (1, 10, 0.10, 1.80),
    (1, 6, 0.04, 1.40),
    (1, 2, 0.0, 1.15),
];

/// Bank item for the simulator: (id, b, correct index, stem, options), in seq order.
pub type SimItem = (i64, f64, i16, String, [String; 4]);

/// How a simulated ride plays.
#[derive(Debug, Clone, Copy)]
pub enum SimMode {
    /// Rasch-simulated answers at `true_theta`; quits after `max_gates`.
    Classic { true_theta: f64, pips: i32, max_gates: i32 },
    /// Default-course run until cleared: wrong with `wrong_p` (rematches are answered correctly),
    /// gate time ≈ pace × item par.
    Speedrun { course_seed: i32, wrong_p: f64, pace: f64 },
}

/// One simulated gate of a demo ride.
#[derive(Debug, Clone)]
pub struct SimGate {
    pub item_id: i64,
    pub seq: i32,
    pub order: [i16; 4],
    pub correct_lane: i16,
    pub b: f64,
    pub speed: i32,
    pub distance: i32,
    pub timeout_ms: i32,
    pub curve: f64,
    pub rematch: bool,
    pub lane: i16,
    pub commit: Commit,
    pub correct: bool,
    pub response_ms: i32,
    pub gate_ms: i32,
    pub penalty_ms: i32,
    pub rematch_at: Option<i32>,
    pub points: i32,
    pub early_bonus: i32,
    pub theta: f64,
    pub se: f64,
    pub words: usize,
}

#[derive(Debug, Clone)]
pub struct SimRide {
    pub state: RideState,
    pub gates: Vec<SimGate>,
    pub died: bool,
    pub target_count: i32,
    pub cleared_count: i32,
    pub par_ms: Option<i32>,
    pub official_ms: i32,
    pub penalty_ms: i32,
    pub split_ms: Vec<i32>,
}

/// Simulate a ride with the real rules (selection, rematches, shuffle, scoring, pip regen, EAP without
/// rematch gates, server timing, splits). Deterministic per seed.
pub fn simulate_ride(items: &[SimItem], mode: SimMode, seed: i64) -> SimRide {
    let ids: Vec<i64> = items.iter().map(|i| i.0).collect();
    let (course, mut state, max_gates) = match mode {
        SimMode::Classic { pips, max_gates, .. } => (ids.clone(), RideState::new(pips), max_gates),
        SimMode::Speedrun { course_seed, .. } => (speedrun::course(&ids, course_seed), RideState::speedrun(), 1_000),
    };
    let speedrun_mode = matches!(mode, SimMode::Speedrun { .. });
    let words_of = |i: &SimItem| speedrun::words(&i.3, &i.4);
    let par_ms = speedrun_mode.then(|| {
        speedrun::par_ms(course.iter().filter_map(|id| items.iter().find(|i| i.0 == *id)).map(words_of))
    });
    let mut pool: Vec<PoolItem> = items
        .iter()
        .filter(|i| course.contains(&i.0))
        .map(|i| PoolItem { id: i.0, b: i.1, last_seen: None, rematch_at: None })
        .collect();
    let target = course.len() as i32;
    let bounds = speedrun::split_boundaries(target);
    let mut cleared: BTreeSet<i64> = BTreeSet::new();
    let mut out = SimRide {
        state,
        gates: Vec::new(),
        died: false,
        target_count: target,
        cleared_count: 0,
        par_ms,
        official_ms: 0,
        penalty_ms: 0,
        split_ms: Vec::new(),
    };
    let mut hist: Vec<(f64, bool)> = Vec::new();
    let (mut theta, mut se) = (0.0, 1.0);
    let mut rng = Rng::for_gate(seed, 0, STREAM_SIM);
    for seq in 1..=max_gates {
        let pick = match mode {
            SimMode::Classic { .. } => ride::select(&pool, theta, seed, seq),
            SimMode::Speedrun { .. } => ride::select_course(&course, &pool, seq),
        };
        let Some(pick) = pick else { break };
        let Some(item) = items.iter().find(|i| i.0 == pick.id) else { break };
        let order = ride::shuffle(seed, seq);
        let lane_opts: Vec<String> = order.iter().map(|&o| item.4[o as usize].clone()).collect();
        let speed = ride::speed_limit_kmh(item.1);
        let distance = ride::gate_distance_m(&item.3, &lane_opts);
        let timeout_ms = speedrun::timeout_ms(speed, distance);
        let correct_lane = ride::correct_lane(&order, item.2);
        let words = words_of(item);
        let full_ms = distance as f64 / (speed as f64 / 3.6) * 1000.0;
        let (correct, commit, response_ms) = match mode {
            SimMode::Classic { true_theta, .. } => {
                let correct = rng.unit() < p_correct(true_theta, item.1);
                if rng.unit() < 0.8 {
                    (correct, Commit::Boost, (full_ms * (0.35 + 0.6 * rng.unit())) as i32)
                } else {
                    (correct, Commit::Timeout, full_ms as i32)
                }
            }
            SimMode::Speedrun { wrong_p, pace, .. } => {
                let correct = pick.rematch || rng.unit() >= wrong_p;
                let ms = f64::from(speedrun::item_par_ms(words)) * pace * (0.75 + 0.5 * rng.unit());
                (correct, Commit::Boost, ms as i32)
            }
        };
        let lane = if correct { correct_lane } else { ((correct_lane as usize + 1 + rng.below(3)) % 4) as i16 };
        let gate_ms = speedrun::gate_ms(i64::from(response_ms), 0, timeout_ms);
        let g = ride::apply(
            &mut state,
            &Gate { b_served: item.1, correct, commit, response_ms, speed_limit_kmh: speed, gate_distance_m: distance },
        );
        if !pick.rematch {
            hist.push((item.1, correct));
            (theta, se) = eap(&hist);
        }
        let rematch_at = (!correct).then(|| seq + ride::rematch_in(seed, seq));
        if let Some(p) = pool.iter_mut().find(|p| p.id == pick.id) {
            p.last_seen = Some(seq);
            p.rematch_at = rematch_at;
        }
        out.official_ms += gate_ms + g.penalty_ms;
        out.penalty_ms += g.penalty_ms;
        if correct && cleared.insert(pick.id) && speedrun_mode && bounds.get(out.split_ms.len()) == Some(&(cleared.len() as i32)) {
            out.split_ms.push(out.official_ms);
        }
        let curve_seed = match mode {
            SimMode::Speedrun { course_seed, .. } => i64::from(course_seed),
            SimMode::Classic { .. } => seed,
        };
        out.gates.push(SimGate {
            item_id: pick.id,
            seq,
            order,
            correct_lane,
            b: item.1,
            speed,
            distance,
            timeout_ms,
            curve: ride::curve(item.1, curve_seed, seq),
            rematch: pick.rematch,
            lane,
            commit,
            correct,
            response_ms,
            gate_ms,
            penalty_ms: g.penalty_ms,
            rematch_at,
            points: g.points,
            early_bonus: g.early_bonus,
            theta,
            se,
            words,
        });
        if g.ended {
            out.died = true;
            break;
        }
        if speedrun_mode && cleared.len() as i32 == target {
            break;
        }
    }
    out.state = state;
    out.cleared_count = cleared.len() as i32;
    out
}

/// One demo ride ready to insert.
struct DemoRide {
    bank_id: i64,
    seed: i64,
    sim: SimRide,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    reason: &'static str,
    titles: Vec<String>,
    freeze_earned: bool,
    /// (served, opened, answered) per gate.
    times: Vec<(DateTime<Utc>, DateTime<Utc>, DateTime<Utc>)>,
}

/// Gate timestamps under the server model: served = previous answered (prefetch), opened = served + 1 s,
/// answered = opened + gate_ms (no pauses).
fn gate_times(start: DateTime<Utc>, gates: &[SimGate]) -> Vec<(DateTime<Utc>, DateTime<Utc>, DateTime<Utc>)> {
    let mut t = start;
    gates
        .iter()
        .map(|g| {
            let opened = t + Duration::milliseconds(speedrun::LEAD_MS);
            let answered = opened + Duration::milliseconds(i64::from(g.gate_ms));
            let out = (t, opened, answered);
            t = answered;
            out
        })
        .collect()
}

/// `{1,2,3}` array literal (UNNEST can't carry ragged arrays; the SQL casts it back).
fn int_array(v: &[i32]) -> String {
    format!("{{{}}}", v.iter().map(i32::to_string).collect::<Vec<_>>().join(","))
}

fn text_array(v: &[String]) -> String {
    format!("{{{}}}", v.join(","))
}

/// Domain demo data: three original banks, six Classic rides and seven finished Speedrun runs on the
/// default course of two banks (improving times, penalties, medals, titles), fluency rows replayed from
/// those gates, and a few-day streak. All UNNEST bulk inserts; deterministic apart from `now`.
/// Idempotent: skipped when the admin already has banks.
async fn seed_demo(conn: &mut PgConnection, _cfg: &Config, admin_id: Option<i64>) -> AppResult<()> {
    let Some(uid) = admin_id else { return Ok(()) };
    let existing = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM banks WHERE user_id = $1"#, uid)
        .fetch_one(&mut *conn)
        .await?;
    if existing > 0 {
        return Ok(());
    }
    let banks = demo_banks()?;
    let now = Utc::now();
    let names: Vec<String> = banks.iter().map(|b| b.0.clone()).collect();
    let created: Vec<DateTime<Utc>> = (0..banks.len()).map(|i| now - Duration::days(14) + Duration::minutes(i as i64)).collect();
    let bank_rows = sqlx::query!(
        "INSERT INTO banks (user_id, name, created_at)
         SELECT $1, u.name, u.created FROM UNNEST($2::text[], $3::timestamptz[]) AS u(name, created)
         RETURNING id, name",
        uid,
        &names,
        &created
    )
    .fetch_all(&mut *conn)
    .await?;
    let bank_id = |name: &str| bank_rows.iter().find(|r| r.name == name).map(|r| r.id).unwrap_or(0);

    let mut col_bank = Vec::new();
    let mut col_seq = Vec::new();
    let mut col_stem = Vec::new();
    let mut col_opt: [Vec<String>; 4] = Default::default();
    let mut col_correct = Vec::new();
    let mut col_topic: Vec<Option<String>> = Vec::new();
    let mut col_expl: Vec<Option<String>> = Vec::new();
    let mut col_b = Vec::new();
    for (name, rows) in &banks {
        for r in rows {
            col_bank.push(bank_id(name));
            col_seq.push(r.row as i32);
            col_stem.push(r.stem.clone());
            for (k, col) in col_opt.iter_mut().enumerate() {
                col.push(r.options[k].clone());
            }
            col_correct.push(r.correct);
            col_topic.push(r.topic.clone());
            col_expl.push(r.explanation.clone());
            col_b.push(r.difficulty);
        }
    }
    let item_rows = sqlx::query!(
        r#"INSERT INTO items (bank_id, seq, stem, options, correct, topic, explanation, prior_b, b)
           SELECT u.bank_id, u.seq, u.stem, ARRAY[u.a, u.b, u.c, u.d], u.correct, u.topic, u.explanation, u.prior, u.prior
           FROM UNNEST($1::int8[], $2::int4[], $3::text[], $4::text[], $5::text[], $6::text[], $7::text[],
                       $8::int2[], $9::text[], $10::text[], $11::float8[])
                AS u(bank_id, seq, stem, a, b, c, d, correct, topic, explanation, prior)
           RETURNING id, bank_id, seq, b, correct, stem, options"#,
        &col_bank,
        &col_seq,
        &col_stem,
        &col_opt[0],
        &col_opt[1],
        &col_opt[2],
        &col_opt[3],
        &col_correct,
        &col_topic as &[Option<String>],
        &col_expl as &[Option<String>],
        &col_b
    )
    .fetch_all(&mut *conn)
    .await?;
    let bank_items = |bid: i64| -> Vec<SimItem> {
        let mut v: Vec<(i32, SimItem)> = item_rows
            .iter()
            .filter(|r| r.bank_id == bid && r.options.len() == 4)
            .map(|r| {
                let o = &r.options;
                (r.seq, (r.id, r.b, r.correct, r.stem.clone(), [o[0].clone(), o[1].clone(), o[2].clone(), o[3].clone()]))
            })
            .collect();
        v.sort_by_key(|(seq, i)| (*seq, i.0));
        v.into_iter().map(|(_, i)| i).collect()
    };

    let mut rides: Vec<DemoRide> = Vec::new();
    for (k, &(bi, true_theta, pips, days_ago, max_gates)) in DEMO_RIDES.iter().enumerate() {
        let bid = bank_id(&banks[bi].0);
        let seed = splitmix64(9000 + k as u64) as i64;
        let sim = simulate_ride(&bank_items(bid), SimMode::Classic { true_theta, pips, max_gates }, seed);
        let start = now - Duration::days(days_ago) - Duration::hours(2) + Duration::minutes(7 * k as i64);
        let times = gate_times(start, &sim.gates);
        let end = times.last().map_or(start, |t| t.2);
        let reason = if sim.died { "health" } else { "quit" };
        rides.push(DemoRide { bank_id: bid, seed, sim, start, end, reason, titles: Vec::new(), freeze_earned: false, times });
    }
    // Speedrun runs, in attempt order per bank.
    let mut pb: HashMap<usize, i32> = HashMap::new();
    let mut attempts: HashMap<usize, i64> = HashMap::new();
    for (k, &(bi, days_ago, wrong_p, pace)) in DEMO_RUNS.iter().enumerate() {
        let bid = bank_id(&banks[bi].0);
        let seed = splitmix64(9100 + k as u64) as i64;
        let mode = SimMode::Speedrun { course_seed: speedrun::DEFAULT_SEED, wrong_p, pace };
        let sim = simulate_ride(&bank_items(bid), mode, seed);
        let start = now - Duration::days(days_ago) - Duration::hours(5) + Duration::minutes(11 * k as i64);
        let times = gate_times(start, &sim.gates);
        let end = times.last().map_or(start, |t| t.2);
        let attempt = attempts.entry(bi).or_insert(0);
        *attempt += 1;
        let before = pb.get(&bi).copied();
        let is_pb = before.is_none_or(|b| sim.official_ms < b);
        let par = sim.par_ms.unwrap_or(1);
        let step_up = speedrun::medal(sim.official_ms, par) > before.and_then(|b| speedrun::medal(b, par));
        let commits: Vec<(bool, i32)> = sim.gates.iter().map(|g| (g.commit == Commit::Boost, g.gate_ms)).collect();
        let titles = speedrun::titles(sim.penalty_ms, &commits, is_pb, *attempt).into_iter().map(String::from).collect();
        if is_pb {
            pb.insert(bi, sim.official_ms);
        }
        rides.push(DemoRide { bank_id: bid, seed, sim, start, end, reason: "finished", titles, freeze_earned: step_up, times });
    }

    let speedrun_of = |r: &DemoRide| r.sim.par_ms.is_some();
    let col = |f: &dyn Fn(&DemoRide) -> i32| rides.iter().map(f).collect::<Vec<i32>>();
    let ride_rows = sqlx::query!(
        "INSERT INTO rides (user_id, bank_id, status, end_reason, seed, pips, health, score, streak, best_streak,
                            gates, correct_count, theta, se, started_at, ended_at, mode, course_seed, par_ms,
                            target_count, cleared_count, cleared_at, official_ms, penalty_ms, split_ms, titles,
                            freeze_earned)
         SELECT $1, u.bank_id, 'ended', u.reason, u.seed, u.pips, u.health, u.score, u.streak, u.best_streak,
                u.gates, u.correct_count, u.theta, u.se, u.started_at, u.ended_at, u.mode, u.course_seed, u.par_ms,
                u.target_count, u.cleared_count, CASE WHEN u.cleared_count = u.target_count THEN u.ended_at END,
                u.official_ms, u.penalty_ms, u.split_ms::int4[], u.titles::text[], u.freeze_earned
         FROM UNNEST($2::int8[], $3::text[], $4::int8[], $5::int2[], $6::int2[], $7::int4[], $8::int4[], $9::int4[],
                     $10::int4[], $11::int4[], $12::float8[], $13::float8[], $14::timestamptz[], $15::timestamptz[],
                     $16::text[], $17::int4[], $18::int4[], $19::int4[], $20::int4[], $21::int4[], $22::int4[],
                     $23::text[], $24::text[], $25::bool[])
              AS u(bank_id, reason, seed, pips, health, score, streak, best_streak, gates, correct_count, theta, se,
                   started_at, ended_at, mode, course_seed, par_ms, target_count, cleared_count, official_ms,
                   penalty_ms, split_ms, titles, freeze_earned)
         RETURNING id, seed",
        uid,
        &rides.iter().map(|r| r.bank_id).collect::<Vec<_>>(),
        &rides.iter().map(|r| r.reason.to_string()).collect::<Vec<_>>(),
        &rides.iter().map(|r| r.seed).collect::<Vec<_>>(),
        &rides.iter().map(|r| r.sim.state.pips.map(|p| p as i16)).collect::<Vec<_>>() as &[Option<i16>],
        &rides.iter().map(|r| r.sim.state.health.map(|h| h as i16)).collect::<Vec<_>>() as &[Option<i16>],
        &col(&|r| r.sim.state.score),
        &col(&|r| r.sim.state.streak),
        &col(&|r| r.sim.state.best_streak),
        &col(&|r| r.sim.state.gates),
        &col(&|r| r.sim.state.correct_count),
        &rides.iter().map(|r| r.sim.gates.last().map_or(0.0, |g| g.theta)).collect::<Vec<_>>(),
        &rides.iter().map(|r| r.sim.gates.last().map_or(1.0, |g| g.se)).collect::<Vec<_>>(),
        &rides.iter().map(|r| r.start).collect::<Vec<_>>(),
        &rides.iter().map(|r| r.end).collect::<Vec<_>>(),
        &rides.iter().map(|r| if speedrun_of(r) { "speedrun" } else { "classic" }.to_string()).collect::<Vec<_>>(),
        &rides.iter().map(|r| speedrun_of(r).then_some(speedrun::DEFAULT_SEED)).collect::<Vec<_>>() as &[Option<i32>],
        &rides.iter().map(|r| r.sim.par_ms).collect::<Vec<_>>() as &[Option<i32>],
        &col(&|r| r.sim.target_count),
        &col(&|r| r.sim.cleared_count),
        &col(&|r| r.sim.official_ms),
        &col(&|r| r.sim.penalty_ms),
        &rides.iter().map(|r| int_array(&r.sim.split_ms)).collect::<Vec<_>>(),
        &rides.iter().map(|r| text_array(&r.titles)).collect::<Vec<_>>(),
        &rides.iter().map(|r| r.freeze_earned).collect::<Vec<_>>()
    )
    .fetch_all(&mut *conn)
    .await?;
    let ride_id: HashMap<i64, i64> = ride_rows.iter().map(|r| (r.seed, r.id)).collect();

    let mut p_ride = Vec::new();
    let mut p_item = Vec::new();
    let mut p_seq = Vec::new();
    let mut p_ord: [Vec<i16>; 4] = Default::default();
    let mut p_cl = Vec::new();
    let mut p_b = Vec::new();
    let mut p_speed = Vec::new();
    let mut p_dist = Vec::new();
    let mut p_served = Vec::new();
    let mut p_opened = Vec::new();
    let mut p_lane = Vec::new();
    let mut p_commit = Vec::new();
    let mut p_correct = Vec::new();
    let mut p_ms = Vec::new();
    let mut p_points = Vec::new();
    let mut p_bonus = Vec::new();
    let mut p_theta = Vec::new();
    let mut p_se = Vec::new();
    let mut p_answered = Vec::new();
    let mut p_timeout = Vec::new();
    let mut p_curve = Vec::new();
    let mut p_rematch = Vec::new();
    let mut p_gate = Vec::new();
    let mut p_penalty = Vec::new();
    let mut p_rematch_at: Vec<Option<i32>> = Vec::new();
    let mut counts: BTreeMap<i64, (i32, i32)> = BTreeMap::new();
    // Fluency replayed in time order with the real rule.
    let mut order: Vec<usize> = (0..rides.len()).collect();
    order.sort_by_key(|&i| rides[i].start);
    let mut flu: BTreeMap<i64, Fluency> = BTreeMap::new();
    for &k in &order {
        let r = &rides[k];
        let rid = ride_id.get(&r.seed).copied().unwrap_or(0);
        for (g, &(served, opened, answered)) in r.sim.gates.iter().zip(&r.times) {
            p_ride.push(rid);
            p_item.push(g.item_id);
            p_seq.push(g.seq);
            for (j, col) in p_ord.iter_mut().enumerate() {
                col.push(g.order[j]);
            }
            p_cl.push(g.correct_lane);
            p_b.push(g.b);
            p_speed.push(g.speed as i16);
            p_dist.push(g.distance as i16);
            p_served.push(served);
            p_opened.push(opened);
            p_lane.push(g.lane);
            p_commit.push(g.commit.as_str().to_string());
            p_correct.push(g.correct);
            p_ms.push(g.response_ms);
            p_points.push(g.points);
            p_bonus.push(g.early_bonus);
            p_theta.push(g.theta);
            p_se.push(g.se);
            p_answered.push(answered);
            p_timeout.push(g.timeout_ms);
            p_curve.push(g.curve as f32);
            p_rematch.push(g.rematch);
            p_gate.push(g.gate_ms);
            p_penalty.push(g.penalty_ms);
            p_rematch_at.push(g.rematch_at);
            let c = counts.entry(g.item_id).or_default();
            c.0 += 1;
            c.1 += i32::from(g.correct);
            let (row, _) = fluency::update(flu.get(&g.item_id), g.correct, g.gate_ms, g.words, rid, answered);
            if let Some(f) = row {
                flu.insert(g.item_id, f);
            }
        }
    }
    sqlx::query!(
        "INSERT INTO presentations (ride_id, item_id, seq, option_order, correct_lane, b_served, speed_limit_kmh,
                                    gate_distance_m, served_at, lane, commit_kind, correct, response_ms, points,
                                    early_bonus, theta_after, se_after, answered_at, opened_at, timeout_ms, curve,
                                    is_rematch, paused_ms, gate_ms, penalty_ms, rematch_at_seq)
         SELECT u.ride_id, u.item_id, u.seq, ARRAY[u.o0, u.o1, u.o2, u.o3], u.cl, u.b, u.speed, u.dist, u.served,
                u.lane, u.commit_kind, u.correct, u.ms, u.points, u.bonus, u.theta, u.se, u.answered, u.opened,
                u.timeout, u.curve, u.rematch, 0, u.gate, u.penalty, u.rematch_at
         FROM UNNEST($1::int8[], $2::int8[], $3::int4[], $4::int2[], $5::int2[], $6::int2[], $7::int2[], $8::int2[],
                     $9::float8[], $10::int2[], $11::int2[], $12::timestamptz[], $13::int2[], $14::text[], $15::bool[],
                     $16::int4[], $17::int4[], $18::int4[], $19::float8[], $20::float8[], $21::timestamptz[],
                     $22::timestamptz[], $23::int4[], $24::float4[], $25::bool[], $26::int4[], $27::int4[], $28::int4[])
              AS u(ride_id, item_id, seq, o0, o1, o2, o3, cl, b, speed, dist, served, lane, commit_kind, correct, ms,
                   points, bonus, theta, se, answered, opened, timeout, curve, rematch, gate, penalty, rematch_at)",
        &p_ride,
        &p_item,
        &p_seq,
        &p_ord[0],
        &p_ord[1],
        &p_ord[2],
        &p_ord[3],
        &p_cl,
        &p_b,
        &p_speed,
        &p_dist,
        &p_served,
        &p_lane,
        &p_commit,
        &p_correct,
        &p_ms,
        &p_points,
        &p_bonus,
        &p_theta,
        &p_se,
        &p_answered,
        &p_opened,
        &p_timeout,
        &p_curve,
        &p_rematch,
        &p_gate,
        &p_penalty,
        &p_rematch_at as &[Option<i32>]
    )
    .execute(&mut *conn)
    .await?;
    let ids: Vec<i64> = counts.keys().copied().collect();
    let ns: Vec<i32> = counts.values().map(|c| c.0).collect();
    let cs: Vec<i32> = counts.values().map(|c| c.1).collect();
    sqlx::query!(
        "UPDATE items i SET n_responses = u.n, n_correct = u.c
         FROM UNNEST($1::int8[], $2::int4[], $3::int4[]) AS u(id, n, c) WHERE i.id = u.id",
        &ids,
        &ns,
        &cs
    )
    .execute(&mut *conn)
    .await?;

    let f_item: Vec<i64> = flu.keys().copied().collect();
    let fv: Vec<&Fluency> = flu.values().collect();
    sqlx::query!(
        "INSERT INTO item_fluency (item_id, user_id, bank_id, learned_at, fast_rides, last_fast_ride_id, fluent_at,
                                   locked_at)
         SELECT u.item_id, $1, i.bank_id, u.learned, u.fast, u.last_ride, u.fluent, u.locked
         FROM UNNEST($2::int8[], $3::timestamptz[], $4::int2[], $5::int8[], $6::timestamptz[], $7::timestamptz[])
              AS u(item_id, learned, fast, last_ride, fluent, locked)
         JOIN items i ON i.id = u.item_id",
        uid,
        &f_item,
        &fv.iter().map(|f| f.learned_at).collect::<Vec<_>>(),
        &fv.iter().map(|f| f.fast_rides).collect::<Vec<_>>(),
        &fv.iter().map(|f| f.last_fast_ride_id).collect::<Vec<_>>() as &[Option<i64>],
        &fv.iter().map(|f| f.fluent_at).collect::<Vec<_>>() as &[Option<DateTime<Utc>>],
        &fv.iter().map(|f| f.locked_at).collect::<Vec<_>>() as &[Option<DateTime<Utc>>]
    )
    .execute(&mut *conn)
    .await?;
    // A 4-day streak through yesterday (UTC) with one freeze: the garage shows it "at risk" today.
    sqlx::query!(
        "INSERT INTO player_streaks (user_id, tz, current_days, best_days, freezes, last_day)
         VALUES ($1, 'UTC', 4, 6, 1, (now() AT TIME ZONE 'UTC')::date - 1)
         ON CONFLICT (user_id) DO NOTHING",
        uid
    )
    .execute(&mut *conn)
    .await?;
    tracing::info!(
        banks = banks.len(),
        items = item_rows.len(),
        rides = ride_rows.len(),
        gates = p_ride.len(),
        fluency = f_item.len(),
        "seeded demo data"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_banks_are_valid_and_spread() {
        let banks = demo_banks().expect("valid banks.json");
        assert_eq!(banks.len(), 3);
        for (name, rows) in &banks {
            assert_eq!(rows.len(), 40, "{name}");
            let topics: std::collections::BTreeSet<_> = rows.iter().filter_map(|r| r.topic.clone()).collect();
            assert!((3..=5).contains(&topics.len()), "{name}: {topics:?}");
            let (lo, hi) = rows.iter().fold((9.0f64, -9.0f64), |(l, h), r| (l.min(r.difficulty), h.max(r.difficulty)));
            assert!((-2.5..-2.0).contains(&lo) && hi <= 2.5 && hi > 2.0, "{name}: {lo}..{hi}");
            assert!(rows.iter().all(|r| r.explanation.is_some()));
        }
        let sample = import::validate(Format::Csv, crate::http::banks::SAMPLE_CSV.as_bytes()).expect("sample");
        assert!(sample.ok(), "{:?}", sample.errors);
    }

    fn items(bank: usize) -> Vec<SimItem> {
        let banks = demo_banks().expect("banks");
        banks[bank].1.iter().map(|r| (r.row as i64, r.difficulty, r.correct, r.stem.clone(), r.options.clone())).collect()
    }

    #[test]
    fn simulated_ride_is_deterministic_and_consistent() {
        let items = items(0);
        let mode = SimMode::Classic { true_theta: 0.5, pips: 3, max_gates: 60 };
        let a = simulate_ride(&items, mode, 77);
        let b = simulate_ride(&items, mode, 77);
        assert_eq!(a.state, b.state);
        let s = a.state;
        assert_eq!(s.gates as usize, a.gates.len());
        assert_eq!(s.score, a.gates.iter().map(|g| g.points).sum::<i32>());
        assert_eq!(a.died, s.health == Some(0));
        assert_eq!(a.official_ms, a.gates.iter().map(|g| g.gate_ms).sum::<i32>());
        // non-rematch gates never repeat an item before the bank is exhausted
        let first: Vec<i64> = a.gates.iter().filter(|g| !g.rematch).take(40).map(|g| g.item_id).collect();
        let uniq: std::collections::BTreeSet<_> = first.iter().collect();
        assert_eq!(uniq.len(), first.len());
        for g in a.gates.iter().filter(|g| !g.correct) {
            assert!(g.rematch_at.is_some_and(|d| (g.seq + 3..=g.seq + 5).contains(&d)));
        }
    }

    #[test]
    fn demo_speedrun_runs_finish_and_improve() {
        for bank in [0usize, 1] {
            let its = items(bank);
            let mut last = i32::MAX;
            let mut penalties = 0;
            for (k, &(bi, _, wrong_p, pace)) in DEMO_RUNS.iter().enumerate().filter(|(_, r)| r.0 == bank) {
                let sim = simulate_ride(&its, SimMode::Speedrun { course_seed: 1, wrong_p, pace }, splitmix64(9100 + k as u64) as i64);
                assert_eq!((sim.cleared_count, sim.target_count), (40, 40), "bank {bi} run {k} finished");
                assert_eq!(sim.split_ms.len(), 5);
                assert_eq!(sim.split_ms.last(), Some(&sim.official_ms));
                assert_eq!(sim.official_ms, sim.gates.iter().map(|g| g.gate_ms + g.penalty_ms).sum::<i32>());
                assert!(sim.official_ms < last, "bank {bi} run {k}: {} !< {last}", sim.official_ms);
                assert!(speedrun::medal(sim.official_ms, sim.par_ms.unwrap_or(0)).is_some());
                last = sim.official_ms;
                penalties += sim.penalty_ms;
            }
            assert!(penalties > 0, "at least one run with penalties");
        }
    }
}
