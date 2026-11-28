//! Rides and presentations. The answer path runs on one transaction holding the ride row lock.

use chrono::{DateTime, Utc};
use sqlx::{PgConnection, PgExecutor};

use crate::domain::ride::{PoolItem, RideState};
use crate::error::AppResult;

#[derive(Debug, Clone)]
pub struct RideRow {
    pub id: i64,
    pub bank_id: i64,
    pub bank_name: String,
    pub status: String,
    pub end_reason: Option<String>,
    pub seed: i64,
    pub pips: i16,
    pub health: i16,
    pub score: i32,
    pub streak: i32,
    pub best_streak: i32,
    pub gates: i32,
    pub correct_count: i32,
    pub theta: f64,
    pub se: f64,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
}

impl RideRow {
    pub fn state(&self) -> RideState {
        RideState {
            health: i32::from(self.health),
            score: self.score,
            streak: self.streak,
            best_streak: self.best_streak,
            gates: self.gates,
            correct_count: self.correct_count,
        }
    }
}

pub async fn get(db: impl PgExecutor<'_>, user_id: i64, ride_id: i64) -> AppResult<Option<RideRow>> {
    let r = sqlx::query_as!(
        RideRow,
        "SELECT r.id, r.bank_id, b.name AS bank_name, r.status, r.end_reason, r.seed, r.pips, r.health, r.score,
                r.streak, r.best_streak, r.gates, r.correct_count, r.theta, r.se, r.started_at, r.ended_at
         FROM rides r JOIN banks b ON b.id = r.bank_id
         WHERE r.id = $1 AND r.user_id = $2",
        ride_id,
        user_id
    )
    .fetch_optional(db)
    .await?;
    Ok(r)
}

/// Same as `get` but locks the ride row for the rest of the transaction (answer / quit).
pub async fn lock(conn: &mut PgConnection, user_id: i64, ride_id: i64) -> AppResult<Option<RideRow>> {
    let r = sqlx::query_as!(
        RideRow,
        "SELECT r.id, r.bank_id, b.name AS bank_name, r.status, r.end_reason, r.seed, r.pips, r.health, r.score,
                r.streak, r.best_streak, r.gates, r.correct_count, r.theta, r.se, r.started_at, r.ended_at
         FROM rides r JOIN banks b ON b.id = r.bank_id
         WHERE r.id = $1 AND r.user_id = $2
         FOR UPDATE OF r",
        ride_id,
        user_id
    )
    .fetch_optional(&mut *conn)
    .await?;
    Ok(r)
}

/// Most recent ride with at least one answered gate (garage "last ride").
pub async fn last_for_user(db: impl PgExecutor<'_>, user_id: i64) -> AppResult<Option<RideRow>> {
    let r = sqlx::query_as!(
        RideRow,
        "SELECT r.id, r.bank_id, b.name AS bank_name, r.status, r.end_reason, r.seed, r.pips, r.health, r.score,
                r.streak, r.best_streak, r.gates, r.correct_count, r.theta, r.se, r.started_at, r.ended_at
         FROM rides r JOIN banks b ON b.id = r.bank_id
         WHERE r.user_id = $1 AND r.gates >= 1
         ORDER BY r.started_at DESC, r.id DESC LIMIT 1",
        user_id
    )
    .fetch_optional(db)
    .await?;
    Ok(r)
}

/// Finished rides with >= 1 gate for a bank: the most recent 500, oldest first.
pub async fn finished_for_bank(db: impl PgExecutor<'_>, user_id: i64, bank_id: i64) -> AppResult<Vec<RideRow>> {
    let rows = sqlx::query_as!(
        RideRow,
        r#"SELECT id AS "id!", bank_id AS "bank_id!", bank_name AS "bank_name!", status AS "status!", end_reason,
                  seed AS "seed!", pips AS "pips!", health AS "health!", score AS "score!", streak AS "streak!",
                  best_streak AS "best_streak!", gates AS "gates!", correct_count AS "correct_count!",
                  theta AS "theta!", se AS "se!", started_at AS "started_at!", ended_at
           FROM (SELECT r.id, r.bank_id, b.name AS bank_name, r.status, r.end_reason, r.seed, r.pips, r.health,
                        r.score, r.streak, r.best_streak, r.gates, r.correct_count, r.theta, r.se, r.started_at,
                        r.ended_at
                 FROM rides r JOIN banks b ON b.id = r.bank_id
                 WHERE r.user_id = $1 AND r.bank_id = $2 AND r.status = 'ended' AND r.gates >= 1
                 ORDER BY r.started_at DESC, r.id DESC LIMIT 500) t
           ORDER BY started_at, id"#,
        user_id,
        bank_id
    )
    .fetch_all(db)
    .await?;
    Ok(rows)
}

/// Number of items of an owned bank (None = no such bank for this user).
pub async fn bank_item_count(db: impl PgExecutor<'_>, user_id: i64, bank_id: i64) -> AppResult<Option<i64>> {
    let n = sqlx::query_scalar!(
        r#"SELECT (SELECT count(*) FROM items WHERE bank_id = b.id) AS "n!"
           FROM banks b WHERE b.id = $1 AND b.user_id = $2"#,
        bank_id,
        user_id
    )
    .fetch_optional(db)
    .await?;
    Ok(n)
}

/// End the user's active ride, if any, as abandoned.
pub async fn abandon_active(conn: &mut PgConnection, user_id: i64) -> AppResult<()> {
    sqlx::query!(
        "UPDATE rides SET status = 'ended', end_reason = 'abandoned', ended_at = greatest(now(), started_at)
         WHERE user_id = $1 AND status = 'active'",
        user_id
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

pub async fn insert(conn: &mut PgConnection, user_id: i64, bank_id: i64, seed: i64, pips: i16) -> AppResult<i64> {
    let id = sqlx::query_scalar!(
        "INSERT INTO rides (user_id, bank_id, seed, pips, health) VALUES ($1, $2, $3, $4, $4) RETURNING id",
        user_id,
        bank_id,
        seed,
        pips
    )
    .fetch_one(&mut *conn)
    .await?;
    Ok(id)
}

/// Selection pool: every item of the bank with the last seq it was served at in this ride.
pub async fn pool(conn: &mut PgConnection, bank_id: i64, ride_id: i64) -> AppResult<Vec<PoolItem>> {
    let rows = sqlx::query!(
        r#"SELECT i.id, i.b, s.last_seen AS "last_seen?"
           FROM items i
           LEFT JOIN (SELECT item_id, max(seq) AS last_seen FROM presentations WHERE ride_id = $2 GROUP BY item_id) s
             ON s.item_id = i.id
           WHERE i.bank_id = $1"#,
        bank_id,
        ride_id
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().map(|r| PoolItem { id: r.id, b: r.b, last_seen: r.last_seen }).collect())
}

pub struct ServeItem {
    pub stem: String,
    pub options: Vec<String>,
    pub correct: i16,
    pub topic: Option<String>,
    pub b: f64,
}

pub async fn serve_item(conn: &mut PgConnection, item_id: i64) -> AppResult<ServeItem> {
    let r = sqlx::query_as!(ServeItem, "SELECT stem, options, correct, topic, b FROM items WHERE id = $1", item_id)
        .fetch_one(&mut *conn)
        .await?;
    Ok(r)
}

pub struct NewPresentation {
    pub ride_id: i64,
    pub item_id: i64,
    pub seq: i32,
    pub option_order: Vec<i16>,
    pub correct_lane: i16,
    pub b_served: f64,
    pub speed_limit_kmh: i16,
    pub gate_distance_m: i16,
}

pub async fn insert_presentation(conn: &mut PgConnection, p: &NewPresentation) -> AppResult<i64> {
    let id = sqlx::query_scalar!(
        "INSERT INTO presentations (ride_id, item_id, seq, option_order, correct_lane, b_served, speed_limit_kmh,
                                    gate_distance_m)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING id",
        p.ride_id,
        p.item_id,
        p.seq,
        &p.option_order,
        p.correct_lane,
        p.b_served,
        p.speed_limit_kmh,
        p.gate_distance_m
    )
    .fetch_one(&mut *conn)
    .await?;
    Ok(id)
}

/// A presentation joined with its item. Answer columns are None while open.
#[derive(Debug, Clone)]
pub struct PresRow {
    pub id: i64,
    pub item_id: i64,
    pub seq: i32,
    pub option_order: Vec<i16>,
    pub correct_lane: i16,
    pub b_served: f64,
    pub speed_limit_kmh: i16,
    pub gate_distance_m: i16,
    pub served_at: DateTime<Utc>,
    pub lane: Option<i16>,
    pub commit_kind: Option<String>,
    pub correct: Option<bool>,
    pub response_ms: Option<i32>,
    pub points: Option<i32>,
    pub early_bonus: Option<i32>,
    pub theta_after: Option<f64>,
    pub se_after: Option<f64>,
    pub stem: String,
    pub options: Vec<String>,
    pub topic: Option<String>,
    pub explanation: Option<String>,
}

impl PresRow {
    /// Options in lane order A-D.
    pub fn lane_options(&self) -> Vec<String> {
        self.option_order
            .iter()
            .map(|&o| self.options.get(o as usize).cloned().unwrap_or_default())
            .collect()
    }
}

pub async fn presentation(conn: &mut PgConnection, ride_id: i64, presentation_id: i64) -> AppResult<Option<PresRow>> {
    let r = sqlx::query_as!(
        PresRow,
        "SELECT p.id, p.item_id, p.seq, p.option_order, p.correct_lane, p.b_served, p.speed_limit_kmh,
                p.gate_distance_m, p.served_at, p.lane, p.commit_kind, p.correct, p.response_ms, p.points,
                p.early_bonus, p.theta_after, p.se_after, i.stem, i.options, i.topic, i.explanation
         FROM presentations p JOIN items i ON i.id = p.item_id
         WHERE p.ride_id = $1 AND p.id = $2",
        ride_id,
        presentation_id
    )
    .fetch_optional(&mut *conn)
    .await?;
    Ok(r)
}

pub async fn open_presentation(db: impl PgExecutor<'_>, ride_id: i64) -> AppResult<Option<PresRow>> {
    let r = sqlx::query_as!(
        PresRow,
        "SELECT p.id, p.item_id, p.seq, p.option_order, p.correct_lane, p.b_served, p.speed_limit_kmh,
                p.gate_distance_m, p.served_at, p.lane, p.commit_kind, p.correct, p.response_ms, p.points,
                p.early_bonus, p.theta_after, p.se_after, i.stem, i.options, i.topic, i.explanation
         FROM presentations p JOIN items i ON i.id = p.item_id
         WHERE p.ride_id = $1 AND p.answered_at IS NULL",
        ride_id
    )
    .fetch_optional(db)
    .await?;
    Ok(r)
}

/// Answered gates in order (results screen).
pub async fn answered(db: impl PgExecutor<'_>, ride_id: i64) -> AppResult<Vec<PresRow>> {
    let rows = sqlx::query_as!(
        PresRow,
        "SELECT p.id, p.item_id, p.seq, p.option_order, p.correct_lane, p.b_served, p.speed_limit_kmh,
                p.gate_distance_m, p.served_at, p.lane, p.commit_kind, p.correct, p.response_ms, p.points,
                p.early_bonus, p.theta_after, p.se_after, i.stem, i.options, i.topic, i.explanation
         FROM presentations p JOIN items i ON i.id = p.item_id
         WHERE p.ride_id = $1 AND p.answered_at IS NOT NULL
         ORDER BY p.seq",
        ride_id
    )
    .fetch_all(db)
    .await?;
    Ok(rows)
}

/// (b_served, correct) of answered gates, for EAP.
pub async fn history(conn: &mut PgConnection, ride_id: i64) -> AppResult<Vec<(f64, bool)>> {
    let rows = sqlx::query!(
        r#"SELECT b_served, correct AS "correct!" FROM presentations
           WHERE ride_id = $1 AND answered_at IS NOT NULL ORDER BY seq"#,
        ride_id
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().map(|r| (r.b_served, r.correct)).collect())
}

pub struct AnswerWrite {
    pub presentation_id: i64,
    pub lane: i16,
    pub commit: &'static str,
    pub correct: bool,
    pub response_ms: i32,
    pub points: i32,
    pub early_bonus: i32,
    pub theta_after: f64,
    pub se_after: f64,
}

/// Record the answer on the open presentation and bump the item's counters. Returns false when the
/// presentation was already answered (cannot happen under the ride lock; defensive).
pub async fn record_answer(conn: &mut PgConnection, item_id: i64, a: &AnswerWrite) -> AppResult<bool> {
    let res = sqlx::query!(
        "UPDATE presentations SET lane = $2, commit_kind = $3, correct = $4, response_ms = $5, points = $6,
                early_bonus = $7, theta_after = $8, se_after = $9, answered_at = now()
         WHERE id = $1 AND answered_at IS NULL",
        a.presentation_id,
        a.lane,
        a.commit,
        a.correct,
        a.response_ms,
        a.points,
        a.early_bonus,
        a.theta_after,
        a.se_after
    )
    .execute(&mut *conn)
    .await?;
    if res.rows_affected() != 1 {
        return Ok(false);
    }
    sqlx::query!(
        "UPDATE items SET n_responses = n_responses + 1, n_correct = n_correct + $2 WHERE id = $1",
        item_id,
        i32::from(a.correct)
    )
    .execute(&mut *conn)
    .await?;
    Ok(true)
}

/// Persist HUD state + θ; `ended` ends the ride with reason health.
pub async fn save_state(
    conn: &mut PgConnection,
    ride_id: i64,
    s: &RideState,
    theta: f64,
    se: f64,
    ended: bool,
) -> AppResult<()> {
    sqlx::query!(
        "UPDATE rides SET health = $2, score = $3, streak = $4, best_streak = $5, gates = $6, correct_count = $7,
                theta = $8, se = $9,
                status = CASE WHEN $10 THEN 'ended' ELSE status END,
                end_reason = CASE WHEN $10 THEN 'health' ELSE end_reason END,
                ended_at = CASE WHEN $10 THEN greatest(now(), started_at) ELSE ended_at END
         WHERE id = $1",
        ride_id,
        s.health as i16,
        s.score,
        s.streak,
        s.best_streak,
        s.gates,
        s.correct_count,
        theta,
        se,
        ended
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

pub async fn quit(conn: &mut PgConnection, ride_id: i64) -> AppResult<()> {
    sqlx::query!(
        "UPDATE rides SET status = 'ended', end_reason = 'quit', ended_at = greatest(now(), started_at)
         WHERE id = $1 AND status = 'active'",
        ride_id
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Row-lock the user (serialises ride starts per user).
pub async fn lock_user(conn: &mut PgConnection, user_id: i64) -> AppResult<()> {
    sqlx::query_scalar!("SELECT id FROM users WHERE id = $1 FOR UPDATE", user_id)
        .fetch_optional(&mut *conn)
        .await?;
    Ok(())
}
