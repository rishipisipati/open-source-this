//! Ride lifecycle: start, answer (idempotent, one transaction under the ride row lock), quit, results.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::Utc;
use sqlx::PgConnection;
use std::collections::BTreeMap;

use super::auth::CurrentUser;
use super::records::{check_tz, course_of, fluency_dto, medal_str, medal_target, pb_of, splits_against};
use super::{path_id, ApiJson, AppState};
use crate::domain::fluency;
use crate::domain::rasch::eap;
use crate::domain::ride::{self, Commit, Gate, PoolItem};
use crate::domain::scale;
use crate::domain::speedrun::{self, DEFAULT_SEED, MAX_SEED};
use crate::domain::streak;
use crate::error::{AppError, AppResult, FieldErrors};
use crate::model::{
    AnswerRequest, AnswerResult, CourseRef, GateEvents, GateResult, Outcome, Presentation, Ride, RideStarted,
    RideSummary, RunSummary, StartRideRequest, ThetaPoint, TopicStat,
};
use crate::store::records::{self as records, RunRow};
use crate::store::rides::{self as store, AnswerWrite, ItemText, NewPresentation, NewRide, PoolEntry, PresRow, RideRow};

pub fn ride_dto(r: &RideRow) -> Ride {
    Ride {
        id: r.id,
        bank_id: r.bank_id,
        bank_name: r.bank_name.clone(),
        status: r.status.clone(),
        end_reason: r.end_reason.clone(),
        pips: r.pips.map(i32::from),
        health: r.health.map(i32::from),
        score: r.score,
        streak: r.streak,
        best_streak: r.best_streak,
        gates: r.gates,
        correct_count: r.correct_count,
        accuracy: (r.gates > 0).then(|| f64::from(r.correct_count) / f64::from(r.gates)),
        theta: r.theta,
        se: r.se,
        rating: scale::rating(r.theta),
        rating_pm: scale::rating_pm(r.se),
        started_at: r.started_at,
        ended_at: r.ended_at,
        mode: r.mode.clone(),
        course: match (r.course_seed, r.par_ms) {
            (Some(seed), Some(par_ms)) => {
                Some(CourseRef { seed, size: r.target_count, par_ms, is_default: seed == DEFAULT_SEED })
            }
            _ => None,
        },
        target_count: r.target_count,
        cleared_count: r.cleared_count,
        cleared_at: r.cleared_at,
        official_ms: r.official_ms,
        penalty_ms: r.penalty_ms,
        split_ms: r.split_ms.clone(),
        titles: r.titles.clone(),
    }
}

fn curve_dto(c: f32) -> f64 {
    (f64::from(c) * 100.0).round() / 100.0
}

/// Presentation payload: never the correct lane, b or explanation.
fn presentation_dto(p: &PresRow) -> Presentation {
    Presentation {
        id: p.id,
        seq: p.seq,
        stem: p.stem.clone(),
        options: p.lane_options(),
        topic: p.topic.clone(),
        difficulty_label: ride::difficulty_label(p.b_served),
        speed_limit_kmh: i32::from(p.speed_limit_kmh),
        gate_distance_m: i32::from(p.gate_distance_m),
        timeout_ms: p.timeout_ms,
        curve: curve_dto(p.curve),
        rematch: p.is_rematch,
    }
}

/// Outcome of an answered presentation (None while open).
fn outcome_dto(p: &PresRow) -> Option<Outcome> {
    Some(Outcome {
        presentation_id: p.id,
        seq: p.seq,
        lane: i32::from(p.lane?),
        commit: p.commit_kind.clone()?,
        correct: p.correct?,
        correct_lane: i32::from(p.correct_lane),
        points: p.points?,
        early_bonus: p.early_bonus?,
        explanation: p.explanation.clone(),
        gate_ms: p.gate_ms?,
        penalty_ms: p.penalty_ms?,
        rematch: p.is_rematch,
        rematch_in: p.rematch_at_seq.map(|s| s - p.seq),
    })
}

fn rng_seed() -> AppResult<i64> {
    let mut b = [0u8; 8];
    getrandom::getrandom(&mut b).map_err(AppError::internal)?;
    Ok(i64::from_le_bytes(b))
}

/// Target item ids of a ride: the Speedrun course, or the whole bank (Classic). `pool` is in seq order.
fn target_ids(r: &RideRow, pool: &[PoolEntry]) -> Vec<i64> {
    let ids: Vec<i64> = pool.iter().map(|e| e.item.id).collect();
    if r.is_speedrun() {
        speedrun::course(&ids, r.course_seed.unwrap_or(DEFAULT_SEED))
    } else {
        ids
    }
}

/// Select, shuffle and insert the next presentation of a ride (`pool` = current pool, seq order).
async fn serve_next(
    conn: &mut PgConnection,
    r: &RideRow,
    pool: Vec<PoolEntry>,
    seq: i32,
    theta: f64,
) -> AppResult<Presentation> {
    let pick = if r.is_speedrun() {
        let course = target_ids(r, &pool);
        let items: Vec<PoolItem> = pool.into_iter().filter(|e| course.contains(&e.item.id)).map(|e| e.item).collect();
        ride::select_course(&course, &items, seq)
    } else {
        let items: Vec<PoolItem> = pool.into_iter().map(|e| e.item).collect();
        ride::select(&items, theta, r.seed, seq)
    };
    let pick = pick.ok_or_else(|| AppError::internal("empty selection pool"))?;
    let item = store::serve_item(conn, pick.id).await?;
    let order = ride::shuffle(r.seed, seq);
    let lane_options: Vec<String> =
        order.iter().map(|&o| item.options.get(o as usize).cloned().unwrap_or_default()).collect();
    let speed = ride::speed_limit_kmh(item.b);
    let distance = ride::gate_distance_m(&item.stem, &lane_options);
    let timeout_ms = speedrun::timeout_ms(speed, distance);
    // Speedrun roads bend by the course seed so the same course looks the same every run.
    let curve_seed = r.course_seed.map_or(r.seed, i64::from);
    let curve = ride::curve(item.b, curve_seed, seq) as f32;
    let id = store::insert_presentation(
        conn,
        &NewPresentation {
            ride_id: r.id,
            item_id: pick.id,
            seq,
            option_order: order.to_vec(),
            correct_lane: ride::correct_lane(&order, item.correct),
            b_served: item.b,
            speed_limit_kmh: speed as i16,
            gate_distance_m: distance as i16,
            timeout_ms,
            curve,
            is_rematch: pick.rematch,
        },
    )
    .await?;
    Ok(Presentation {
        id,
        seq,
        stem: item.stem,
        options: lane_options,
        topic: item.topic,
        difficulty_label: ride::difficulty_label(item.b),
        speed_limit_kmh: speed,
        gate_distance_m: distance,
        timeout_ms,
        curve: curve_dto(curve),
        rematch: pick.rematch,
    })
}

async fn reload(conn: &mut PgConnection, user_id: i64, ride_id: i64) -> AppResult<RideRow> {
    store::get(&mut *conn, user_id, ride_id)
        .await?
        .ok_or_else(|| AppError::internal("ride vanished inside its transaction"))
}

fn ride_not_found(raw: impl std::fmt::Display) -> AppError {
    AppError::NotFound(format!("Ride {raw} does not exist."))
}

/// POST /api/rides
pub async fn start(
    State(st): State<AppState>,
    me: CurrentUser,
    ApiJson(req): ApiJson<StartRideRequest>,
) -> AppResult<(StatusCode, Json<RideStarted>)> {
    let mut fe = FieldErrors::new();
    if req.bank_id < 1 {
        fe.add("bank_id", "Pick a question bank.");
    }
    let mode = req.mode.as_deref().unwrap_or("classic");
    let speedrun = mode == "speedrun";
    if !speedrun && mode != "classic" {
        fe.add("mode", "Mode must be classic or speedrun.");
    }
    let pips = req.pips.unwrap_or(5);
    if !speedrun && !(1..=10).contains(&pips) {
        fe.add("pips", "Health pips must be between 1 and 10.");
    }
    let new_course = req.new_course.unwrap_or(false);
    if let Some(seed) = req.seed {
        if !(1..=i64::from(MAX_SEED)).contains(&seed) {
            fe.add("seed", "Course seed must be between 1 and 999999.");
        } else if new_course {
            fe.add("seed", "Send a seed or new_course, not both.");
        }
    }
    check_tz(&st, &mut fe, req.tz.as_deref()).await?;
    fe.check()?;
    let uid = me.user.id;
    let mut tx = st.pool.begin().await?;
    // Serialise starts per user so "one active ride" never races into a unique violation.
    store::lock_user(&mut tx, uid).await?;
    let n = store::bank_item_count(&mut *tx, uid, req.bank_id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Bank {} does not exist.", req.bank_id)))?;
    if n < ride::MIN_BANK_ITEMS {
        return Err(AppError::conflict(
            "bank-too-small",
            "Bank too small",
            format!("A bank needs at least {} questions to ride; this one has {n}.", ride::MIN_BANK_ITEMS),
        ));
    }
    store::abandon_active(&mut tx, uid).await?;
    if let Some(tz) = req.tz.as_deref() {
        records::set_tz(&mut tx, uid, tz).await?;
    }
    let new_ride = if speedrun {
        let seed = if new_course {
            (rng_seed()?.unsigned_abs() % (MAX_SEED as u64 - 1)) as i32 + 2
        } else {
            req.seed.map_or(DEFAULT_SEED, |s| s as i32)
        };
        let items = store::item_texts(&mut *tx, &[req.bank_id]).await?;
        let refs: Vec<&ItemText> = items.iter().collect();
        let (_, cref) = course_of(&refs, seed);
        NewRide {
            user_id: uid,
            bank_id: req.bank_id,
            seed: rng_seed()?,
            mode: "speedrun",
            pips: None,
            course_seed: Some(seed),
            par_ms: Some(cref.par_ms),
            target_count: cref.size,
        }
    } else {
        NewRide {
            user_id: uid,
            bank_id: req.bank_id,
            seed: rng_seed()?,
            mode: "classic",
            pips: Some(pips as i16),
            course_seed: None,
            par_ms: None,
            target_count: n as i32,
        }
    };
    let ride_id = store::insert(&mut tx, &new_ride).await?;
    let row = reload(&mut tx, uid, ride_id).await?;
    let pool = store::pool(&mut tx, row.bank_id, row.id).await?;
    let presentation = serve_next(&mut tx, &row, pool, 1, row.theta).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(RideStarted { ride: ride_dto(&row), presentation })))
}

/// POST /api/rides/{ride_id}/answers
pub async fn answer(
    State(st): State<AppState>,
    me: CurrentUser,
    Path(raw): Path<String>,
    ApiJson(req): ApiJson<AnswerRequest>,
) -> AppResult<Json<AnswerResult>> {
    let ride_id = path_id(&raw, "Ride")?;
    let mut fe = FieldErrors::new();
    if !(0..=3).contains(&req.lane) {
        fe.add("lane", "Lane must be 0..3 (A..D).");
    }
    let commit = Commit::parse(&req.commit);
    if commit.is_none() {
        fe.add("commit", "Commit must be boost or timeout.");
    }
    if !(0..=600_000).contains(&req.response_ms) {
        fe.add("response_ms", "response_ms must be between 0 and 600000.");
    }
    let paused_ms = req.paused_ms.unwrap_or(0);
    if !(0..=600_000).contains(&paused_ms) {
        fe.add("paused_ms", "paused_ms must be between 0 and 600000.");
    }
    if req.presentation_id < 1 {
        fe.add("presentation_id", "presentation_id must be a positive id.");
    }
    fe.check()?;
    let commit = commit.unwrap_or(Commit::Timeout);
    let uid = me.user.id;

    let mut tx = st.pool.begin().await?;
    let r = store::lock(&mut tx, uid, ride_id).await?.ok_or_else(|| ride_not_found(ride_id))?;
    let p = store::presentation(&mut tx, r.id, req.presentation_id).await?.ok_or_else(|| {
        AppError::NotFound(format!("Presentation {} is not part of ride {ride_id}.", req.presentation_id))
    })?;

    // Replay: already answered -> stored outcome, nothing changes, no live events.
    if let Some(outcome) = outcome_dto(&p) {
        let next = if r.status == "active" {
            store::open_presentation(&mut *tx, r.id).await?.as_ref().map(presentation_dto)
        } else {
            None
        };
        tx.commit().await?;
        return Ok(Json(AnswerResult { replayed: true, outcome, events: GateEvents::default(), ride: ride_dto(&r), next }));
    }
    if r.status != "active" {
        return Err(AppError::conflict("not-open", "Gate closed", "This ride has ended; the gate can no longer be answered."));
    }

    let lane = req.lane as i16;
    let correct = lane == p.correct_lane;
    // Cheap sanity: game time can't exceed wall time since the gate was served (display + bonus only).
    let wall_ms = (Utc::now() - p.served_at).num_milliseconds().clamp(0, 600_000);
    let response_ms = req.response_ms.min(wall_ms) as i32;
    // Official time: server clock from opened_at (= served_at + 1 s), minus reported pauses.
    let since_opened = store::since_opened_ms(&mut tx, p.id).await?;
    let gate_ms = speedrun::gate_ms(since_opened, paused_ms, p.timeout_ms);
    let mut state = r.state();
    let score = ride::apply(
        &mut state,
        &Gate {
            b_served: p.b_served,
            correct,
            commit,
            response_ms,
            speed_limit_kmh: i32::from(p.speed_limit_kmh),
            gate_distance_m: i32::from(p.gate_distance_m),
        },
    );
    // θ skips rematch gates.
    let (theta, se) = if p.is_rematch {
        (r.theta, r.se)
    } else {
        let mut hist = store::history(&mut tx, r.id).await?;
        hist.push((p.b_served, correct));
        eap(&hist)
    };
    let rematch_at_seq = (!correct).then(|| p.seq + ride::rematch_in(r.seed, p.seq));
    let wrote = store::record_answer(
        &mut tx,
        p.item_id,
        &AnswerWrite {
            presentation_id: p.id,
            lane,
            commit: commit.as_str(),
            correct,
            response_ms,
            points: score.points,
            early_bonus: score.early_bonus,
            theta_after: theta,
            se_after: se,
            paused_ms: paused_ms as i32,
            gate_ms,
            penalty_ms: score.penalty_ms,
            rematch_at_seq,
        },
    )
    .await?;
    if !wrote {
        return Err(AppError::conflict("not-open", "Gate closed", "This gate was already answered."));
    }

    // Finish line + splits, from the ride's rows after this answer.
    let mut events = GateEvents { pip_restored: score.pip_restored, ..GateEvents::default() };
    let pool = store::pool(&mut tx, r.bank_id, r.id).await?;
    let target = target_ids(&r, &pool);
    let cleared_count = pool.iter().filter(|e| e.cleared && target.contains(&e.item.id)).count() as i32;
    let cleared_now = r.cleared_at.is_none() && r.target_count > 0 && cleared_count >= r.target_count;
    events.finish_line = cleared_now;
    let official_ms = r.official_ms + gate_ms + score.penalty_ms;
    let penalty_total = r.penalty_ms + score.penalty_ms;
    let mut split_ms = r.split_ms.clone();
    let mut titles: Vec<String> = r.titles.clone();
    let mut freeze_now = false;
    let mut end_reason = score.ended.then_some("health");
    if r.is_speedrun() {
        let bounds = speedrun::split_boundaries(r.target_count);
        let at_boundary = cleared_count > r.cleared_count && bounds.get(split_ms.len()) == Some(&cleared_count);
        if at_boundary || cleared_now {
            let runs = records::finished_runs(&mut *tx, uid, Some(r.bank_id), r.course_seed).await?;
            let earlier: Vec<&RunRow> = runs.iter().collect();
            if at_boundary {
                split_ms.push(official_ms);
                events.split = splits_against(r.target_count, &split_ms, &earlier).pop();
            }
            if cleared_now {
                end_reason = Some("finished");
                let par = r.par_ms.unwrap_or(0);
                let pb_before = pb_of(earlier.iter().copied()).map(|x| x.official_ms);
                let is_pb = pb_before.is_none_or(|pb| official_ms < pb);
                let gates = records::commits(&mut tx, r.id).await?;
                titles = speedrun::titles(penalty_total, &gates, is_pb, runs.len() as i64 + 1)
                    .into_iter()
                    .map(String::from)
                    .collect();
                let before = pb_before.and_then(|pb| speedrun::medal(pb, par));
                let now_medal = speedrun::medal(official_ms, par);
                freeze_now = now_medal.is_some() && now_medal > before && !r.freeze_earned;
            }
        }
    } else if cleared_now && !r.freeze_earned {
        freeze_now = true;
    }

    // Streak credit at the ride's 5th gate; freeze for a medal step-up / bank cleared (max 3).
    if state.gates == streak::CREDIT_GATES || freeze_now {
        let row = records::lock_streak(&mut tx, uid).await?;
        let mut s = row.streak;
        if state.gates == streak::CREDIT_GATES {
            s = streak::credit(s, row.today);
        }
        if freeze_now {
            events.freeze_earned = s.freezes < streak::MAX_FREEZES;
            s = streak::add_freeze(s);
        }
        records::save_streak(&mut tx, uid, &s).await?;
    }

    // Fluency (server gate time).
    if correct {
        let prev = records::fluency(&mut tx, p.item_id, uid).await?;
        let words = speedrun::words(&p.stem, &p.options);
        let (row, raised) = fluency::update(prev.as_ref(), correct, gate_ms, words, r.id, Utc::now());
        if let Some(f) = row {
            records::upsert_fluency(&mut tx, p.item_id, uid, &f).await?;
        }
        events.fluency = raised.map(fluency::Level::as_str);
    }

    store::save_state(
        &mut tx,
        r.id,
        &store::RideUpdate {
            state: &state,
            theta,
            se,
            cleared_count,
            cleared_now,
            official_ms,
            penalty_ms: penalty_total,
            split_ms: &split_ms,
            titles: &titles,
            freeze_earned: r.freeze_earned || freeze_now,
            end_reason,
        },
    )
    .await?;
    let after = reload(&mut tx, uid, r.id).await?;
    let next = if end_reason.is_some() { None } else { Some(serve_next(&mut tx, &after, pool, p.seq + 1, theta).await?) };
    tx.commit().await?;
    let outcome = Outcome {
        presentation_id: p.id,
        seq: p.seq,
        lane: i32::from(lane),
        commit: commit.as_str().into(),
        correct,
        correct_lane: i32::from(p.correct_lane),
        points: score.points,
        early_bonus: score.early_bonus,
        explanation: p.explanation.clone(),
        gate_ms,
        penalty_ms: score.penalty_ms,
        rematch: p.is_rematch,
        rematch_in: rematch_at_seq.map(|s| s - p.seq),
    };
    Ok(Json(AnswerResult { replayed: false, outcome, events, ride: ride_dto(&after), next }))
}

/// POST /api/rides/{ride_id}/quit (idempotent on ended rides).
pub async fn quit(State(st): State<AppState>, me: CurrentUser, Path(raw): Path<String>) -> AppResult<Json<Ride>> {
    let ride_id = path_id(&raw, "Ride")?;
    let mut tx = st.pool.begin().await?;
    let r = store::lock(&mut tx, me.user.id, ride_id).await?.ok_or_else(|| ride_not_found(ride_id))?;
    if r.status == "active" {
        store::quit(&mut tx, r.id).await?;
    }
    let after = reload(&mut tx, me.user.id, r.id).await?;
    tx.commit().await?;
    Ok(Json(ride_dto(&after)))
}

/// GET /api/rides/{ride_id}: results (answered gates only; works on active rides too).
pub async fn results(State(st): State<AppState>, me: CurrentUser, Path(raw): Path<String>) -> AppResult<Json<RideSummary>> {
    let ride_id = path_id(&raw, "Ride")?;
    let r = store::get(&st.pool, me.user.id, ride_id).await?.ok_or_else(|| ride_not_found(ride_id))?;
    let rows = store::answered(&st.pool, r.id).await?;
    let mut trace = Vec::with_capacity(rows.len());
    let mut by_topic: BTreeMap<Option<String>, (i64, i64)> = BTreeMap::new();
    let mut gates = Vec::with_capacity(rows.len());
    for p in &rows {
        let Some(outcome) = outcome_dto(p) else { continue };
        let theta = p.theta_after.unwrap_or(0.0);
        let se = p.se_after.unwrap_or(1.0);
        let (lo, hi) = scale::band(theta, se);
        trace.push(ThetaPoint { n: p.seq, rating: scale::rating(theta), lo, hi, correct: outcome.correct });
        let e = by_topic.entry(p.topic.clone()).or_default();
        e.0 += 1;
        e.1 += i64::from(outcome.correct);
        gates.push(GateResult {
            outcome,
            stem: p.stem.clone(),
            options: p.lane_options(),
            topic: p.topic.clone(),
            response_ms: p.response_ms.unwrap_or(0),
        });
    }
    let mut topics: Vec<TopicStat> = by_topic
        .into_iter()
        .map(|(topic, (n, c))| TopicStat { topic, n, correct: c, accuracy: c as f64 / n.max(1) as f64 })
        .collect();
    topics.sort_by(|a, b| b.n.cmp(&a.n).then_with(|| a.topic.is_none().cmp(&b.topic.is_none())).then_with(|| a.topic.cmp(&b.topic)));
    let run = run_summary(&st, me.user.id, &r).await?;
    Ok(Json(RideSummary { ride: ride_dto(&r), trace, topics, gates, run }))
}

/// Run card (Speedrun) / Classic end extras.
async fn run_summary(st: &AppState, user_id: i64, r: &RideRow) -> AppResult<RunSummary> {
    let fl = records::fluency_counts(&st.pool, user_id, &[r.bank_id]).await?;
    let item_count = store::bank_item_count(&st.pool, user_id, r.bank_id).await?.unwrap_or(0);
    let newly_fluent = records::newly_fluent(&st.pool, user_id, r.id).await?;
    let mut run = RunSummary {
        medal: None,
        attempt: None,
        is_pb: false,
        pb_before_ms: None,
        pb_delta_ms: None,
        splits: Vec::new(),
        sum_of_best_ms: None,
        next_medal: None,
        newly_fluent,
        fluency: fluency_dto(item_count, fl.get(&r.bank_id)),
        titles: r.titles.clone(),
    };
    let (Some(seed), Some(par)) = (r.course_seed, r.par_ms) else { return Ok(run) };
    let runs = records::finished_runs(&st.pool, user_id, Some(r.bank_id), Some(seed)).await?;
    let finished = r.end_reason.as_deref() == Some("finished");
    let idx = runs.iter().position(|x| x.id == r.id);
    let (earlier, upto): (Vec<&RunRow>, Vec<&RunRow>) = match (finished, idx) {
        (true, Some(i)) => (runs[..i].iter().collect(), runs[..=i].iter().collect()),
        _ => (runs.iter().collect(), runs.iter().collect()),
    };
    let pb_before = pb_of(earlier.iter().copied()).map(|x| x.official_ms);
    run.pb_before_ms = pb_before;
    run.splits = splits_against(r.target_count, &r.split_ms, &earlier);
    run.sum_of_best_ms = speedrun::sum_of_best(upto.iter().map(|x| x.split_ms.as_slice()));
    let mut best = pb_before;
    if finished {
        run.medal = medal_str(speedrun::medal(r.official_ms, par));
        run.attempt = Some(earlier.len() as i64 + 1);
        run.is_pb = pb_before.is_none_or(|pb| r.official_ms < pb);
        run.pb_delta_ms = pb_before.map(|pb| r.official_ms - pb);
        best = Some(best.map_or(r.official_ms, |b| b.min(r.official_ms)));
    }
    run.next_medal = best.and_then(|b| medal_target(b, par));
    Ok(run)
}
