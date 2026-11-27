//! Trips: list (cards), create, get (with party + intent), patch settings, delete.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::NaiveDate;
use sqlx::PgConnection;
use std::collections::{BTreeMap, HashMap};

use super::{path_id, ApiJson, AppState};
use crate::domain::{Mode, Pace};
use crate::error::{AppError, AppResult, FieldErrors};
use crate::http::auth::CurrentUser;
use crate::model::{IntentTag, Member, MemberBrief, Trip, TripFields, TripList, TripSummary};
use crate::store::{places, trips as db};

pub fn end_date(start: NaiveDate, days: i16) -> NaiveDate {
    start + chrono::Days::new(u64::try_from(days.max(1) - 1).unwrap_or(0))
}

/// Members (with non-zero interests) per trip id, in id order.
pub async fn load_members(conn: &mut PgConnection, trip_ids: &[i64]) -> AppResult<HashMap<i64, Vec<Member>>> {
    let rows = db::members(&mut *conn, trip_ids).await?;
    let ids: Vec<i64> = rows.iter().map(|m| m.id).collect();
    let mut ints: HashMap<i64, BTreeMap<String, i64>> = HashMap::new();
    for i in db::interests(&mut *conn, &ids).await? {
        ints.entry(i.member_id).or_default().insert(i.tag, i64::from(i.weight));
    }
    let mut out: HashMap<i64, Vec<Member>> = HashMap::new();
    for m in rows {
        out.entry(m.trip_id).or_default().push(Member {
            id: m.id,
            name: m.name,
            color_index: i64::from(m.color_index),
            earliest_start_min: i64::from(m.earliest_start_min),
            max_walk_m: i64::from(m.max_walk_m),
            interests: ints.remove(&m.id).unwrap_or_default(),
        });
    }
    Ok(out)
}

/// Shared intent: per tag the max weight across members (>= 1), weight desc then tag.
pub fn intent(members: &[Member]) -> Vec<IntentTag> {
    let mut max: BTreeMap<&str, i64> = BTreeMap::new();
    for m in members {
        for (t, w) in &m.interests {
            let e = max.entry(t.as_str()).or_insert(0);
            *e = (*e).max(*w);
        }
    }
    let mut v: Vec<IntentTag> = max.into_iter().filter(|(_, w)| *w >= 1).map(|(t, w)| IntentTag { tag: t.to_string(), weight: w }).collect();
    v.sort_by(|a, b| b.weight.cmp(&a.weight).then_with(|| a.tag.cmp(&b.tag)));
    v
}

pub fn trip_dto(r: db::TripRow, members: Vec<Member>) -> Trip {
    Trip {
        id: r.id,
        title: r.title,
        start_date: r.start_date,
        end_date: end_date(r.start_date, r.days),
        days: i64::from(r.days),
        daily_budget_cents: i64::from(r.daily_budget_cents),
        pace: r.pace,
        mode: r.mode,
        stay_place_id: r.stay_place_id,
        stay_name: r.stay_name,
        plan_version: i64::from(r.plan_version),
        stop_count: r.stop_count,
        conflict_count: r.conflict_count.map(i64::from),
        intent: intent(&members),
        members,
        created_at: r.created_at,
        updated_at: r.updated_at,
    }
}

/// Load an owned trip or 404.
pub async fn owned(conn: &mut PgConnection, owner: i64, raw: &str) -> AppResult<db::TripRow> {
    let id = path_id(raw, "Trip")?;
    db::get(&mut *conn, owner, id).await?.ok_or_else(|| AppError::NotFound(format!("Trip {id} does not exist.")))
}

pub async fn full_trip(conn: &mut PgConnection, owner: i64, id: i64) -> AppResult<Trip> {
    let row = db::get(&mut *conn, owner, id).await?.ok_or_else(|| AppError::NotFound(format!("Trip {id} does not exist.")))?;
    let members = load_members(conn, &[id]).await?.remove(&id).unwrap_or_default();
    Ok(trip_dto(row, members))
}

pub async fn list(State(st): State<AppState>, me: CurrentUser) -> AppResult<Json<TripList>> {
    let mut conn = st.pool.acquire().await?;
    let rows = db::list(&mut *conn, me.user.id).await?;
    let ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
    let mut members = load_members(&mut conn, &ids).await?;
    let items = rows
        .into_iter()
        .map(|r| TripSummary {
            id: r.id,
            end_date: end_date(r.start_date, r.days),
            title: r.title,
            start_date: r.start_date,
            days: i64::from(r.days),
            daily_budget_cents: i64::from(r.daily_budget_cents),
            pace: r.pace,
            mode: r.mode,
            stay_place_id: r.stay_place_id,
            members: members
                .remove(&r.id)
                .unwrap_or_default()
                .into_iter()
                .map(|m| MemberBrief { id: m.id, name: m.name, color_index: m.color_index })
                .collect(),
            stop_count: r.stop_count,
            conflict_count: r.conflict_count.map(i64::from),
            stay_name: r.stay_name,
            updated_at: r.updated_at,
        })
        .collect();
    Ok(Json(TripList { items }))
}

struct Valid {
    title: String,
    start_date: NaiveDate,
    days: i16,
    budget: i32,
    pace: String,
    mode: String,
    stay: Option<i64>,
}

/// Validate a full set of trip fields (create, or patch merged over the row).
async fn validate(conn: &mut PgConnection, f: TripFields) -> AppResult<Valid> {
    let mut e = FieldErrors::new();
    let title = f.title.as_deref().map(str::trim).unwrap_or("").to_string();
    if title.is_empty() || title.chars().count() > 80 {
        e.add("title", "Use 1 to 80 characters.");
    }
    let start_date = match f.start_date.as_deref().map(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d")) {
        Some(Ok(d)) => d,
        _ => {
            e.add("start_date", "Use a date like 2026-03-13.");
            NaiveDate::MIN
        }
    };
    let days = f.days.unwrap_or(0);
    if !(1..=7).contains(&days) {
        e.add("days", "A trip has 1 to 7 days.");
    }
    let budget = f.daily_budget_cents.unwrap_or(-1);
    if !(0..=10_000_000).contains(&budget) {
        e.add("daily_budget_cents", "Must be from 0 to 10000000 cents.");
    }
    let pace = f.pace.unwrap_or_default();
    if Pace::parse(&pace).is_none() {
        e.add("pace", "Use relaxed, balanced or packed.");
    }
    let mode = f.mode.unwrap_or_default();
    if Mode::parse(&mode).is_none() {
        e.add("mode", "Use walk or transit.");
    }
    let stay = f.stay_place_id.flatten();
    if let Some(sid) = stay {
        let rows = places::by_ids(&mut *conn, &[sid]).await?;
        match rows.first() {
            Some(p) if p.kind == "stay" => {}
            Some(_) => e.add("stay_place_id", "Pick a place of kind stay."),
            None => e.add("stay_place_id", format!("Place {sid} does not exist.")),
        }
    }
    e.check()?;
    Ok(Valid { title, start_date, days: days as i16, budget: budget as i32, pace, mode, stay })
}

pub async fn create(State(st): State<AppState>, me: CurrentUser, ApiJson(body): ApiJson<TripFields>) -> AppResult<Response> {
    let mut tx = st.pool.begin().await?;
    let v = validate(&mut tx, body).await?;
    let values = db::TripValues {
        title: &v.title,
        start_date: v.start_date,
        days: v.days,
        daily_budget_cents: v.budget,
        pace: &v.pace,
        mode: &v.mode,
        stay_place_id: v.stay,
    };
    let id = db::insert(&mut *tx, me.user.id, &values).await?;
    let trip = full_trip(&mut tx, me.user.id, id).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(trip)).into_response())
}

pub async fn get(State(st): State<AppState>, me: CurrentUser, Path(raw): Path<String>) -> AppResult<Json<Trip>> {
    let id = path_id(&raw, "Trip")?;
    let mut conn = st.pool.acquire().await?;
    Ok(Json(full_trip(&mut conn, me.user.id, id).await?))
}

pub async fn update(
    State(st): State<AppState>,
    me: CurrentUser,
    Path(raw): Path<String>,
    ApiJson(body): ApiJson<TripFields>,
) -> AppResult<Json<Trip>> {
    let mut tx = st.pool.begin().await?;
    let cur = owned(&mut tx, me.user.id, &raw).await?;
    let empty = body.title.is_none()
        && body.start_date.is_none()
        && body.days.is_none()
        && body.daily_budget_cents.is_none()
        && body.pace.is_none()
        && body.mode.is_none()
        && body.stay_place_id.is_none();
    if empty {
        return Err(AppError::field("body", "Send at least one field."));
    }
    let merged = TripFields {
        title: body.title.or_else(|| Some(cur.title.clone())),
        start_date: body.start_date.or_else(|| Some(cur.start_date.format("%Y-%m-%d").to_string())),
        days: body.days.or(Some(i64::from(cur.days))),
        daily_budget_cents: body.daily_budget_cents.or(Some(i64::from(cur.daily_budget_cents))),
        pace: body.pace.or_else(|| Some(cur.pace.clone())),
        mode: body.mode.or_else(|| Some(cur.mode.clone())),
        stay_place_id: Some(body.stay_place_id.unwrap_or(cur.stay_place_id)),
    };
    let v = validate(&mut tx, merged).await?;
    let days_changed = v.days != cur.days;
    if v.days < cur.days {
        db::drop_stops_from_day(&mut *tx, cur.id, v.days).await?;
    }
    let values = db::TripValues {
        title: &v.title,
        start_date: v.start_date,
        days: v.days,
        daily_budget_cents: v.budget,
        pace: &v.pace,
        mode: &v.mode,
        stay_place_id: v.stay,
    };
    db::update(&mut *tx, cur.id, &values, days_changed).await?;
    super::plan::refresh_conflict_count(&mut tx, me.user.id, cur.id).await?;
    let trip = full_trip(&mut tx, me.user.id, cur.id).await?;
    tx.commit().await?;
    Ok(Json(trip))
}

pub async fn delete(State(st): State<AppState>, me: CurrentUser, Path(raw): Path<String>) -> AppResult<StatusCode> {
    let id = path_id(&raw, "Trip")?;
    if !db::delete(&st.pool, me.user.id, id).await? {
        return Err(AppError::NotFound(format!("Trip {id} does not exist.")));
    }
    Ok(StatusCode::NO_CONTENT)
}
