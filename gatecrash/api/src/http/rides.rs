//! Ride lifecycle: start, answer (idempotent, one transaction under the ride row lock), quit, results.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::Utc;
use sqlx::PgConnection;
use std::collections::BTreeMap;

use super::auth::CurrentUser;
use super::{path_id, ApiJson, AppState};
use crate::domain::rasch::eap;
use crate::domain::ride::{self, Commit, Gate};
use crate::domain::scale;
use crate::error::{AppError, AppResult, FieldErrors};
use crate::model::{
    AnswerRequest, AnswerResult, GateResult, Outcome, Presentation, Ride, RideStarted, RideSummary, StartRideRequest,
    ThetaPoint, TopicStat,
};
use crate::store::rides::{self as store, AnswerWrite, NewPresentation, PresRow, RideRow};

pub fn ride_dto(r: &RideRow) -> Ride {
    Ride {
        id: r.id,
        bank_id: r.bank_id,
        bank_name: r.bank_name.clone(),
        status: r.status.clone(),
        end_reason: r.end_reason.clone(),
        pips: i32::from(r.pips),
        health: i32::from(r.health),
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
    }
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
    })
}

fn rng_seed() -> AppResult<i64> {
    let mut b = [0u8; 8];
    getrandom::getrandom(&mut b).map_err(AppError::internal)?;
    Ok(i64::from_le_bytes(b))
}

/// Select, shuffle and insert the next presentation of a ride.
async fn serve_next(conn: &mut PgConnection, r: &RideRow, seq: i32, theta: f64) -> AppResult<Presentation> {
    let pool = store::pool(conn, r.bank_id, r.id).await?;
    let item_id = ride::select(&pool, theta, r.seed, seq).ok_or_else(|| AppError::internal("empty selection pool"))?;
    let item = store::serve_item(conn, item_id).await?;
    let order = ride::shuffle(r.seed, seq);
    let lane_options: Vec<String> =
        order.iter().map(|&o| item.options.get(o as usize).cloned().unwrap_or_default()).collect();
    let speed = ride::speed_limit_kmh(item.b);
    let distance = ride::gate_distance_m(&item.stem, &lane_options);
    let id = store::insert_presentation(
        conn,
        &NewPresentation {
            ride_id: r.id,
            item_id,
            seq,
            option_order: order.to_vec(),
            correct_lane: ride::correct_lane(&order, item.correct),
            b_served: item.b,
            speed_limit_kmh: speed as i16,
            gate_distance_m: distance as i16,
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
    let pips = req.pips.unwrap_or(5);
    if !(1..=10).contains(&pips) {
        fe.add("pips", "Health pips must be between 1 and 10.");
    }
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
    let ride_id = store::insert(&mut tx, uid, req.bank_id, rng_seed()?, pips as i16).await?;
    let row = reload(&mut tx, uid, ride_id).await?;
    let presentation = serve_next(&mut tx, &row, 1, row.theta).await?;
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

    // Replay: already answered -> stored outcome, nothing changes.
    if let Some(outcome) = outcome_dto(&p) {
        let next = if r.status == "active" {
            store::open_presentation(&mut *tx, r.id).await?.as_ref().map(presentation_dto)
        } else {
            None
        };
        tx.commit().await?;
        return Ok(Json(AnswerResult { replayed: true, outcome, ride: ride_dto(&r), next }));
    }
    if r.status != "active" {
        return Err(AppError::conflict("not-open", "Gate closed", "This ride has ended; the gate can no longer be answered."));
    }

    let lane = req.lane as i16;
    let correct = lane == p.correct_lane;
    // Cheap sanity: game time can't exceed wall time since the gate was served.
    let wall_ms = (Utc::now() - p.served_at).num_milliseconds().clamp(0, 600_000);
    let response_ms = req.response_ms.min(wall_ms) as i32;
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
    let mut hist = store::history(&mut tx, r.id).await?;
    hist.push((p.b_served, correct));
    let (theta, se) = eap(&hist);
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
        },
    )
    .await?;
    if !wrote {
        return Err(AppError::conflict("not-open", "Gate closed", "This gate was already answered."));
    }
    store::save_state(&mut tx, r.id, &state, theta, se, score.ended).await?;
    let after = reload(&mut tx, uid, r.id).await?;
    let next = if score.ended { None } else { Some(serve_next(&mut tx, &after, p.seq + 1, theta).await?) };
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
    };
    Ok(Json(AnswerResult { replayed: false, outcome, ride: ride_dto(&after), next }))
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
    Ok(Json(RideSummary { ride: ride_dto(&r), trace, topics, gates }))
}
