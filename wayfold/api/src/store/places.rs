//! Catalog: places + weekly hours. Hours are loaded set-based by id list (no N+1).

use chrono::{DateTime, Utc};
use sqlx::{PgConnection, PgExecutor};
use std::collections::HashMap;

use crate::error::AppResult;

#[derive(Debug, Clone)]
pub struct PlaceRow {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub district_id: i64,
    pub district_name: String,
    pub lat: f64,
    pub lon: f64,
    pub tags: Vec<String>,
    pub price_level: i16,
    pub typical_cost_cents: i32,
    pub duration_min: i16,
    pub rating_tenths: i16,
    pub updated_at: DateTime<Utc>,
}

/// Hours per place: 7 weekdays (Monday first) of sorted (open, close).
pub type Week = [Vec<(i32, i32)>; 7];

/// Filters shared by GET /places and GET /trips/{id}/rank.
#[derive(Debug, Default, Clone)]
pub struct Filter {
    pub q: Option<String>,
    pub kinds: Vec<String>,
    pub district_id: Option<i64>,
    pub tags: Vec<String>,
    pub max_price: Option<i16>,
}

/// LIKE pattern for a case-insensitive substring match (wildcards in input are literal).
fn like(q: &Option<String>) -> Option<String> {
    q.as_ref().map(|s| format!("%{}%", s.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")))
}

/// One page of filtered places plus the total before paging. `sort` is validated by the caller.
pub async fn list(db: &mut PgConnection, f: &Filter, sort: &str, limit: i64, offset: i64) -> AppResult<(Vec<PlaceRow>, i64)> {
    let pat = like(&f.q);
    let rows = sqlx::query_as!(
        PlaceRow,
        r#"SELECT p.id, p.name, p.kind, p.district_id, d.name AS district_name, p.lat, p.lon, p.tags,
                  p.price_level, p.typical_cost_cents, p.duration_min, p.rating_tenths, p.updated_at
           FROM places p JOIN districts d ON d.id = p.district_id
           WHERE ($1::text IS NULL OR p.name ILIKE $1)
             AND (cardinality($2::text[]) = 0 OR p.kind = ANY($2))
             AND ($3::int8 IS NULL OR p.district_id = $3)
             AND (cardinality($4::text[]) = 0 OR p.tags && $4)
             AND ($5::int2 IS NULL OR p.price_level <= $5)
           ORDER BY
             CASE WHEN $6 = 'name' THEN lower(p.name) END ASC,
             CASE WHEN $6 = '-name' THEN lower(p.name) END DESC,
             CASE WHEN $6 = 'kind' THEN p.kind END ASC,
             CASE WHEN $6 = '-kind' THEN p.kind END DESC,
             CASE WHEN $6 = 'district' THEN lower(d.name) END ASC,
             CASE WHEN $6 = '-district' THEN lower(d.name) END DESC,
             CASE WHEN $6 = 'price' THEN p.price_level END ASC,
             CASE WHEN $6 = '-price' THEN p.price_level END DESC,
             CASE WHEN $6 = 'rating' THEN p.rating_tenths END ASC,
             CASE WHEN $6 = '-rating' THEN p.rating_tenths END DESC,
             CASE WHEN $6 = 'duration' THEN p.duration_min END ASC,
             CASE WHEN $6 = '-duration' THEN p.duration_min END DESC,
             CASE WHEN $6 = 'updated' THEN p.updated_at END ASC,
             CASE WHEN $6 = '-updated' THEN p.updated_at END DESC,
             lower(p.name), p.id
           LIMIT $7 OFFSET $8"#,
        pat,
        &f.kinds,
        f.district_id,
        &f.tags,
        f.max_price,
        sort,
        limit,
        offset
    )
    .fetch_all(&mut *db)
    .await?;
    let total = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "n!" FROM places p
           WHERE ($1::text IS NULL OR p.name ILIKE $1)
             AND (cardinality($2::text[]) = 0 OR p.kind = ANY($2))
             AND ($3::int8 IS NULL OR p.district_id = $3)
             AND (cardinality($4::text[]) = 0 OR p.tags && $4)
             AND ($5::int2 IS NULL OR p.price_level <= $5)"#,
        like(&f.q),
        &f.kinds,
        f.district_id,
        &f.tags,
        f.max_price
    )
    .fetch_one(&mut *db)
    .await?;
    Ok((rows, total))
}

pub async fn by_ids(db: impl PgExecutor<'_>, ids: &[i64]) -> AppResult<Vec<PlaceRow>> {
    Ok(sqlx::query_as!(
        PlaceRow,
        r#"SELECT p.id, p.name, p.kind, p.district_id, d.name AS district_name, p.lat, p.lon, p.tags,
                  p.price_level, p.typical_cost_cents, p.duration_min, p.rating_tenths, p.updated_at
           FROM places p JOIN districts d ON d.id = p.district_id
           WHERE p.id = ANY($1) ORDER BY p.id"#,
        ids
    )
    .fetch_all(db)
    .await?)
}

pub async fn hours(db: impl PgExecutor<'_>, ids: &[i64]) -> AppResult<HashMap<i64, Week>> {
    let rows = sqlx::query!(
        "SELECT place_id, weekday, open_min, close_min FROM place_hours WHERE place_id = ANY($1)
         ORDER BY place_id, weekday, seq",
        ids
    )
    .fetch_all(db)
    .await?;
    let mut out: HashMap<i64, Week> = HashMap::new();
    for r in rows {
        let w = out.entry(r.place_id).or_default();
        if let Some(day) = w.get_mut(r.weekday as usize) {
            day.push((i32::from(r.open_min), i32::from(r.close_min)));
        }
    }
    Ok(out)
}

pub struct NewPlace<'a> {
    pub name: &'a str,
    pub kind: &'a str,
    pub district_id: i64,
    pub lat: f64,
    pub lon: f64,
    pub tags: &'a [String],
    pub price_level: i16,
    pub typical_cost_cents: i32,
    pub duration_min: i16,
    pub rating_tenths: i16,
}

pub async fn insert(db: impl PgExecutor<'_>, p: &NewPlace<'_>) -> AppResult<i64> {
    Ok(sqlx::query_scalar!(
        "INSERT INTO places (name, kind, district_id, lat, lon, tags, price_level, typical_cost_cents, duration_min, rating_tenths)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) RETURNING id",
        p.name,
        p.kind,
        p.district_id,
        p.lat,
        p.lon,
        p.tags,
        p.price_level,
        p.typical_cost_cents,
        p.duration_min,
        p.rating_tenths
    )
    .fetch_one(db)
    .await?)
}

pub async fn update(db: impl PgExecutor<'_>, id: i64, p: &NewPlace<'_>) -> AppResult<()> {
    sqlx::query!(
        "UPDATE places SET name = $2, kind = $3, district_id = $4, lat = $5, lon = $6, tags = $7, price_level = $8,
                typical_cost_cents = $9, duration_min = $10, rating_tenths = $11, updated_at = now()
         WHERE id = $1",
        id,
        p.name,
        p.kind,
        p.district_id,
        p.lat,
        p.lon,
        p.tags,
        p.price_level,
        p.typical_cost_cents,
        p.duration_min,
        p.rating_tenths
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Replace a place's whole week in two statements (delete + one UNNEST insert).
pub async fn replace_hours(db: &mut PgConnection, place_id: i64, week: &Week) -> AppResult<()> {
    sqlx::query!("DELETE FROM place_hours WHERE place_id = $1", place_id).execute(&mut *db).await?;
    insert_hours(db, &[(place_id, week)]).await
}

/// Bulk insert hours for many places with one UNNEST statement.
pub async fn insert_hours(db: &mut PgConnection, weeks: &[(i64, &Week)]) -> AppResult<()> {
    let (mut pid, mut wd, mut seq, mut open, mut close) = (vec![], vec![], vec![], vec![], vec![]);
    for (id, week) in weeks {
        for (d, ranges) in week.iter().enumerate() {
            for (s, (o, c)) in ranges.iter().enumerate() {
                pid.push(*id);
                wd.push(d as i16);
                seq.push(s as i16);
                open.push(*o as i16);
                close.push(*c as i16);
            }
        }
    }
    if pid.is_empty() {
        return Ok(());
    }
    sqlx::query!(
        "INSERT INTO place_hours (place_id, weekday, seq, open_min, close_min)
         SELECT * FROM UNNEST($1::int8[], $2::int2[], $3::int2[], $4::int2[], $5::int2[])",
        &pid,
        &wd,
        &seq,
        &open,
        &close
    )
    .execute(&mut *db)
    .await?;
    Ok(())
}

/// Kind changed to `stay`: drop it from saved plans (bumping their versions).
/// Kind changed away from `stay`: unset it as a trip stay.
pub async fn on_kind_change(db: &mut PgConnection, id: i64, now_stay: bool) -> AppResult<()> {
    if now_stay {
        remove_from_plans(db, id).await?;
    } else {
        sqlx::query!("UPDATE trips SET stay_place_id = NULL, updated_at = now() WHERE stay_place_id = $1", id)
            .execute(&mut *db)
            .await?;
    }
    Ok(())
}

/// Bump plan_version of every trip whose saved plan uses the place, then remove those stops.
pub async fn remove_from_plans(db: &mut PgConnection, id: i64) -> AppResult<()> {
    sqlx::query!(
        "UPDATE trips SET plan_version = plan_version + 1, updated_at = now()
         WHERE id IN (SELECT trip_id FROM trip_stops WHERE place_id = $1)",
        id
    )
    .execute(&mut *db)
    .await?;
    sqlx::query!("DELETE FROM trip_stops WHERE place_id = $1", id).execute(&mut *db).await?;
    Ok(())
}

/// Delete a place: plans using it get a new version; trips using it as stay get NULL (FK).
pub async fn delete(db: &mut PgConnection, id: i64) -> AppResult<bool> {
    remove_from_plans(db, id).await?;
    let n = sqlx::query!("DELETE FROM places WHERE id = $1", id).execute(&mut *db).await?.rows_affected();
    Ok(n > 0)
}
