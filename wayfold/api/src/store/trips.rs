//! Trips, party members (+ interests) and the saved plan (trip_stops). Every trip query is
//! scoped to the owner, so another user's trip is indistinguishable from a missing one (404).

use chrono::{DateTime, NaiveDate, Utc};
use sqlx::{PgConnection, PgExecutor};

use crate::error::AppResult;

#[derive(Debug, Clone)]
pub struct TripRow {
    pub id: i64,
    pub title: String,
    pub start_date: NaiveDate,
    pub days: i16,
    pub daily_budget_cents: i32,
    pub pace: String,
    pub mode: String,
    pub stay_place_id: Option<i64>,
    pub stay_name: Option<String>,
    pub plan_version: i32,
    pub plan_saved_at: Option<DateTime<Utc>>,
    pub conflict_count: Option<i32>,
    pub stop_count: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub async fn get(db: impl PgExecutor<'_>, owner: i64, id: i64) -> AppResult<Option<TripRow>> {
    Ok(sqlx::query_as!(
        TripRow,
        r#"SELECT t.id, t.title, t.start_date, t.days, t.daily_budget_cents, t.pace, t.mode, t.stay_place_id,
                  s.name AS "stay_name?", t.plan_version, t.plan_saved_at, t.conflict_count,
                  (SELECT COUNT(*) FROM trip_stops ts WHERE ts.trip_id = t.id) AS "stop_count!",
                  t.created_at, t.updated_at
           FROM trips t LEFT JOIN places s ON s.id = t.stay_place_id
           WHERE t.id = $1 AND t.owner_id = $2"#,
        id,
        owner
    )
    .fetch_optional(db)
    .await?)
}

pub async fn list(db: impl PgExecutor<'_>, owner: i64) -> AppResult<Vec<TripRow>> {
    Ok(sqlx::query_as!(
        TripRow,
        r#"SELECT t.id, t.title, t.start_date, t.days, t.daily_budget_cents, t.pace, t.mode, t.stay_place_id,
                  s.name AS "stay_name?", t.plan_version, t.plan_saved_at, t.conflict_count,
                  (SELECT COUNT(*) FROM trip_stops ts WHERE ts.trip_id = t.id) AS "stop_count!",
                  t.created_at, t.updated_at
           FROM trips t LEFT JOIN places s ON s.id = t.stay_place_id
           WHERE t.owner_id = $1 ORDER BY t.updated_at DESC, t.id DESC"#,
        owner
    )
    .fetch_all(db)
    .await?)
}

pub struct TripValues<'a> {
    pub title: &'a str,
    pub start_date: NaiveDate,
    pub days: i16,
    pub daily_budget_cents: i32,
    pub pace: &'a str,
    pub mode: &'a str,
    pub stay_place_id: Option<i64>,
}

pub async fn insert(db: impl PgExecutor<'_>, owner: i64, t: &TripValues<'_>) -> AppResult<i64> {
    Ok(sqlx::query_scalar!(
        "INSERT INTO trips (owner_id, title, start_date, days, daily_budget_cents, pace, mode, stay_place_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING id",
        owner,
        t.title,
        t.start_date,
        t.days,
        t.daily_budget_cents,
        t.pace,
        t.mode,
        t.stay_place_id
    )
    .fetch_one(db)
    .await?)
}

/// Update settings; `bump` increments plan_version (days changed).
pub async fn update(db: impl PgExecutor<'_>, id: i64, t: &TripValues<'_>, bump: bool) -> AppResult<()> {
    sqlx::query!(
        "UPDATE trips SET title = $2, start_date = $3, days = $4, daily_budget_cents = $5, pace = $6, mode = $7,
                stay_place_id = $8, plan_version = plan_version + CASE WHEN $9 THEN 1 ELSE 0 END, updated_at = now()
         WHERE id = $1",
        id,
        t.title,
        t.start_date,
        t.days,
        t.daily_budget_cents,
        t.pace,
        t.mode,
        t.stay_place_id,
        bump
    )
    .execute(db)
    .await?;
    Ok(())
}

pub async fn delete(db: impl PgExecutor<'_>, owner: i64, id: i64) -> AppResult<bool> {
    let n = sqlx::query!("DELETE FROM trips WHERE id = $1 AND owner_id = $2", id, owner)
        .execute(db)
        .await?
        .rows_affected();
    Ok(n > 0)
}

pub async fn touch(db: impl PgExecutor<'_>, id: i64) -> AppResult<()> {
    sqlx::query!("UPDATE trips SET updated_at = now() WHERE id = $1", id).execute(db).await?;
    Ok(())
}

pub async fn set_conflict_count(db: impl PgExecutor<'_>, id: i64, n: i32) -> AppResult<()> {
    sqlx::query!("UPDATE trips SET conflict_count = $2 WHERE id = $1", id, n).execute(db).await?;
    Ok(())
}

// ------------------------------------------------------------------ members

#[derive(Debug, Clone)]
pub struct MemberRow {
    pub id: i64,
    pub trip_id: i64,
    pub name: String,
    pub color_index: i16,
    pub earliest_start_min: i16,
    pub max_walk_m: i32,
}

pub struct InterestRow {
    pub member_id: i64,
    pub tag: String,
    pub weight: i16,
}

pub async fn members(db: impl PgExecutor<'_>, trip_ids: &[i64]) -> AppResult<Vec<MemberRow>> {
    Ok(sqlx::query_as!(
        MemberRow,
        "SELECT id, trip_id, name, color_index, earliest_start_min, max_walk_m FROM trip_members
         WHERE trip_id = ANY($1) ORDER BY trip_id, id",
        trip_ids
    )
    .fetch_all(db)
    .await?)
}

pub async fn interests(db: impl PgExecutor<'_>, member_ids: &[i64]) -> AppResult<Vec<InterestRow>> {
    Ok(sqlx::query_as!(
        InterestRow,
        "SELECT member_id, tag, weight FROM member_interests WHERE member_id = ANY($1) ORDER BY member_id, tag",
        member_ids
    )
    .fetch_all(db)
    .await?)
}

pub struct MemberValues<'a> {
    pub name: &'a str,
    pub color_index: i16,
    pub earliest_start_min: i16,
    pub max_walk_m: i32,
}

pub async fn insert_member(db: impl PgExecutor<'_>, trip_id: i64, m: &MemberValues<'_>) -> AppResult<i64> {
    Ok(sqlx::query_scalar!(
        "INSERT INTO trip_members (trip_id, name, color_index, earliest_start_min, max_walk_m)
         VALUES ($1, $2, $3, $4, $5) RETURNING id",
        trip_id,
        m.name,
        m.color_index,
        m.earliest_start_min,
        m.max_walk_m
    )
    .fetch_one(db)
    .await?)
}

pub async fn update_member(db: impl PgExecutor<'_>, id: i64, m: &MemberValues<'_>) -> AppResult<()> {
    sqlx::query!(
        "UPDATE trip_members SET name = $2, color_index = $3, earliest_start_min = $4, max_walk_m = $5 WHERE id = $1",
        id,
        m.name,
        m.color_index,
        m.earliest_start_min,
        m.max_walk_m
    )
    .execute(db)
    .await?;
    Ok(())
}

pub async fn delete_member(db: impl PgExecutor<'_>, trip_id: i64, id: i64) -> AppResult<bool> {
    let n = sqlx::query!("DELETE FROM trip_members WHERE id = $1 AND trip_id = $2", id, trip_id)
        .execute(db)
        .await?
        .rows_affected();
    Ok(n > 0)
}

/// Merge interest weights for one member in two set-based statements: upsert 1..3, delete 0.
pub async fn merge_interests(db: &mut PgConnection, member_id: i64, tags: &[String], weights: &[i16]) -> AppResult<()> {
    let (mut up_t, mut up_w, mut del) = (vec![], vec![], vec![]);
    for (t, w) in tags.iter().zip(weights) {
        if *w == 0 {
            del.push(t.clone());
        } else {
            up_t.push(t.clone());
            up_w.push(*w);
        }
    }
    sqlx::query!("DELETE FROM member_interests WHERE member_id = $1 AND tag = ANY($2)", member_id, &del)
        .execute(&mut *db)
        .await?;
    sqlx::query!(
        "INSERT INTO member_interests (member_id, tag, weight)
         SELECT $1, * FROM UNNEST($2::text[], $3::int2[])
         ON CONFLICT (member_id, tag) DO UPDATE SET weight = EXCLUDED.weight",
        member_id,
        &up_t,
        &up_w
    )
    .execute(&mut *db)
    .await?;
    Ok(())
}

// ------------------------------------------------------------------ saved plan

pub struct StopRow {
    pub day_index: i16,
    pub place_id: i64,
    pub pinned_start_min: Option<i16>,
}

pub async fn stops(db: impl PgExecutor<'_>, trip_id: i64) -> AppResult<Vec<StopRow>> {
    Ok(sqlx::query_as!(
        StopRow,
        "SELECT day_index, place_id, pinned_start_min FROM trip_stops WHERE trip_id = $1 ORDER BY day_index, position",
        trip_id
    )
    .fetch_all(db)
    .await?)
}

/// Optimistic version bump: Some(new version) when `expected` matched.
pub async fn bump_plan_version(db: impl PgExecutor<'_>, trip_id: i64, expected: i32) -> AppResult<Option<i32>> {
    Ok(sqlx::query_scalar!(
        "UPDATE trips SET plan_version = plan_version + 1, plan_saved_at = now(), updated_at = now()
         WHERE id = $1 AND plan_version = $2 RETURNING plan_version",
        trip_id,
        expected
    )
    .fetch_optional(db)
    .await?)
}

/// Replace all saved stops: one DELETE plus one UNNEST insert.
pub async fn replace_stops(
    db: &mut PgConnection,
    trip_id: i64,
    day: &[i16],
    pos: &[i16],
    place: &[i64],
    pinned: &[Option<i16>],
) -> AppResult<()> {
    sqlx::query!("DELETE FROM trip_stops WHERE trip_id = $1", trip_id).execute(&mut *db).await?;
    sqlx::query!(
        "INSERT INTO trip_stops (trip_id, day_index, position, place_id, pinned_start_min)
         SELECT $1, * FROM UNNEST($2::int2[], $3::int2[], $4::int8[], $5::int2[])",
        trip_id,
        day,
        pos,
        place,
        pinned as &[Option<i16>]
    )
    .execute(&mut *db)
    .await?;
    Ok(())
}

pub async fn drop_stops_from_day(db: impl PgExecutor<'_>, trip_id: i64, days: i16) -> AppResult<()> {
    sqlx::query!("DELETE FROM trip_stops WHERE trip_id = $1 AND day_index >= $2", trip_id, days)
        .execute(db)
        .await?;
    Ok(())
}
