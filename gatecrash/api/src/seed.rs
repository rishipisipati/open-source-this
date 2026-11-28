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

/// Demo rides: (bank index, simulated true θ, pips, days ago, max gates before quitting).
const DEMO_RIDES: [(usize, f64, i32, i64, i32); 6] =
    [(0, 0.4, 5, 9, 18), (0, 0.9, 5, 3, 26), (1, -0.3, 3, 8, 14), (1, 0.5, 5, 2, 22), (2, 0.2, 5, 6, 20), (2, 0.8, 4, 1, 24)];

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
    pub lane: i16,
    pub commit: Commit,
    pub correct: bool,
    pub response_ms: i32,
    pub points: i32,
    pub early_bonus: i32,
    pub theta: f64,
    pub se: f64,
}

/// Simulate a ride with the real rules (selection, shuffle, scoring, EAP). Deterministic per seed.
/// `items` are (id, b, correct index, stem, options).
pub fn simulate_ride(
    items: &[(i64, f64, i16, String, [String; 4])],
    true_theta: f64,
    pips: i32,
    max_gates: i32,
    seed: i64,
) -> (RideState, Vec<SimGate>, bool) {
    let mut state = RideState::new(pips);
    let mut pool: Vec<PoolItem> = items.iter().map(|i| PoolItem { id: i.0, b: i.1, last_seen: None }).collect();
    let mut hist: Vec<(f64, bool)> = Vec::new();
    let mut gates = Vec::new();
    let mut theta = 0.0;
    let mut rng = Rng::for_gate(seed, 0, STREAM_SIM);
    for seq in 1..=max_gates {
        let Some(id) = ride::select(&pool, theta, seed, seq) else { break };
        let Some(item) = items.iter().find(|i| i.0 == id) else { break };
        let order = ride::shuffle(seed, seq);
        let lane_opts: Vec<String> = order.iter().map(|&o| item.4[o as usize].clone()).collect();
        let speed = ride::speed_limit_kmh(item.1);
        let distance = ride::gate_distance_m(&item.3, &lane_opts);
        let correct_lane = ride::correct_lane(&order, item.2);
        let correct = rng.unit() < p_correct(true_theta, item.1);
        let lane = if correct { correct_lane } else { ((correct_lane as usize + 1 + rng.below(3)) % 4) as i16 };
        let full_ms = distance as f64 / (speed as f64 / 3.6) * 1000.0;
        let (commit, response_ms) = if rng.unit() < 0.8 {
            (Commit::Boost, (full_ms * (0.35 + 0.6 * rng.unit())) as i32)
        } else {
            (Commit::Timeout, full_ms as i32)
        };
        let g = ride::apply(
            &mut state,
            &Gate { b_served: item.1, correct, commit, response_ms, speed_limit_kmh: speed, gate_distance_m: distance },
        );
        hist.push((item.1, correct));
        let (t, se) = eap(&hist);
        theta = t;
        if let Some(p) = pool.iter_mut().find(|p| p.id == id) {
            p.last_seen = Some(seq);
        }
        gates.push(SimGate {
            item_id: id,
            seq,
            order,
            correct_lane,
            b: item.1,
            speed,
            distance,
            lane,
            commit,
            correct,
            response_ms,
            points: g.points,
            early_bonus: g.early_bonus,
            theta: t,
            se,
        });
        if g.ended {
            return (state, gates, true);
        }
    }
    (state, gates, false)
}

/// Domain demo data: three original banks (UNNEST bulk inserts) and six past rides for the demo
/// admin, simulated with the real ride rules. Idempotent: skipped when the admin already has banks.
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
    let created: Vec<DateTime<Utc>> = (0..banks.len()).map(|i| now - Duration::days(12) + Duration::minutes(i as i64)).collect();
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

    // Items of all banks in one statement.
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

    // Simulate the rides.
    let mut r_bank = Vec::new();
    let mut r_seed = Vec::new();
    let mut r_pips = Vec::new();
    let mut r_state: Vec<RideState> = Vec::new();
    let mut r_theta = Vec::new();
    let mut r_se = Vec::new();
    let mut r_reason = Vec::new();
    let mut r_start = Vec::new();
    let mut r_end = Vec::new();
    let mut r_gates: Vec<Vec<SimGate>> = Vec::new();
    for (k, &(bi, true_theta, pips, days_ago, max_gates)) in DEMO_RIDES.iter().enumerate() {
        let bid = bank_id(&banks[bi].0);
        let mut items: Vec<(i64, f64, i16, String, [String; 4])> = item_rows
            .iter()
            .filter(|r| r.bank_id == bid && r.options.len() == 4)
            .map(|r| {
                let o = &r.options;
                (r.id, r.b, r.correct, r.stem.clone(), [o[0].clone(), o[1].clone(), o[2].clone(), o[3].clone()])
            })
            .collect();
        items.sort_by_key(|i| i.0);
        let seed = splitmix64(9000 + k as u64) as i64;
        let (state, gates, died) = simulate_ride(&items, true_theta, pips, max_gates, seed);
        let start = now - Duration::days(days_ago) - Duration::hours(2) + Duration::minutes(7 * k as i64);
        let total_ms: i64 = gates.iter().map(|g| i64::from(g.response_ms) + 2_500).sum();
        r_bank.push(bid);
        r_seed.push(seed);
        r_pips.push(pips as i16);
        r_theta.push(gates.last().map(|g| g.theta).unwrap_or(0.0));
        r_se.push(gates.last().map(|g| g.se).unwrap_or(1.0));
        r_reason.push(if died { "health".to_string() } else { "quit".to_string() });
        r_start.push(start);
        r_end.push(start + Duration::milliseconds(total_ms));
        r_state.push(state);
        r_gates.push(gates);
    }
    let ride_rows = sqlx::query!(
        "INSERT INTO rides (user_id, bank_id, status, end_reason, seed, pips, health, score, streak, best_streak,
                            gates, correct_count, theta, se, started_at, ended_at)
         SELECT $1, u.bank_id, 'ended', u.reason, u.seed, u.pips, u.health, u.score, u.streak, u.best_streak,
                u.gates, u.correct_count, u.theta, u.se, u.started_at, u.ended_at
         FROM UNNEST($2::int8[], $3::text[], $4::int8[], $5::int2[], $6::int2[], $7::int4[], $8::int4[], $9::int4[],
                     $10::int4[], $11::int4[], $12::float8[], $13::float8[], $14::timestamptz[], $15::timestamptz[])
              AS u(bank_id, reason, seed, pips, health, score, streak, best_streak, gates, correct_count, theta, se,
                   started_at, ended_at)
         RETURNING id, seed",
        uid,
        &r_bank,
        &r_reason,
        &r_seed,
        &r_pips,
        &r_state.iter().map(|s| s.health as i16).collect::<Vec<_>>(),
        &r_state.iter().map(|s| s.score).collect::<Vec<_>>(),
        &r_state.iter().map(|s| s.streak).collect::<Vec<_>>(),
        &r_state.iter().map(|s| s.best_streak).collect::<Vec<_>>(),
        &r_state.iter().map(|s| s.gates).collect::<Vec<_>>(),
        &r_state.iter().map(|s| s.correct_count).collect::<Vec<_>>(),
        &r_theta,
        &r_se,
        &r_start,
        &r_end
    )
    .fetch_all(&mut *conn)
    .await?;

    // Presentations of all rides in one statement (option_order passed as four columns).
    let mut p_ride = Vec::new();
    let mut p_item = Vec::new();
    let mut p_seq = Vec::new();
    let mut p_ord: [Vec<i16>; 4] = Default::default();
    let mut p_cl = Vec::new();
    let mut p_b = Vec::new();
    let mut p_speed = Vec::new();
    let mut p_dist = Vec::new();
    let mut p_served = Vec::new();
    let mut p_lane = Vec::new();
    let mut p_commit = Vec::new();
    let mut p_correct = Vec::new();
    let mut p_ms = Vec::new();
    let mut p_points = Vec::new();
    let mut p_bonus = Vec::new();
    let mut p_theta = Vec::new();
    let mut p_se = Vec::new();
    let mut p_answered = Vec::new();
    let mut counts: std::collections::BTreeMap<i64, (i32, i32)> = std::collections::BTreeMap::new();
    for (k, gates) in r_gates.iter().enumerate() {
        let rid = ride_rows.iter().find(|r| r.seed == r_seed[k]).map(|r| r.id).unwrap_or(0);
        let mut t = r_start[k];
        for g in gates {
            let served = t + Duration::milliseconds(1_500);
            let answered = served + Duration::milliseconds(i64::from(g.response_ms));
            t = answered + Duration::milliseconds(1_000);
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
            p_lane.push(g.lane);
            p_commit.push(g.commit.as_str().to_string());
            p_correct.push(g.correct);
            p_ms.push(g.response_ms);
            p_points.push(g.points);
            p_bonus.push(g.early_bonus);
            p_theta.push(g.theta);
            p_se.push(g.se);
            p_answered.push(answered);
            let c = counts.entry(g.item_id).or_default();
            c.0 += 1;
            c.1 += i32::from(g.correct);
        }
    }
    sqlx::query!(
        "INSERT INTO presentations (ride_id, item_id, seq, option_order, correct_lane, b_served, speed_limit_kmh,
                                    gate_distance_m, served_at, lane, commit_kind, correct, response_ms, points,
                                    early_bonus, theta_after, se_after, answered_at)
         SELECT u.ride_id, u.item_id, u.seq, ARRAY[u.o0, u.o1, u.o2, u.o3], u.cl, u.b, u.speed, u.dist, u.served,
                u.lane, u.commit_kind, u.correct, u.ms, u.points, u.bonus, u.theta, u.se, u.answered
         FROM UNNEST($1::int8[], $2::int8[], $3::int4[], $4::int2[], $5::int2[], $6::int2[], $7::int2[], $8::int2[],
                     $9::float8[], $10::int2[], $11::int2[], $12::timestamptz[], $13::int2[], $14::text[], $15::bool[],
                     $16::int4[], $17::int4[], $18::int4[], $19::float8[], $20::float8[], $21::timestamptz[])
              AS u(ride_id, item_id, seq, o0, o1, o2, o3, cl, b, speed, dist, served, lane, commit_kind, correct, ms,
                   points, bonus, theta, se, answered)",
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
        &p_answered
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
    tracing::info!(banks = banks.len(), items = item_rows.len(), rides = ride_rows.len(), gates = p_ride.len(), "seeded demo data");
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

    #[test]
    fn simulated_ride_is_deterministic_and_consistent() {
        let banks = demo_banks().expect("banks");
        let items: Vec<(i64, f64, i16, String, [String; 4])> =
            banks[0].1.iter().map(|r| (r.row as i64, r.difficulty, r.correct, r.stem.clone(), r.options.clone())).collect();
        let a = simulate_ride(&items, 0.5, 3, 60, 77);
        let b = simulate_ride(&items, 0.5, 3, 60, 77);
        assert_eq!(a.0, b.0);
        let (state, gates, died) = a;
        assert_eq!(state.gates as usize, gates.len());
        assert_eq!(state.score, gates.iter().map(|g| g.points).sum::<i32>());
        assert_eq!(died, state.health == 0);
        // no repeats before the bank (40 items) is exhausted
        let first: Vec<i64> = gates.iter().take(40).map(|g| g.item_id).collect();
        let uniq: std::collections::BTreeSet<_> = first.iter().collect();
        assert_eq!(uniq.len(), first.len());
    }
}
