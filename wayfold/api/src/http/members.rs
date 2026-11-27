//! Party: add / edit (interests merge) / remove travelers (max 6 per trip).

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;

use super::{path_id, ApiJson, AppState};
use crate::domain::TAGS;
use crate::error::{AppError, AppResult, FieldErrors};
use crate::http::auth::CurrentUser;
use crate::http::trips::{load_members, owned};
use crate::model::{Member, MemberFields};
use crate::store::trips as db;

pub const MAX_MEMBERS: usize = 6;

struct Valid {
    name: String,
    color_index: i16,
    earliest: i16,
    max_walk: i32,
    interests: (Vec<String>, Vec<i16>),
}

fn validate(f: &MemberFields, cur: Option<&Member>, free_color: i64) -> AppResult<Valid> {
    let mut e = FieldErrors::new();
    let name = f.name.as_deref().map(str::trim).map(str::to_string).or_else(|| cur.map(|m| m.name.clone())).unwrap_or_default();
    if name.is_empty() || name.chars().count() > 40 {
        e.add("name", "Use 1 to 40 characters.");
    }
    let color = f.color_index.or(cur.map(|m| m.color_index)).unwrap_or(free_color);
    if !(1..=6).contains(&color) {
        e.add("color_index", "Must be from 1 to 6.");
    }
    let earliest = f.earliest_start_min.or(cur.map(|m| m.earliest_start_min)).unwrap_or(540);
    if !(0..=1439).contains(&earliest) {
        e.add("earliest_start_min", "Must be a time from 00:00 to 23:59.");
    }
    let walk = f.max_walk_m.or(cur.map(|m| m.max_walk_m)).unwrap_or(8000);
    if !(1000..=30_000).contains(&walk) {
        e.add("max_walk_m", "Must be from 1 to 30 km.");
    }
    let (mut tags, mut weights) = (vec![], vec![]);
    for (t, w) in f.interests.iter().flatten() {
        if !TAGS.contains(&t.as_str()) {
            e.add(format!("interests.{t}"), "Unknown tag.");
        } else if !(0..=3).contains(w) {
            e.add(format!("interests.{t}"), "Weight must be 0 to 3.");
        } else {
            tags.push(t.clone());
            weights.push(*w as i16);
        }
    }
    e.check()?;
    Ok(Valid { name, color_index: color as i16, earliest: earliest as i16, max_walk: walk as i32, interests: (tags, weights) })
}

async fn after_write(conn: &mut sqlx::PgConnection, owner: i64, trip_id: i64, member_id: i64) -> AppResult<Option<Member>> {
    db::touch(&mut *conn, trip_id).await?;
    super::plan::refresh_conflict_count(conn, owner, trip_id).await?;
    let ms = load_members(conn, &[trip_id]).await?.remove(&trip_id).unwrap_or_default();
    Ok(ms.into_iter().find(|m| m.id == member_id))
}

pub async fn create(
    State(st): State<AppState>,
    me: CurrentUser,
    Path(raw): Path<String>,
    ApiJson(body): ApiJson<MemberFields>,
) -> AppResult<Response> {
    let mut tx = st.pool.begin().await?;
    let trip = owned(&mut tx, me.user.id, &raw).await?;
    let cur = load_members(&mut tx, &[trip.id]).await?.remove(&trip.id).unwrap_or_default();
    if body.name.is_none() {
        return Err(AppError::field("name", "Required."));
    }
    let free = (1..=6).find(|c| !cur.iter().any(|m| m.color_index == *c)).unwrap_or(1);
    let v = validate(&body, None, free)?;
    if cur.len() >= MAX_MEMBERS {
        return Err(AppError::conflict("party-full", "Party is full", format!("A trip has at most {MAX_MEMBERS} travelers.")));
    }
    let values = db::MemberValues { name: &v.name, color_index: v.color_index, earliest_start_min: v.earliest, max_walk_m: v.max_walk };
    let id = db::insert_member(&mut *tx, trip.id, &values).await?;
    db::merge_interests(&mut tx, id, &v.interests.0, &v.interests.1).await?;
    let m = after_write(&mut tx, me.user.id, trip.id, id).await?.ok_or_else(|| AppError::internal("member vanished"))?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(m)).into_response())
}

pub async fn update(
    State(st): State<AppState>,
    me: CurrentUser,
    Path((raw_trip, raw_member)): Path<(String, String)>,
    ApiJson(body): ApiJson<MemberFields>,
) -> AppResult<Json<Member>> {
    let mut tx = st.pool.begin().await?;
    let trip = owned(&mut tx, me.user.id, &raw_trip).await?;
    let mid = path_id(&raw_member, "Member")?;
    let all = load_members(&mut tx, &[trip.id]).await?.remove(&trip.id).unwrap_or_default();
    let cur = all.iter().find(|m| m.id == mid).ok_or_else(|| AppError::NotFound(format!("Member {mid} does not exist.")))?;
    let empty = body.name.is_none()
        && body.color_index.is_none()
        && body.earliest_start_min.is_none()
        && body.max_walk_m.is_none()
        && body.interests.is_none();
    if empty {
        return Err(AppError::field("body", "Send at least one field."));
    }
    let v = validate(&body, Some(cur), cur.color_index)?;
    let values = db::MemberValues { name: &v.name, color_index: v.color_index, earliest_start_min: v.earliest, max_walk_m: v.max_walk };
    db::update_member(&mut *tx, mid, &values).await?;
    db::merge_interests(&mut tx, mid, &v.interests.0, &v.interests.1).await?;
    let m = after_write(&mut tx, me.user.id, trip.id, mid).await?.ok_or_else(|| AppError::internal("member vanished"))?;
    tx.commit().await?;
    Ok(Json(m))
}

pub async fn delete(
    State(st): State<AppState>,
    me: CurrentUser,
    Path((raw_trip, raw_member)): Path<(String, String)>,
) -> AppResult<StatusCode> {
    let mut tx = st.pool.begin().await?;
    let trip = owned(&mut tx, me.user.id, &raw_trip).await?;
    let mid = path_id(&raw_member, "Member")?;
    if !db::delete_member(&mut *tx, trip.id, mid).await? {
        return Err(AppError::NotFound(format!("Member {mid} does not exist.")));
    }
    after_write(&mut tx, me.user.id, trip.id, mid).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
