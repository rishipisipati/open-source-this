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
    pub pips: Option<i16>,
    pub health: Option<i16>,
    pub score: i32,
    pub streak: i32,
    pub best_streak: i32,
    pub gates: i32,
    pub correct_count: i32,
    pub theta: f64,
    pub se: f64,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
    pub mode: String,
    pub course_seed: Option<i32>,
    pub par_ms: Option<i32>,
    pub target_count: i32,
    pub cleared_count: i32,
    pub cleared_at: Option<DateTime<Utc>>,
    pub official_ms: i32,
    pub penalty_ms: i32,
    pub split_ms: Vec<i32>,
    pub titles: Vec<String>,
    pub freeze_earned: bool,
}

impl RideRow {
    pub fn is_speedrun(&self) -> bool {
        self.mode == "speedrun"
    }

    pub fn state(&self) -> RideState {
        RideState {
            pips: self.pips.map(i32::from),
            health: self.health.map(i32::from),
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
                r.streak, r.best_streak, r.gates, r.correct_count, r.theta, r.se, r.started_at, r.ended_at,
                r.mode, r.course_seed, r.par_ms, r.target_count, r.cleared_count, r.cleared_at, r.official_ms,
                r.penalty_ms, r.split_ms, r.titles, r.freeze_earned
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
                r.streak, r.best_streak, r.gates, r.correct_count, r.theta, r.se, r.started_at, r.ended_at,
                r.mode, r.course_seed, r.par_ms, r.target_count, r.cleared_count, r.cleared_at, r.official_ms,
                r.penalty_ms, r.split_ms, r.titles, r.freeze_earned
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
                r.streak, r.best_streak, r.gates, r.correct_count, r.theta, r.se, r.started_at, r.ended_at,
                r.mode, r.course_seed, r.par_ms, r.target_count, r.cleared_count, r.cleared_at, r.official_ms,
                r.penalty_ms, r.split_ms, r.titles, r.freeze_earned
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
                  seed AS "seed!", pips, health, score AS "score!", streak AS "streak!",
                  best_streak AS "best_streak!", gates AS "gates!", correct_count AS "correct_count!",
                  theta AS "theta!", se AS "se!", started_at AS "started_at!", ended_at, mode AS "mode!", course_seed,
                  par_ms, target_count AS "target_count!", cleared_count AS "cleared_count!", cleared_at,
                  official_ms AS "official_ms!", penalty_ms AS "penalty_ms!", split_ms AS "split_ms!",
                  titles AS "titles!", freeze_earned AS "freeze_earned!"
           FROM (SELECT r.id, r.bank_id, b.name AS bank_name, r.status, r.end_reason, r.seed, r.pips, r.health,
                        r.score, r.streak, r.best_streak, r.gates, r.correct_count, r.theta, r.se, r.started_at,
                        r.ended_at, r.mode, r.course_seed, r.par_ms, r.target_count, r.cleared_count, r.cleared_at,
                        r.official_ms, r.penalty_ms, r.split_ms, r.titles, r.freeze_earned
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

pub struct NewRide {
    pub user_id: i64,
    pub bank_id: i64,
    pub seed: i64,
    pub mode: &'static str,
    /// Classic only (None in Speedrun).
    pub pips: Option<i16>,
    /// Speedrun only.
    pub course_seed: Option<i32>,
    pub par_ms: Option<i32>,
    pub target_count: i32,
}

pub async fn insert(conn: &mut PgConnection, r: &NewRide) -> AppResult<i64> {
    let id = sqlx::query_scalar!(
        "INSERT INTO rides (user_id, bank_id, seed, pips, health, mode, course_seed, par_ms, target_count)
         VALUES ($1, $2, $3, $4, $4, $5, $6, $7, $8) RETURNING id",
        r.user_id,
        r.bank_id,
        r.seed,
        r.pips,
        r.mode,
        r.course_seed,
        r.par_ms,
        r.target_count
    )
    .fetch_one(&mut *conn)
    .await?;
    Ok(id)
}

/// Item text of banks in seq order (course order, par, words).
pub struct ItemText {
    pub id: i64,
    pub bank_id: i64,
    pub seq: i32,
    pub stem: String,
    pub options: Vec<String>,
}

pub async fn item_texts(db: impl PgExecutor<'_>, bank_ids: &[i64]) -> AppResult<Vec<ItemText>> {
    let rows = sqlx::query_as!(
        ItemText,
        "SELECT id, bank_id, seq, stem, options FROM items WHERE bank_id = ANY($1) ORDER BY bank_id, seq, id",
        bank_ids
    )
    .fetch_all(db)
    .await?;
    Ok(rows)
}

/// A pool entry: the selection view plus what the finish line needs.
pub struct PoolEntry {
    pub item: PoolItem,
    pub seq: i32,
    /// Answered correctly at least once in this ride (cleared).
    pub cleared: bool,
}

/// Selection pool: every item of the bank (seq order) with the last seq it was served at in this ride,
/// whether it was ever correct, and its pending rematch (latest presentation wrong -> rematch_at_seq).
pub async fn pool(conn: &mut PgConnection, bank_id: i64, ride_id: i64) -> AppResult<Vec<PoolEntry>> {
    let rows = sqlx::query!(
        r#"SELECT i.id, i.seq, i.b, s.last_seen AS "last_seen?", s.cleared AS "cleared?",
                  l.rematch_at_seq AS "rematch_at?"
           FROM items i
           LEFT JOIN (SELECT item_id, max(seq) AS last_seen, bool_or(correct) AS cleared
                      FROM presentations WHERE ride_id = $2 GROUP BY item_id) s ON s.item_id = i.id
           LEFT JOIN presentations l ON l.ride_id = $2 AND l.seq = s.last_seen
           WHERE i.bank_id = $1
           ORDER BY i.seq, i.id"#,
        bank_id,
        ride_id
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| PoolEntry {
            item: PoolItem { id: r.id, b: r.b, last_seen: r.last_seen, rematch_at: r.rematch_at },
            seq: r.seq,
            cleared: r.cleared.unwrap_or(false),
        })
        .collect())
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
    pub timeout_ms: i32,
    pub curve: f32,
    pub is_rematch: bool,
}

/// Inserted with served_at = now() (= the previous answer's answered_at in the same tx) and
/// opened_at = served_at + 1 s lead.
pub async fn insert_presentation(conn: &mut PgConnection, p: &NewPresentation) -> AppResult<i64> {
    let id = sqlx::query_scalar!(
        "INSERT INTO presentations (ride_id, item_id, seq, option_order, correct_lane, b_served, speed_limit_kmh,
                                    gate_distance_m, served_at, opened_at, timeout_ms, curve, is_rematch)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, now(), now() + interval '1 second', $9, $10, $11) RETURNING id",
        p.ride_id,
        p.item_id,
        p.seq,
        &p.option_order,
        p.correct_lane,
        p.b_served,
        p.speed_limit_kmh,
        p.gate_distance_m,
        p.timeout_ms,
        p.curve,
        p.is_rematch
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
    pub timeout_ms: i32,
    pub curve: f32,
    pub is_rematch: bool,
    pub paused_ms: Option<i32>,
    pub gate_ms: Option<i32>,
    pub penalty_ms: Option<i32>,
    pub rematch_at_seq: Option<i32>,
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
                p.early_bonus, p.theta_after, p.se_after, p.timeout_ms, p.curve, p.is_rematch, p.paused_ms, p.gate_ms,
                p.penalty_ms, p.rematch_at_seq, i.stem, i.options, i.topic, i.explanation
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
                p.early_bonus, p.theta_after, p.se_after, p.timeout_ms, p.curve, p.is_rematch, p.paused_ms, p.gate_ms,
                p.penalty_ms, p.rematch_at_seq, i.stem, i.options, i.topic, i.explanation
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
                p.early_bonus, p.theta_after, p.se_after, p.timeout_ms, p.curve, p.is_rematch, p.paused_ms, p.gate_ms,
                p.penalty_ms, p.rematch_at_seq, i.stem, i.options, i.topic, i.explanation
         FROM presentations p JOIN items i ON i.id = p.item_id
         WHERE p.ride_id = $1 AND p.answered_at IS NOT NULL
         ORDER BY p.seq",
        ride_id
    )
    .fetch_all(db)
    .await?;
    Ok(rows)
}

/// (b_served, correct) of answered non-rematch gates, for EAP (re-asking right after feedback would
/// inflate θ).
pub async fn history(conn: &mut PgConnection, ride_id: i64) -> AppResult<Vec<(f64, bool)>> {
    let rows = sqlx::query!(
        r#"SELECT b_served, correct AS "correct!" FROM presentations
           WHERE ride_id = $1 AND answered_at IS NOT NULL AND NOT is_rematch ORDER BY seq"#,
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
    pub paused_ms: i32,
    pub gate_ms: i32,
    pub penalty_ms: i32,
    pub rematch_at_seq: Option<i32>,
}

/// ms from the presentation's opened_at to now() (the transaction time = answered_at); negative inside
/// the 1 s lead.
pub async fn since_opened_ms(conn: &mut PgConnection, presentation_id: i64) -> AppResult<i64> {
    let ms = sqlx::query_scalar!(
        r#"SELECT (extract(epoch FROM now() - opened_at) * 1000)::int8 AS "ms!" FROM presentations WHERE id = $1"#,
        presentation_id
    )
    .fetch_one(&mut *conn)
    .await?;
    Ok(ms)
}

/// Record the answer on the open presentation and bump the item's counters. Returns false when the
/// presentation was already answered (cannot happen under the ride lock; defensive).
pub async fn record_answer(conn: &mut PgConnection, item_id: i64, a: &AnswerWrite) -> AppResult<bool> {
    let res = sqlx::query!(
        "UPDATE presentations SET lane = $2, commit_kind = $3, correct = $4, response_ms = $5, points = $6,
                early_bonus = $7, theta_after = $8, se_after = $9, paused_ms = $10, gate_ms = $11, penalty_ms = $12,
                rematch_at_seq = $13, answered_at = now()
         WHERE id = $1 AND answered_at IS NULL",
        a.presentation_id,
        a.lane,
        a.commit,
        a.correct,
        a.response_ms,
        a.points,
        a.early_bonus,
        a.theta_after,
        a.se_after,
        a.paused_ms,
        a.gate_ms,
        a.penalty_ms,
        a.rematch_at_seq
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

/// Ride counters after an answer.
pub struct RideUpdate<'a> {
    pub state: &'a RideState,
    pub theta: f64,
    pub se: f64,
    pub cleared_count: i32,
    /// This answer crossed the finish line (sets cleared_at).
    pub cleared_now: bool,
    pub official_ms: i32,
    pub penalty_ms: i32,
    pub split_ms: &'a [i32],
    pub titles: &'a [String],
    pub freeze_earned: bool,
    /// Ends the ride with this reason (health | finished).
    pub end_reason: Option<&'static str>,
}

/// Persist HUD state, θ, timing and finish state.
pub async fn save_state(conn: &mut PgConnection, ride_id: i64, u: &RideUpdate<'_>) -> AppResult<()> {
    let ended = u.end_reason.is_some();
    sqlx::query!(
        "UPDATE rides SET health = $2, score = $3, streak = $4, best_streak = $5, gates = $6, correct_count = $7,
                theta = $8, se = $9, cleared_count = $10,
                cleared_at = CASE WHEN $11 AND cleared_at IS NULL THEN now() ELSE cleared_at END,
                official_ms = $12, penalty_ms = $13, split_ms = $14, titles = $15, freeze_earned = $16,
                status = CASE WHEN $17 THEN 'ended' ELSE status END,
                end_reason = CASE WHEN $17 THEN $18 ELSE end_reason END,
                ended_at = CASE WHEN $17 THEN greatest(now(), started_at) ELSE ended_at END
         WHERE id = $1",
        ride_id,
        u.state.health.map(|h| h as i16),
        u.state.score,
        u.state.streak,
        u.state.best_streak,
        u.state.gates,
        u.state.correct_count,
        u.theta,
        u.se,
        u.cleared_count,
        u.cleared_now,
        u.official_ms,
        u.penalty_ms,
        u.split_ms,
        u.titles,
        u.freeze_earned,
        ended,
        u.end_reason
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// End an active ride: `finished` once the finish line was crossed (Classic "Finish"), else `quit`.
pub async fn quit(conn: &mut PgConnection, ride_id: i64) -> AppResult<()> {
    sqlx::query!(
        "UPDATE rides SET status = 'ended',
                end_reason = CASE WHEN cleared_at IS NOT NULL THEN 'finished' ELSE 'quit' END,
                ended_at = greatest(now(), started_at)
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
