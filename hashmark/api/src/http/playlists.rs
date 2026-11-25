//! Playlists: list, create (optionally from instances), get, rename, delete, add/reorder/trim/
//! telestrate/remove clips.

use std::collections::HashMap;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use sqlx::PgConnection;

use super::auth::CurrentUser;
use super::params::{check, text};
use super::{path_id, video, ApiJson, AppState};
use crate::domain::clips;
use crate::error::{AppError, AppResult};
use crate::model::{
    Playlist, PlaylistCreate, PlaylistItem, PlaylistItemAdd, PlaylistItemPatch, PlaylistItemsAdd, PlaylistOrder, PlaylistPatch, PlaylistSummary,
    Telestration,
};
use crate::store::{instances, playlists};

fn not_found(id: i64) -> AppError {
    AppError::NotFound(format!("Playlist {id} does not exist."))
}

/// Build the full playlist document.
pub async fn document(st: &AppState, conn: &mut PgConnection, id: i64) -> AppResult<Playlist> {
    let head = playlists::head(&mut *conn, id).await?.ok_or_else(|| not_found(id))?;
    let rows = playlists::items(&mut *conn, id).await?;
    let mut footage: HashMap<i64, bool> = HashMap::new();
    let mut items = Vec::with_capacity(rows.len());
    for r in rows {
        let available = match footage.get(&r.match_id) {
            Some(v) => *v,
            None => {
                let v = r.match_kind == "sim" || video_present(st, r.video_file.as_deref()).await;
                footage.insert(r.match_id, v);
                v
            }
        };
        let match_name = if r.opponent.is_empty() { r.match_name } else { format!("{} v {}", r.match_name, r.opponent) };
        items.push(PlaylistItem {
            id: r.id,
            position: r.position,
            instance_id: r.instance_id,
            match_id: r.match_id,
            match_name,
            match_kind: r.match_kind,
            title: r.title,
            start_ms: r.start_ms,
            end_ms: r.end_ms,
            footage_available: available,
            telestration: r.telestration.and_then(|v| serde_json::from_value::<Telestration>(v).ok()),
        });
    }
    Ok(Playlist { id: head.id, name: head.name, updated_at: head.updated_at, items })
}

async fn video_present(st: &AppState, file: Option<&str>) -> bool {
    match file {
        Some(f) => video::exists(st, f).await,
        None => false,
    }
}

async fn respond(st: &AppState, id: i64) -> AppResult<Json<Playlist>> {
    let mut conn = st.pool.acquire().await?;
    Ok(Json(document(st, &mut conn, id).await?))
}

pub async fn list(State(st): State<AppState>, _me: CurrentUser) -> AppResult<Json<Vec<PlaylistSummary>>> {
    Ok(Json(playlists::list(&st.pool).await?))
}

fn tele_json(t: &Telestration) -> AppResult<serde_json::Value> {
    serde_json::to_value(t).map_err(AppError::internal)
}

/// Resolve clip requests against their instances (validated) into insert columns.
pub async fn build_items(conn: &mut PgConnection, reqs: &[PlaylistItemAdd], field: &str) -> AppResult<playlists::NewItems> {
    let ids: Vec<i64> = reqs.iter().map(|r| r.instance_id).collect();
    let found = instances::load(&mut *conn, &ids).await?;
    let mut errs = Vec::new();
    let mut out = playlists::NewItems::default();
    for (i, r) in reqs.iter().enumerate() {
        let f = |k: &str| format!("{field}[{i}].{k}");
        let Some(inst) = found.iter().find(|x| x.id == r.instance_id) else {
            errs.push((f("instance_id"), format!("Instance {} does not exist.", r.instance_id)));
            continue;
        };
        let start = r.start_ms.unwrap_or(inst.start_ms);
        let Some(end) = r.end_ms.or(inst.end_ms) else {
            errs.push((f("instance_id"), "A running toggle has no end yet; stop it first.".into()));
            continue;
        };
        if start < 0 || end <= start {
            errs.push((f("end_ms"), "end_ms must be after start_ms.".into()));
            continue;
        }
        if let Some(t) = &r.title {
            text(&mut errs, &f("title"), t, 0, 120);
        }
        let title = r.title.as_deref().map(str::trim).filter(|t| !t.is_empty()).map(str::to_string).unwrap_or_else(|| {
            let names: Vec<String> = inst.labels.iter().map(|l| l.name.clone()).collect();
            clips::default_title(&inst.code_name, &names)
        });
        let tele = match &r.telestration {
            Some(t) => {
                for (k, m) in clips::validate_telestration(t, start, end) {
                    errs.push((f(&format!("telestration.{k}")), m));
                }
                Some(tele_json(t)?)
            }
            None => None,
        };
        out.instance_id.push(inst.id);
        out.match_id.push(inst.match_id);
        out.title.push(title);
        out.start_ms.push(start);
        out.end_ms.push(end);
        out.telestration.push(tele);
    }
    check(errs)?;
    Ok(out)
}

pub async fn create(State(st): State<AppState>, me: CurrentUser, ApiJson(b): ApiJson<PlaylistCreate>) -> AppResult<Response> {
    let mut errs = Vec::new();
    text(&mut errs, "name", &b.name, 1, 120);
    if b.instance_ids.len() > clips::MAX_ITEMS {
        errs.push(("instance_ids".into(), format!("At most {} clips.", clips::MAX_ITEMS)));
    }
    check(errs)?;
    let reqs: Vec<PlaylistItemAdd> = b
        .instance_ids
        .iter()
        .map(|&instance_id| PlaylistItemAdd { instance_id, start_ms: None, end_ms: None, title: None, telestration: None })
        .collect();
    let mut tx = st.pool.begin().await?;
    let items = build_items(&mut tx, &reqs, "instance_ids").await.map_err(|e| match e {
        AppError::Validation(_) => AppError::field("instance_ids", "Every id must be a finished instance."),
        other => other,
    })?;
    let id = playlists::insert(&mut *tx, &b.name, Some(me.user.id)).await?;
    playlists::insert_items(&mut tx, id, 0, &items).await?;
    let doc = document(&st, &mut tx, id).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(doc)).into_response())
}

pub async fn get(State(st): State<AppState>, _me: CurrentUser, Path(raw): Path<String>) -> AppResult<Json<Playlist>> {
    respond(&st, path_id(&raw, "Playlist")?).await
}

pub async fn rename(State(st): State<AppState>, _me: CurrentUser, Path(raw): Path<String>, ApiJson(b): ApiJson<PlaylistPatch>) -> AppResult<Json<Playlist>> {
    let id = path_id(&raw, "Playlist")?;
    let mut errs = Vec::new();
    text(&mut errs, "name", &b.name, 1, 120);
    if playlists::head(&st.pool, id).await?.is_none() {
        return Err(not_found(id));
    }
    check(errs)?;
    playlists::rename(&st.pool, id, &b.name).await?;
    respond(&st, id).await
}

pub async fn delete(State(st): State<AppState>, _me: CurrentUser, Path(raw): Path<String>) -> AppResult<StatusCode> {
    let id = path_id(&raw, "Playlist")?;
    if playlists::delete(&st.pool, id).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(not_found(id))
    }
}

pub async fn add_items(State(st): State<AppState>, _me: CurrentUser, Path(raw): Path<String>, ApiJson(b): ApiJson<PlaylistItemsAdd>) -> AppResult<Json<Playlist>> {
    let id = path_id(&raw, "Playlist")?;
    let mut tx = st.pool.begin().await?;
    if !playlists::lock(&mut tx, id).await? {
        return Err(not_found(id));
    }
    let n = playlists::count(&mut *tx, id).await?;
    let mut errs = Vec::new();
    if b.items.is_empty() || b.items.len() > clips::MAX_ITEMS {
        errs.push(("items".to_string(), format!("Send 1-{} clips.", clips::MAX_ITEMS)));
    } else if n + b.items.len() as i64 > clips::MAX_ITEMS as i64 {
        errs.push(("items".to_string(), format!("A playlist holds at most {} clips.", clips::MAX_ITEMS)));
    }
    if b.position.is_some_and(|p| p < 0) {
        errs.push(("position".into(), "Must be 0 or more.".into()));
    }
    check(errs)?;
    let items = build_items(&mut tx, &b.items, "items").await?;
    let at = b.position.unwrap_or(n).min(n) as i32;
    playlists::insert_items(&mut tx, id, at, &items).await?;
    playlists::touch(&mut *tx, id).await?;
    let doc = document(&st, &mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(doc))
}

pub async fn reorder(State(st): State<AppState>, _me: CurrentUser, Path(raw): Path<String>, ApiJson(b): ApiJson<PlaylistOrder>) -> AppResult<Json<Playlist>> {
    let id = path_id(&raw, "Playlist")?;
    let mut tx = st.pool.begin().await?;
    if !playlists::lock(&mut tx, id).await? {
        return Err(not_found(id));
    }
    let mut current = playlists::item_ids(&mut *tx, id).await?;
    let mut sent = b.item_ids.clone();
    current.sort_unstable();
    sent.sort_unstable();
    if current != sent {
        return Err(AppError::conflict(
            "not-a-permutation",
            "Playlist changed",
            "item_ids must list every clip of the playlist exactly once. Reload and try again.",
        ));
    }
    playlists::reorder(&mut *tx, id, &b.item_ids).await?;
    playlists::touch(&mut *tx, id).await?;
    let doc = document(&st, &mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(doc))
}

pub async fn patch_item(State(st): State<AppState>, _me: CurrentUser, Path(raw): Path<String>, ApiJson(b): ApiJson<PlaylistItemPatch>) -> AppResult<Json<Playlist>> {
    let item_id = path_id(&raw, "Clip")?;
    let nf = || AppError::NotFound(format!("Clip {item_id} does not exist."));
    let mut tx = st.pool.begin().await?;
    let head = playlists::item_head(&mut *tx, item_id).await?.ok_or_else(nf)?;
    playlists::lock(&mut tx, head.playlist_id).await?;
    let mut errs = Vec::new();
    if b.start_ms.is_none() && b.end_ms.is_none() && b.title.is_none() && b.telestration.is_none() {
        errs.push(("body".into(), "Send at least one field.".into()));
    }
    let start = b.start_ms.unwrap_or(head.start_ms);
    let end = b.end_ms.unwrap_or(head.end_ms);
    if start < 0 {
        errs.push(("start_ms".into(), "Must be 0 or more milliseconds.".into()));
    }
    if end <= start {
        errs.push(("end_ms".into(), "end_ms must be after start_ms.".into()));
    }
    if let Some(t) = &b.title {
        text(&mut errs, "title", t, 1, 120);
    }
    let (set_tele, tele) = match &b.telestration {
        None => (false, None),
        Some(None) => (true, None),
        Some(Some(t)) => {
            for (k, m) in clips::validate_telestration(t, start, end) {
                errs.push((format!("telestration.{k}"), m));
            }
            (true, Some(tele_json(t)?))
        }
    };
    check(errs)?;
    playlists::update_item(&mut *tx, item_id, start, end, b.title.as_deref().map(str::trim), set_tele, tele).await?;
    playlists::touch(&mut *tx, head.playlist_id).await?;
    let doc = document(&st, &mut tx, head.playlist_id).await?;
    tx.commit().await?;
    Ok(Json(doc))
}

pub async fn delete_item(State(st): State<AppState>, _me: CurrentUser, Path(raw): Path<String>) -> AppResult<StatusCode> {
    let item_id = path_id(&raw, "Clip")?;
    let nf = || AppError::NotFound(format!("Clip {item_id} does not exist."));
    let mut tx = st.pool.begin().await?;
    let head = playlists::item_head(&mut *tx, item_id).await?.ok_or_else(nf)?;
    playlists::lock(&mut tx, head.playlist_id).await?;
    playlists::delete_item(&mut tx, item_id, head.playlist_id, head.position).await?;
    playlists::touch(&mut *tx, head.playlist_id).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
