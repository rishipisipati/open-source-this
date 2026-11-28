//! Banks and items: list/detail aggregates, import (UNNEST bulk insert), items table, recalibration IO.

use chrono::{DateTime, Utc};
use sqlx::{PgConnection, PgExecutor};

use crate::domain::import::ValidRow;
use crate::error::AppResult;

#[derive(Debug, Clone)]
pub struct BankRow {
    pub id: i64,
    pub name: String,
    pub created_at: DateTime<Utc>,
    pub last_calibrated_at: Option<DateTime<Utc>>,
    pub item_count: i64,
    pub calibrated_count: i64,
    pub response_count: i64,
    pub ride_count: i64,
    pub best_theta: Option<f64>,
    pub best_score: Option<i32>,
    pub last_ride_at: Option<DateTime<Utc>>,
    pub last_theta: Option<f64>,
    pub last_se: Option<f64>,
}

/// Banks of a user (all, or one by id) with item and finished-ride aggregates, ordered by name.
pub async fn rows(db: impl PgExecutor<'_>, user_id: i64, bank_id: Option<i64>) -> AppResult<Vec<BankRow>> {
    let rows = sqlx::query_as!(
        BankRow,
        r#"SELECT b.id, b.name, b.created_at, b.last_calibrated_at,
                  it.item_count AS "item_count!", it.calibrated_count AS "calibrated_count!",
                  it.response_count AS "response_count!",
                  rs.ride_count AS "ride_count!", rs.best_theta AS "best_theta?", rs.best_score AS "best_score?",
                  rs.last_ride_at AS "last_ride_at?",
                  l.theta AS "last_theta?", l.se AS "last_se?"
           FROM banks b
           CROSS JOIN LATERAL (
               SELECT count(*) AS item_count, count(*) FILTER (WHERE calibrated) AS calibrated_count,
                      coalesce(sum(n_responses), 0)::int8 AS response_count
               FROM items WHERE bank_id = b.id) it
           CROSS JOIN LATERAL (
               SELECT count(*) AS ride_count, max(theta) AS best_theta, max(score) AS best_score,
                      max(ended_at) AS last_ride_at
               FROM rides WHERE bank_id = b.id AND status = 'ended' AND gates >= 1) rs
           LEFT JOIN LATERAL (
               SELECT theta, se FROM rides
               WHERE bank_id = b.id AND status = 'ended' AND gates >= 1
               ORDER BY ended_at DESC, id DESC LIMIT 1) l ON true
           WHERE b.user_id = $1 AND ($2::int8 IS NULL OR b.id = $2)
           ORDER BY lower(b.name), b.id"#,
        user_id,
        bank_id
    )
    .fetch_all(db)
    .await?;
    Ok(rows)
}

/// (bank_id, topic, count) for the given banks.
pub async fn topic_counts(db: impl PgExecutor<'_>, bank_ids: &[i64]) -> AppResult<Vec<(i64, String, i64)>> {
    let rows = sqlx::query!(
        r#"SELECT bank_id, topic AS "topic!", count(*) AS "count!"
           FROM items WHERE bank_id = ANY($1) AND topic IS NOT NULL
           GROUP BY bank_id, topic"#,
        bank_ids
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.bank_id, r.topic, r.count)).collect())
}

/// Bank name when it exists and belongs to the user.
pub async fn owned_name(db: impl PgExecutor<'_>, user_id: i64, bank_id: i64) -> AppResult<Option<String>> {
    let name = sqlx::query_scalar!("SELECT name FROM banks WHERE id = $1 AND user_id = $2", bank_id, user_id)
        .fetch_optional(db)
        .await?;
    Ok(name)
}

/// Lock the bank row (recalibration vs. concurrent answers/imports).
pub async fn lock_owned(conn: &mut PgConnection, user_id: i64, bank_id: i64) -> AppResult<bool> {
    let id = sqlx::query_scalar!("SELECT id FROM banks WHERE id = $1 AND user_id = $2 FOR UPDATE", bank_id, user_id)
        .fetch_optional(&mut *conn)
        .await?;
    Ok(id.is_some())
}

pub async fn insert(conn: &mut PgConnection, user_id: i64, name: &str) -> AppResult<i64> {
    let id = sqlx::query_scalar!("INSERT INTO banks (user_id, name) VALUES ($1, $2) RETURNING id", user_id, name)
        .fetch_one(&mut *conn)
        .await?;
    Ok(id)
}

/// Insert all rows of an import in one round trip (UNNEST); `seq` = row number.
pub async fn insert_items(conn: &mut PgConnection, bank_id: i64, rows: &[ValidRow]) -> AppResult<u64> {
    let seq: Vec<i32> = rows.iter().map(|r| r.row as i32).collect();
    let stem: Vec<String> = rows.iter().map(|r| r.stem.clone()).collect();
    let opt = |k: usize| -> Vec<String> { rows.iter().map(|r| r.options[k].clone()).collect() };
    let (a, b, c, d) = (opt(0), opt(1), opt(2), opt(3));
    let correct: Vec<i16> = rows.iter().map(|r| r.correct).collect();
    let topic: Vec<Option<String>> = rows.iter().map(|r| r.topic.clone()).collect();
    let explanation: Vec<Option<String>> = rows.iter().map(|r| r.explanation.clone()).collect();
    let prior: Vec<f64> = rows.iter().map(|r| r.difficulty).collect();
    let res = sqlx::query!(
        r#"INSERT INTO items (bank_id, seq, stem, options, correct, topic, explanation, prior_b, b)
           SELECT $1, u.seq, u.stem, ARRAY[u.a, u.b, u.c, u.d], u.correct, u.topic, u.explanation, u.prior, u.prior
           FROM UNNEST($2::int4[], $3::text[], $4::text[], $5::text[], $6::text[], $7::text[], $8::int2[],
                       $9::text[], $10::text[], $11::float8[])
                AS u(seq, stem, a, b, c, d, correct, topic, explanation, prior)"#,
        bank_id,
        &seq,
        &stem,
        &a,
        &b,
        &c,
        &d,
        &correct,
        &topic as &[Option<String>],
        &explanation as &[Option<String>],
        &prior
    )
    .execute(&mut *conn)
    .await?;
    Ok(res.rows_affected())
}

pub async fn delete(db: impl PgExecutor<'_>, user_id: i64, bank_id: i64) -> AppResult<bool> {
    let res = sqlx::query!("DELETE FROM banks WHERE id = $1 AND user_id = $2", bank_id, user_id)
        .execute(db)
        .await?;
    Ok(res.rows_affected() == 1)
}

#[derive(Debug, Clone)]
pub struct ItemRow {
    pub id: i64,
    pub seq: i32,
    pub topic: Option<String>,
    pub stem: String,
    pub b: f64,
    pub prior_b: f64,
    pub calibrated: bool,
    pub n_responses: i32,
    pub n_correct: i32,
}

/// All items of a bank (<= 2,000) for the items table; sorting and paging happen in memory.
pub async fn items(db: impl PgExecutor<'_>, bank_id: i64) -> AppResult<Vec<ItemRow>> {
    let rows = sqlx::query_as!(
        ItemRow,
        "SELECT id, seq, topic, stem, b, prior_b, calibrated, n_responses, n_correct
         FROM items WHERE bank_id = $1 ORDER BY seq",
        bank_id
    )
    .fetch_all(db)
    .await?;
    Ok(rows)
}

pub struct CalItem {
    pub id: i64,
    pub prior_b: f64,
    pub b: f64,
}

pub async fn calibration_items(conn: &mut PgConnection, bank_id: i64) -> AppResult<Vec<CalItem>> {
    let rows = sqlx::query_as!(CalItem, "SELECT id, prior_b, b FROM items WHERE bank_id = $1 ORDER BY id", bank_id)
        .fetch_all(&mut *conn)
        .await?;
    Ok(rows)
}

/// (ride_id, item_id, correct) for every answered gate of the bank's rides.
pub async fn calibration_responses(conn: &mut PgConnection, bank_id: i64) -> AppResult<Vec<(i64, i64, bool)>> {
    let rows = sqlx::query!(
        r#"SELECT p.ride_id, p.item_id, p.correct AS "correct!"
           FROM presentations p JOIN rides r ON r.id = p.ride_id
           WHERE r.bank_id = $1 AND p.answered_at IS NOT NULL"#,
        bank_id
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().map(|r| (r.ride_id, r.item_id, r.correct)).collect())
}

/// Write new b + calibrated flags in one statement and stamp the bank.
pub async fn save_calibration(
    conn: &mut PgConnection,
    bank_id: i64,
    ids: &[i64],
    b: &[f64],
    calibrated: &[bool],
) -> AppResult<DateTime<Utc>> {
    sqlx::query!(
        "UPDATE items i SET b = u.b, calibrated = u.c
         FROM UNNEST($1::int8[], $2::float8[], $3::bool[]) AS u(id, b, c)
         WHERE i.id = u.id AND i.bank_id = $4",
        ids,
        b,
        calibrated,
        bank_id
    )
    .execute(&mut *conn)
    .await?;
    let at = sqlx::query_scalar!(
        r#"UPDATE banks SET last_calibrated_at = now() WHERE id = $1 RETURNING last_calibrated_at AS "at!""#,
        bank_id
    )
    .fetch_one(&mut *conn)
    .await?;
    Ok(at)
}
