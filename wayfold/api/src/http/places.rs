//! Catalog endpoints: list (filters, sort, paging), create, patch, delete.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;

use super::{path_id, ApiJson, AppState, MultiParams};
use crate::domain::{self, geo, Kind, KINDS, TAGS};
use crate::error::{AppError, AppResult, FieldErrors};
use crate::http::auth::CurrentUser;
use crate::model::{Place, PlaceBrief, PlaceFields, PlaceList, TimeRange};
use crate::store::places::{self as db, Filter, NewPlace, PlaceRow, Week};

pub const SORTS: [&str; 14] = [
    "name", "-name", "kind", "-kind", "district", "-district", "price", "-price", "rating", "-rating", "duration", "-duration",
    "updated", "-updated",
];

pub fn place_dto(r: &PlaceRow, week: Option<&Week>) -> Place {
    let (x_m, y_m) = geo::to_xy(r.lat, r.lon);
    Place {
        id: r.id,
        name: r.name.clone(),
        kind: r.kind.clone(),
        district_id: r.district_id,
        district_name: r.district_name.clone(),
        lat: r.lat,
        lon: r.lon,
        x_m,
        y_m,
        tags: r.tags.clone(),
        price_level: i64::from(r.price_level),
        typical_cost_cents: i64::from(r.typical_cost_cents),
        duration_min: i64::from(r.duration_min),
        rating_tenths: i64::from(r.rating_tenths),
        hours: (0..7)
            .map(|d| {
                week.map(|w| w[d].iter().map(|&(o, c)| TimeRange { open_min: i64::from(o), close_min: i64::from(c) }).collect())
                    .unwrap_or_default()
            })
            .collect(),
        updated_at: r.updated_at,
    }
}

pub fn brief(r: &PlaceRow) -> PlaceBrief {
    let (x_m, y_m) = geo::to_xy(r.lat, r.lon);
    PlaceBrief { id: r.id, name: r.name.clone(), kind: r.kind.clone(), x_m, y_m }
}

pub fn domain_place(r: &PlaceRow, week: Option<&Week>) -> domain::Place {
    domain::Place {
        id: r.id,
        name: r.name.clone(),
        kind: Kind::parse(&r.kind).unwrap_or(Kind::Sight),
        lat: r.lat,
        lon: r.lon,
        tags: domain::tag_mask(&r.tags),
        price_level: i32::from(r.price_level),
        cost_cents: i64::from(r.typical_cost_cents),
        duration_min: i32::from(r.duration_min),
        rating_tenths: i32::from(r.rating_tenths),
        district_id: r.district_id,
        hours: week.cloned().unwrap_or_default(),
    }
}

fn int_param(p: &MultiParams, key: &str, min: i64, max: i64, errs: &mut FieldErrors) -> Option<i64> {
    let raw = p.one(key)?;
    match raw.parse::<i64>() {
        Ok(v) if (min..=max).contains(&v) => Some(v),
        _ => {
            errs.add(key, format!("Must be an integer from {min} to {max}."));
            None
        }
    }
}

/// Parse the shared filters (q, kind*, district_id, tag*, max_price) plus limit.
pub fn parse_filter(p: &MultiParams, errs: &mut FieldErrors) -> (Filter, i64) {
    let mut f = Filter::default();
    if let Some(q) = p.one("q") {
        if q.chars().count() > 100 {
            errs.add("q", "Use at most 100 characters.");
        }
        f.q = Some(q.to_string());
    }
    let kinds = p.all("kind");
    if kinds.len() > 5 || kinds.iter().any(|k| !KINDS.contains(k)) {
        errs.add("kind", format!("Use up to 5 of: {}.", KINDS.join(", ")));
    }
    f.kinds = kinds.into_iter().map(str::to_string).collect();
    let tags = p.all("tag");
    if tags.len() > 16 || tags.iter().any(|t| !TAGS.contains(t)) {
        errs.add("tag", "Unknown tag.");
    }
    f.tags = tags.into_iter().map(str::to_string).collect();
    f.district_id = int_param(p, "district_id", 1, i64::MAX, errs);
    f.max_price = int_param(p, "max_price", 0, 4, errs).map(|v| v as i16);
    let limit = int_param(p, "limit", 1, 500, errs).unwrap_or(200);
    (f, limit)
}

pub async fn list(State(st): State<AppState>, _me: CurrentUser, p: MultiParams) -> AppResult<Json<PlaceList>> {
    let mut errs = FieldErrors::new();
    let (f, limit) = parse_filter(&p, &mut errs);
    let offset = int_param(&p, "offset", 0, i64::from(i32::MAX), &mut errs).unwrap_or(0);
    let sort = p.one("sort").unwrap_or("name");
    if !SORTS.contains(&sort) {
        errs.add("sort", format!("Use one of: {}.", SORTS.join(", ")));
    }
    errs.check()?;
    let mut conn = st.pool.acquire().await?;
    let (rows, total) = db::list(&mut conn, &f, sort, limit, offset).await?;
    let ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
    let hours = db::hours(&mut *conn, &ids).await?;
    Ok(Json(PlaceList { items: rows.iter().map(|r| place_dto(r, hours.get(&r.id))).collect(), total }))
}

/// A fully validated place (create, or patch merged over the stored row).
struct Valid {
    name: String,
    kind: String,
    district_id: i64,
    lat: f64,
    lon: f64,
    tags: Vec<String>,
    price_level: i16,
    cost: i32,
    duration: i16,
    rating: i16,
    week: Option<Week>,
}

fn validate_hours(h: &[Vec<TimeRange>], errs: &mut FieldErrors) -> Week {
    let mut week: Week = Default::default();
    if h.len() != 7 {
        errs.add("hours", "Give exactly 7 days, Monday first.");
        return week;
    }
    for (d, ranges) in h.iter().enumerate() {
        let key = format!("hours[{d}]");
        if ranges.len() > 2 {
            errs.add(key.clone(), "At most 2 opening ranges per day.");
        }
        let mut v: Vec<(i32, i32)> = Vec::new();
        for r in ranges.iter().take(2) {
            if !(0..=1439).contains(&r.open_min) || !(1..=1800).contains(&r.close_min) || r.close_min <= r.open_min {
                errs.add(key.clone(), "Opening must be 00:00-23:59 and closing after it (up to 06:00 next day).");
                continue;
            }
            v.push((r.open_min as i32, r.close_min as i32));
        }
        v.sort_unstable();
        if v.len() == 2 && v[1].0 < v[0].1 {
            errs.add(key, "Opening ranges must not overlap.");
        }
        week[d] = v;
    }
    week
}

fn validate(f: PlaceFields, require_all: bool) -> AppResult<Valid> {
    let mut e = FieldErrors::new();
    let req = |e: &mut FieldErrors, k: &str, present: bool| {
        if !present && require_all {
            e.add(k, "Required.");
        }
    };
    let name = f.name.as_deref().map(str::trim).unwrap_or("").to_string();
    req(&mut e, "name", f.name.is_some());
    if f.name.is_some() && (name.is_empty() || name.chars().count() > 120) {
        e.add("name", "Use 1 to 120 characters.");
    }
    let kind = f.kind.clone().unwrap_or_default();
    req(&mut e, "kind", f.kind.is_some());
    if f.kind.is_some() && !KINDS.contains(&kind.as_str()) {
        e.add("kind", format!("Use one of: {}.", KINDS.join(", ")));
    }
    req(&mut e, "district_id", f.district_id.is_some());
    let lat = f.lat.unwrap_or(0.0);
    req(&mut e, "lat", f.lat.is_some());
    if f.lat.is_some() && !(40.05..=40.25).contains(&lat) {
        e.add("lat", "Latitude must be within the city (40.05 to 40.25).");
    }
    let lon = f.lon.unwrap_or(0.0);
    req(&mut e, "lon", f.lon.is_some());
    if f.lon.is_some() && !(-70.2..=-69.9).contains(&lon) {
        e.add("lon", "Longitude must be within the city (-70.2 to -69.9).");
    }
    let tags = f.tags.clone().unwrap_or_default();
    req(&mut e, "tags", f.tags.is_some());
    let mut uniq = tags.clone();
    uniq.sort();
    uniq.dedup();
    if tags.len() > 5 || uniq.len() != tags.len() || tags.iter().any(|t| !TAGS.contains(&t.as_str())) {
        e.add("tags", "Up to 5 distinct tags from the vocabulary.");
    }
    let mut range = |k: &str, v: Option<i64>, lo: i64, hi: i64| -> i64 {
        req(&mut e, k, v.is_some());
        let x = v.unwrap_or(lo);
        if !(lo..=hi).contains(&x) {
            e.add(k, format!("Must be from {lo} to {hi}."));
        }
        x
    };
    let price_level = range("price_level", f.price_level, 0, 4) as i16;
    let cost = range("typical_cost_cents", f.typical_cost_cents, 0, 10_000_000) as i32;
    let duration = range("duration_min", f.duration_min, 15, 600) as i16;
    let rating = range("rating_tenths", f.rating_tenths, 0, 50) as i16;
    req(&mut e, "hours", f.hours.is_some());
    let week = f.hours.as_ref().map(|h| validate_hours(h, &mut e));
    e.check()?;
    Ok(Valid { name, kind, district_id: f.district_id.unwrap_or(0), lat, lon, tags, price_level, cost, duration, rating, week })
}

fn duplicate(e: AppError, name: &str) -> AppError {
    match e {
        AppError::Conflict { .. } => AppError::conflict("duplicate", "Already exists", format!("A place named \"{name}\" already exists.")),
        other => other,
    }
}

async fn load_one(conn: &mut sqlx::PgConnection, id: i64) -> AppResult<Place> {
    let rows = db::by_ids(&mut *conn, &[id]).await?;
    let row = rows.first().ok_or_else(|| AppError::NotFound(format!("Place {id} does not exist.")))?;
    let hours = db::hours(&mut *conn, &[id]).await?;
    Ok(place_dto(row, hours.get(&id)))
}

pub async fn create(State(st): State<AppState>, _me: CurrentUser, ApiJson(body): ApiJson<PlaceFields>) -> AppResult<Response> {
    let v = validate(body, true)?;
    let mut tx = st.pool.begin().await?;
    if !crate::store::map::district_exists(&mut *tx, v.district_id).await? {
        return Err(AppError::field("district_id", "Unknown district."));
    }
    let np = NewPlace {
        name: &v.name,
        kind: &v.kind,
        district_id: v.district_id,
        lat: v.lat,
        lon: v.lon,
        tags: &v.tags,
        price_level: v.price_level,
        typical_cost_cents: v.cost,
        duration_min: v.duration,
        rating_tenths: v.rating,
    };
    let id = db::insert(&mut *tx, &np).await.map_err(|e| duplicate(e, &v.name))?;
    if let Some(week) = &v.week {
        db::insert_hours(&mut tx, &[(id, week)]).await?;
    }
    let place = load_one(&mut tx, id).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(place)).into_response())
}

pub async fn update(
    State(st): State<AppState>,
    _me: CurrentUser,
    Path(raw): Path<String>,
    ApiJson(body): ApiJson<PlaceFields>,
) -> AppResult<Json<Place>> {
    let id = path_id(&raw, "Place")?;
    let mut tx = st.pool.begin().await?;
    let cur = db::by_ids(&mut *tx, &[id]).await?.into_iter().next().ok_or_else(|| AppError::NotFound(format!("Place {id} does not exist.")))?;
    let empty = body.name.is_none()
        && body.kind.is_none()
        && body.district_id.is_none()
        && body.lat.is_none()
        && body.lon.is_none()
        && body.tags.is_none()
        && body.price_level.is_none()
        && body.typical_cost_cents.is_none()
        && body.duration_min.is_none()
        && body.rating_tenths.is_none()
        && body.hours.is_none();
    if empty {
        return Err(AppError::field("body", "Send at least one field."));
    }
    let merged = PlaceFields {
        name: body.name.or_else(|| Some(cur.name.clone())),
        kind: body.kind.or_else(|| Some(cur.kind.clone())),
        district_id: body.district_id.or(Some(cur.district_id)),
        lat: body.lat.or(Some(cur.lat)),
        lon: body.lon.or(Some(cur.lon)),
        tags: body.tags.or_else(|| Some(cur.tags.clone())),
        price_level: body.price_level.or(Some(i64::from(cur.price_level))),
        typical_cost_cents: body.typical_cost_cents.or(Some(i64::from(cur.typical_cost_cents))),
        duration_min: body.duration_min.or(Some(i64::from(cur.duration_min))),
        rating_tenths: body.rating_tenths.or(Some(i64::from(cur.rating_tenths))),
        hours: body.hours,
    };
    let v = validate(merged, false)?;
    if v.district_id != cur.district_id && !crate::store::map::district_exists(&mut *tx, v.district_id).await? {
        return Err(AppError::field("district_id", "Unknown district."));
    }
    let np = NewPlace {
        name: &v.name,
        kind: &v.kind,
        district_id: v.district_id,
        lat: v.lat,
        lon: v.lon,
        tags: &v.tags,
        price_level: v.price_level,
        typical_cost_cents: v.cost,
        duration_min: v.duration,
        rating_tenths: v.rating,
    };
    db::update(&mut *tx, id, &np).await.map_err(|e| duplicate(e, &v.name))?;
    if let Some(week) = &v.week {
        db::replace_hours(&mut tx, id, week).await?;
    }
    if (cur.kind == "stay") != (v.kind == "stay") {
        db::on_kind_change(&mut tx, id, v.kind == "stay").await?;
    }
    let place = load_one(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(place))
}

pub async fn delete(State(st): State<AppState>, _me: CurrentUser, Path(raw): Path<String>) -> AppResult<StatusCode> {
    let id = path_id(&raw, "Place")?;
    let mut tx = st.pool.begin().await?;
    if !db::delete(&mut tx, id).await? {
        return Err(AppError::NotFound(format!("Place {id} does not exist.")));
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
