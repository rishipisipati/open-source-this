//! Demo seed (SEED_DEMO=true): the demo admin from env, then `seed_demo` for domain data.
//! Runs in one transaction under an advisory lock, so several API tasks starting together are safe.

use sqlx::{PgConnection, PgPool};

use crate::config::Config;
use crate::error::{AppError, AppResult};
use crate::http::auth::hash_new_password;
use crate::domain::geo;
use crate::http::plan as plan_http;
use crate::seed_data::{self, TripSeed, COAST, DISTRICTS, PARKS, PLACES, ROADS, TRIPS, WATER_LABEL};
use crate::store::{places, trips, users};
use std::collections::HashMap;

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

/// Deterministic sample point inside `poly`, at least `margin` metres from its edges (best effort).
fn sample_in(poly: &[[i64; 2]], key: u64, margin: f64) -> (f64, f64) {
    let (min_x, max_x) = (poly.iter().map(|p| p[0]).min().unwrap_or(0), poly.iter().map(|p| p[0]).max().unwrap_or(0));
    let (min_y, max_y) = (poly.iter().map(|p| p[1]).min().unwrap_or(0), poly.iter().map(|p| p[1]).max().unwrap_or(0));
    let mut h = key.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03;
    let mut next = || {
        h ^= h << 13;
        h ^= h >> 7;
        h ^= h << 17;
        (h % 10_000) as f64 / 10_000.0
    };
    let ok = |x: f64, y: f64| {
        [(0.0, 0.0), (margin, 0.0), (-margin, 0.0), (0.0, margin), (0.0, -margin)]
            .iter()
            .all(|(dx, dy)| geo::inside(poly, x + dx, y + dy))
    };
    for _ in 0..400 {
        let x = min_x as f64 + next() * (max_x - min_x) as f64;
        let y = min_y as f64 + next() * (max_y - min_y) as f64;
        if ok(x, y) {
            return (x.round(), y.round());
        }
    }
    (((min_x + max_x) / 2) as f64, ((min_y + max_y) / 2) as f64)
}

fn ring_json(points: &[[i64; 2]]) -> String {
    serde_json::to_string(points).unwrap_or_else(|_| "[]".into())
}

/// Domain demo data: Port Calloway geometry, ~140 places with weekly hours, and three trips for
/// the demo admin. Deterministic and idempotent (skips when districts exist). Bulk UNNEST inserts.
async fn seed_demo(conn: &mut PgConnection, _cfg: &Config, admin_id: Option<i64>) -> AppResult<()> {
    let n = sqlx::query_scalar!("SELECT COUNT(*) AS \"n!\" FROM districts").fetch_one(&mut *conn).await?;
    if n > 0 {
        return Ok(());
    }
    // Districts.
    let names: Vec<String> = DISTRICTS.iter().map(|d| d.0.to_string()).collect();
    let polys: Vec<String> = DISTRICTS.iter().map(|d| ring_json(d.1)).collect();
    let lx: Vec<i32> = DISTRICTS.iter().map(|d| d.2[0] as i32).collect();
    let ly: Vec<i32> = DISTRICTS.iter().map(|d| d.2[1] as i32).collect();
    let rows = sqlx::query!(
        "INSERT INTO districts (name, polygon, label_x, label_y)
         SELECT n, p::jsonb, x, y FROM UNNEST($1::text[], $2::text[], $3::int4[], $4::int4[]) AS u(n, p, x, y)
         RETURNING id, name",
        &names,
        &polys,
        &lx,
        &ly
    )
    .fetch_all(&mut *conn)
    .await?;
    let district_id: HashMap<String, i64> = rows.into_iter().map(|r| (r.name, r.id)).collect();
    // Map features: coast, roads, parks, water label.
    let mut kind: Vec<String> = vec!["coast".into()];
    let mut class: Vec<Option<String>> = vec![None];
    let mut fname: Vec<Option<String>> = vec![None];
    let mut geom: Vec<String> = vec![ring_json(COAST)];
    for (name, cls, line) in ROADS {
        kind.push("road".into());
        class.push(Some((*cls).into()));
        fname.push(Some((*name).into()));
        geom.push(ring_json(line));
    }
    for (name, poly) in PARKS {
        kind.push("park".into());
        class.push(None);
        fname.push(Some((*name).into()));
        geom.push(ring_json(poly));
    }
    kind.push("water_label".into());
    class.push(None);
    fname.push(None);
    geom.push(serde_json::to_string(&WATER_LABEL).unwrap_or_else(|_| "[0,0]".into()));
    sqlx::query!(
        "INSERT INTO map_features (kind, class, name, geometry)
         SELECT k, c, n, g::jsonb FROM UNNEST($1::text[], $2::text[], $3::text[], $4::text[]) AS u(k, c, n, g)",
        &kind,
        &class as &[Option<String>],
        &fname as &[Option<String>],
        &geom
    )
    .execute(&mut *conn)
    .await?;
    // Places, placed deterministically inside their district (never in the water).
    type TextCols = (Vec<String>, Vec<String>, Vec<i64>, Vec<f64>, Vec<f64>, Vec<String>);
    let mut cols: TextCols = Default::default();
    let mut nums: (Vec<i16>, Vec<i32>, Vec<i16>, Vec<i16>) = Default::default();
    for (i, p) in PLACES.iter().enumerate() {
        let (name, kind, d, tags, price, dollars, dur, rating, _) = *p;
        let (x, y) = sample_in(DISTRICTS[d].1, i as u64 + 1, 220.0);
        let (lat, lon) = geo::to_latlon(x, y);
        cols.0.push(name.into());
        cols.1.push(kind.into());
        cols.2.push(district_id.get(DISTRICTS[d].0).copied().unwrap_or(1));
        cols.3.push(lat);
        cols.4.push(lon);
        cols.5.push(tags.split_whitespace().collect::<Vec<_>>().join(","));
        nums.0.push(price);
        nums.1.push(dollars * 100);
        nums.2.push(dur);
        nums.3.push(rating);
    }
    let rows = sqlx::query!(
        "INSERT INTO places (name, kind, district_id, lat, lon, tags, price_level, typical_cost_cents, duration_min, rating_tenths)
         SELECT n, k, d, la, lo, string_to_array(t, ','), pr, c, du, r
         FROM UNNEST($1::text[], $2::text[], $3::int8[], $4::float8[], $5::float8[], $6::text[], $7::int2[], $8::int4[],
                     $9::int2[], $10::int2[]) AS u(n, k, d, la, lo, t, pr, c, du, r)
         RETURNING id, name",
        &cols.0,
        &cols.1,
        &cols.2,
        &cols.3,
        &cols.4,
        &cols.5,
        &nums.0,
        &nums.1,
        &nums.2,
        &nums.3
    )
    .fetch_all(&mut *conn)
    .await?;
    let place_id: HashMap<String, i64> = rows.into_iter().map(|r| (r.name, r.id)).collect();
    let weeks: Vec<(i64, places::Week)> =
        PLACES.iter().filter_map(|p| place_id.get(p.0).map(|id| (*id, seed_data::hours(p.8)))).collect();
    let refs: Vec<(i64, &places::Week)> = weeks.iter().map(|(id, w)| (*id, w)).collect();
    places::insert_hours(conn, &refs).await?;
    let Some(owner) = admin_id else {
        return Ok(());
    };
    for t in TRIPS {
        seed_trip(conn, owner, t, &place_id).await?;
    }
    tracing::info!(places = PLACES.len(), trips = TRIPS.len(), "seeded Port Calloway demo data");
    Ok(())
}

async fn seed_trip(conn: &mut PgConnection, owner: i64, t: &TripSeed, place_id: &HashMap<String, i64>) -> AppResult<()> {
    let start = chrono::NaiveDate::from_ymd_opt(t.start_date.0, t.start_date.1, t.start_date.2)
        .ok_or_else(|| AppError::internal("bad seed date"))?;
    let values = trips::TripValues {
        title: t.title,
        start_date: start,
        days: t.days,
        daily_budget_cents: t.budget_cents,
        pace: t.pace,
        mode: t.mode,
        stay_place_id: place_id.get(t.stay).copied(),
    };
    let trip_id = trips::insert(&mut *conn, owner, &values).await?;
    let names: Vec<String> = t.members.iter().map(|m| m.0.to_string()).collect();
    let colors: Vec<i16> = (1..=t.members.len() as i16).collect();
    let earliest: Vec<i16> = t.members.iter().map(|m| m.1).collect();
    let walk: Vec<i32> = t.members.iter().map(|m| m.2).collect();
    let ids = sqlx::query_scalar!(
        "INSERT INTO trip_members (trip_id, name, color_index, earliest_start_min, max_walk_m)
         SELECT $1, * FROM UNNEST($2::text[], $3::int2[], $4::int2[], $5::int4[]) RETURNING id",
        trip_id,
        &names,
        &colors,
        &earliest,
        &walk
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut ids = ids;
    ids.sort_unstable();
    let (mut mid, mut tag, mut weight) = (vec![], vec![], vec![]);
    for (m, id) in t.members.iter().zip(&ids) {
        for (tg, w) in m.3 {
            mid.push(*id);
            tag.push(tg.to_string());
            weight.push(*w);
        }
    }
    sqlx::query!(
        "INSERT INTO member_interests (member_id, tag, weight) SELECT * FROM UNNEST($1::int8[], $2::text[], $3::int2[])",
        &mid,
        &tag,
        &weight
    )
    .execute(&mut *conn)
    .await?;
    let Some(plan) = t.plan else {
        return Ok(());
    };
    let layout: Vec<Vec<(i64, Option<i16>)>> = if plan.is_empty() {
        let row = trips::get(&mut *conn, owner, trip_id).await?.ok_or_else(|| AppError::internal("seed trip vanished"))?;
        let ctx = plan_http::load_ctx(conn, row).await?;
        let (rows, hours) = plan_http::catalog(conn, &places::Filter::default()).await?;
        let cat: Vec<_> = rows.iter().map(|r| crate::http::places::domain_place(r, hours.get(&r.id))).collect();
        let out = crate::domain::solve::solve(&ctx.trip, &cat, 0).map_err(|e| AppError::internal(format!("seed fold: {e:?}")))?;
        out.layout.into_iter().map(|d| d.into_iter().map(|id| (id, None)).collect()).collect()
    } else {
        plan.iter().map(|d| d.iter().filter_map(|(n, pin)| place_id.get(*n).map(|id| (*id, *pin))).collect()).collect()
    };
    let (mut day, mut pos, mut pid, mut pinned) = (vec![], vec![], vec![], vec![]);
    for (d, stops) in layout.iter().enumerate() {
        for (i, (id, pin)) in stops.iter().enumerate() {
            day.push(d as i16);
            pos.push(i as i16);
            pid.push(*id);
            pinned.push(*pin);
        }
    }
    trips::bump_plan_version(&mut *conn, trip_id, 1).await?;
    trips::replace_stops(conn, trip_id, &day, &pos, &pid, &pinned).await?;
    plan_http::refresh_conflict_count(conn, owner, trip_id).await
}
