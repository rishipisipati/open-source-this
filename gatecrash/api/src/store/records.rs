//! v2 records: finished Speedrun runs (records, PB, ghost, trophies; all on `rides_records_idx`),
//! item fluency (PK upsert in the answer tx) and the per-player streak row.

use chrono::{DateTime, NaiveDate, Utc};
use sqlx::{PgConnection, PgExecutor};
use std::collections::HashMap;

use crate::domain::fluency::{Fluency, Level};
use crate::domain::streak::Streak;
use crate::error::AppResult;

// ------------------------------------------------------------------ finished runs

/// A finished Speedrun ride (the only thing records read).
#[derive(Debug, Clone)]
pub struct RunRow {
    pub id: i64,
    pub bank_id: i64,
    pub course_seed: i32,
    pub official_ms: i32,
    pub split_ms: Vec<i32>,
    pub titles: Vec<String>,
    pub ended_at: DateTime<Utc>,
}

/// Finished runs of a user, optionally one bank / one course, oldest first (attempt order).
pub async fn finished_runs(
    db: impl PgExecutor<'_>,
    user_id: i64,
    bank_id: Option<i64>,
    seed: Option<i32>,
) -> AppResult<Vec<RunRow>> {
    let rows = sqlx::query_as!(
        RunRow,
        r#"SELECT id, bank_id, course_seed AS "course_seed!", official_ms, split_ms, titles,
                  ended_at AS "ended_at!"
           FROM rides
           WHERE user_id = $1 AND mode = 'speedrun' AND end_reason = 'finished'
             AND ($2::int8 IS NULL OR bank_id = $2) AND ($3::int4 IS NULL OR course_seed = $3)
           ORDER BY ended_at, id"#,
        user_id,
        bank_id,
        seed
    )
    .fetch_all(db)
    .await?;
    Ok(rows)
}

/// (seq, gate_ms + penalty_ms, correct) of a ride's answered gates in order (ghost timeline).
pub async fn gate_times(db: impl PgExecutor<'_>, ride_id: i64) -> AppResult<Vec<(i32, i32, bool)>> {
    let rows = sqlx::query!(
        r#"SELECT seq, (gate_ms + penalty_ms) AS "t!", correct AS "correct!"
           FROM presentations WHERE ride_id = $1 AND answered_at IS NOT NULL ORDER BY seq"#,
        ride_id
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.seq, r.t, r.correct)).collect())
}

/// (boost?, gate_ms) of a ride's answered gates (blitz title).
pub async fn commits(conn: &mut PgConnection, ride_id: i64) -> AppResult<Vec<(bool, i32)>> {
    let rows = sqlx::query!(
        r#"SELECT commit_kind = 'boost' AS "boost!", gate_ms AS "gate_ms!"
           FROM presentations WHERE ride_id = $1 AND answered_at IS NOT NULL ORDER BY seq"#,
        ride_id
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().map(|r| (r.boost, r.gate_ms)).collect())
}

// ------------------------------------------------------------------ fluency

pub async fn fluency(conn: &mut PgConnection, item_id: i64, user_id: i64) -> AppResult<Option<Fluency>> {
    let r = sqlx::query_as!(
        Fluency,
        "SELECT learned_at, fast_rides, last_fast_ride_id, fluent_at, locked_at
         FROM item_fluency WHERE item_id = $1 AND user_id = $2",
        item_id,
        user_id
    )
    .fetch_optional(&mut *conn)
    .await?;
    Ok(r)
}

pub async fn upsert_fluency(conn: &mut PgConnection, item_id: i64, user_id: i64, f: &Fluency) -> AppResult<()> {
    sqlx::query!(
        "INSERT INTO item_fluency (item_id, user_id, bank_id, learned_at, fast_rides, last_fast_ride_id, fluent_at,
                                   locked_at)
         SELECT $1, $2, i.bank_id, $3, $4, $5, $6, $7 FROM items i WHERE i.id = $1
         ON CONFLICT (item_id, user_id) DO UPDATE SET
             fast_rides = EXCLUDED.fast_rides, last_fast_ride_id = EXCLUDED.last_fast_ride_id,
             fluent_at = EXCLUDED.fluent_at, locked_at = EXCLUDED.locked_at, updated_at = now()",
        item_id,
        user_id,
        f.learned_at,
        f.fast_rides,
        f.last_fast_ride_id,
        f.fluent_at,
        f.locked_at
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Per bank: (learned, fluent, locked) item counts for a user.
pub async fn fluency_counts(db: impl PgExecutor<'_>, user_id: i64, bank_ids: &[i64]) -> AppResult<HashMap<i64, [i64; 3]>> {
    let rows = sqlx::query!(
        r#"SELECT bank_id,
                  count(*) FILTER (WHERE fluent_at IS NULL) AS "learned!",
                  count(*) FILTER (WHERE fluent_at IS NOT NULL AND locked_at IS NULL) AS "fluent!",
                  count(*) FILTER (WHERE locked_at IS NOT NULL) AS "locked!"
           FROM item_fluency WHERE user_id = $1 AND bank_id = ANY($2) GROUP BY bank_id"#,
        user_id,
        bank_ids
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.bank_id, [r.learned, r.fluent, r.locked])).collect())
}

/// Level per item of a bank (items without a row are New).
pub async fn item_levels(db: impl PgExecutor<'_>, user_id: i64, bank_id: i64) -> AppResult<HashMap<i64, Level>> {
    let rows = sqlx::query!(
        "SELECT item_id, fluent_at IS NOT NULL AS fluent, locked_at IS NOT NULL AS locked
         FROM item_fluency WHERE user_id = $1 AND bank_id = $2",
        user_id,
        bank_id
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            let l = match (r.locked, r.fluent) {
                (Some(true), _) => Level::Locked,
                (_, Some(true)) => Level::Fluent,
                _ => Level::Learned,
            };
            (r.item_id, l)
        })
        .collect())
}

/// Items that became Fluent during a ride (the fast answer that made them fluent was in this ride).
pub async fn newly_fluent(db: impl PgExecutor<'_>, user_id: i64, ride_id: i64) -> AppResult<i64> {
    let n = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM item_fluency
           WHERE user_id = $1 AND last_fast_ride_id = $2 AND fluent_at IS NOT NULL"#,
        user_id,
        ride_id
    )
    .fetch_one(db)
    .await?;
    Ok(n)
}

/// Banks of a user with the most Learned-not-Fluent items: (bank_id, name, count), best first.
pub async fn learned_not_fluent(db: impl PgExecutor<'_>, user_id: i64) -> AppResult<Option<(i64, String, i64)>> {
    let r = sqlx::query!(
        r#"SELECT f.bank_id, b.name, count(*) AS "n!"
           FROM item_fluency f JOIN banks b ON b.id = f.bank_id
           WHERE f.user_id = $1 AND f.fluent_at IS NULL
           GROUP BY f.bank_id, b.name ORDER BY count(*) DESC, f.bank_id LIMIT 1"#,
        user_id
    )
    .fetch_optional(db)
    .await?;
    Ok(r.map(|r| (r.bank_id, r.name, r.n)))
}

// ------------------------------------------------------------------ streak + tz

/// Valid IANA zone name (Postgres' tz database: DST-safe, same source as the local-day math).
pub async fn tz_exists(db: impl PgExecutor<'_>, tz: &str) -> AppResult<bool> {
    let ok = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM pg_timezone_names WHERE name = $1) AS "ok!""#,
        tz
    )
    .fetch_one(db)
    .await?;
    Ok(ok)
}

/// Store the client's tz (POST /rides).
pub async fn set_tz(conn: &mut PgConnection, user_id: i64, tz: &str) -> AppResult<()> {
    sqlx::query!(
        "INSERT INTO player_streaks (user_id, tz) VALUES ($1, $2)
         ON CONFLICT (user_id) DO UPDATE SET tz = EXCLUDED.tz, updated_at = now()",
        user_id,
        tz
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

pub struct StreakRow {
    pub streak: Streak,
    pub tz: String,
    /// Local date in `tz` (or the override) at the transaction time.
    pub today: NaiveDate,
}

/// Lock (creating if missing) the user's streak row; today in the stored tz.
pub async fn lock_streak(conn: &mut PgConnection, user_id: i64) -> AppResult<StreakRow> {
    sqlx::query!("INSERT INTO player_streaks (user_id) VALUES ($1) ON CONFLICT (user_id) DO NOTHING", user_id)
        .execute(&mut *conn)
        .await?;
    let r = sqlx::query!(
        r#"SELECT current_days, best_days, freezes, last_day, tz, (now() AT TIME ZONE tz)::date AS "today!"
           FROM player_streaks WHERE user_id = $1 FOR UPDATE"#,
        user_id
    )
    .fetch_one(&mut *conn)
    .await?;
    Ok(StreakRow {
        streak: Streak { current: r.current_days, best: r.best_days, freezes: r.freezes, last_day: r.last_day },
        tz: r.tz,
        today: r.today,
    })
}

pub async fn save_streak(conn: &mut PgConnection, user_id: i64, s: &Streak) -> AppResult<()> {
    sqlx::query!(
        "UPDATE player_streaks SET current_days = $2, best_days = $3, freezes = $4, last_day = $5, updated_at = now()
         WHERE user_id = $1",
        user_id,
        s.current,
        s.best,
        s.freezes,
        s.last_day
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Read-only streak for the garage; `tz` overrides the stored zone for "today" (validated by the caller).
pub async fn read_streak(db: impl PgExecutor<'_>, user_id: i64, tz: Option<&str>) -> AppResult<StreakRow> {
    let r = sqlx::query!(
        r#"SELECT s.current_days AS "current_days?", s.best_days AS "best_days?", s.freezes AS "freezes?",
                  s.last_day, z.tz AS "tz!", (now() AT TIME ZONE z.tz)::date AS "today!"
           FROM (SELECT 1) one
           LEFT JOIN player_streaks s ON s.user_id = $1
           CROSS JOIN LATERAL (SELECT COALESCE($2::text, s.tz, 'UTC') AS tz) z"#,
        user_id,
        tz
    )
    .fetch_one(db)
    .await?;
    Ok(StreakRow {
        streak: Streak {
            current: r.current_days.unwrap_or(0),
            best: r.best_days.unwrap_or(0),
            freezes: r.freezes.unwrap_or(0),
            last_day: r.last_day,
        },
        tz: r.tz,
        today: r.today,
    })
}
