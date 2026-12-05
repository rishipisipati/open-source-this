//! Library + workspace endpoints: list/search, create, get, autosave (PATCH with optimistic
//! concurrency and auto checkpoints), delete, duplicate, thumbnail, sharing.

use axum::extract::{Path, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::{DateTime, Utc};
use std::time::Duration;

use super::auth::CurrentUser;
use super::{path_id, ApiJson, AppState, Params};
use crate::domain::limits::Deadline;
use crate::domain::state::{validate_state, GraphState};
use crate::domain::svg;
use crate::error::{AppError, AppResult, FieldErrors};
use crate::model::{Graph, GraphCreate, GraphList, GraphSaved, GraphUpdate, ShareState, ShareUpdate};
use crate::store::{graphs, versions};

pub const DEFAULT_TITLE: &str = "Untitled graph";
/// Auto checkpoint when the newest version is older than this.
pub const CHECKPOINT_AFTER_SECS: i64 = 10 * 60;

pub fn not_found(id: i64) -> AppError {
    AppError::NotFound(format!("Graph {id} does not exist."))
}

/// Trimmed title, 1..=120 characters.
pub fn clean_title(raw: &str) -> AppResult<String> {
    let t = raw.trim();
    let n = t.chars().count();
    if n == 0 || n > 120 {
        return Err(AppError::field("title", "Use 1 to 120 characters."));
    }
    Ok(t.to_string())
}

pub fn check_state(s: &GraphState, path: &str, fe: &mut FieldErrors) {
    let mut problems = Vec::new();
    validate_state(s, path, &mut problems);
    for (k, m) in problems {
        fe.add(k, m);
    }
}

pub fn to_json(s: &GraphState) -> AppResult<serde_json::Value> {
    serde_json::to_value(s).map_err(AppError::internal)
}

fn created(g: Graph) -> AppResult<Response> {
    let loc = HeaderValue::from_str(&format!("/api/graphs/{}", g.id)).map_err(AppError::internal)?;
    let mut res = (StatusCode::CREATED, Json(g)).into_response();
    res.headers_mut().insert(header::LOCATION, loc);
    Ok(res)
}

fn escape_like(q: &str) -> String {
    let mut out = String::with_capacity(q.len() + 2);
    out.push('%');
    for c in q.chars() {
        if matches!(c, '%' | '_' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('%');
    out
}

fn encode_cursor(t: DateTime<Utc>, id: i64) -> String {
    format!("{}.{id}", t.timestamp_micros())
}

fn decode_cursor(c: &str) -> Option<(DateTime<Utc>, i64)> {
    let (t, id) = c.split_once('.')?;
    let t = DateTime::<Utc>::from_timestamp_micros(t.parse().ok()?)?;
    Some((t, id.parse().ok().filter(|v: &i64| *v >= 1)?))
}

pub async fn list(State(st): State<AppState>, me: CurrentUser, Params(q): Params) -> AppResult<Json<GraphList>> {
    let search = q.get("q").map(|s| s.trim()).filter(|s| !s.is_empty());
    if search.is_some_and(|s| s.chars().count() > 100) {
        return Err(AppError::BadRequest("q is at most 100 characters.".into()));
    }
    let limit: i64 = match q.get("limit") {
        None => 60,
        Some(v) => v.parse().ok().filter(|n| (1..=200).contains(n)).ok_or_else(|| AppError::BadRequest("limit must be 1-200.".into()))?,
    };
    let after = match q.get("cursor") {
        None => None,
        Some(c) => Some(
            decode_cursor(c)
                .filter(|_| c.len() <= 200)
                .ok_or_else(|| AppError::BadRequest("cursor is not valid; start again without it.".into()))?,
        ),
    };
    let pattern = search.map(escape_like);
    let mut items = graphs::list(&st.pool, me.user.id, pattern.as_deref(), after, limit + 1).await?;
    let next_cursor = if items.len() as i64 > limit {
        items.truncate(limit as usize);
        items.last().map(|g| encode_cursor(g.updated_at, g.id))
    } else {
        None
    };
    Ok(Json(GraphList { items, next_cursor }))
}

pub async fn create(State(st): State<AppState>, me: CurrentUser, ApiJson(body): ApiJson<GraphCreate>) -> AppResult<Response> {
    let mut fe = FieldErrors::new();
    let title = match body.title.as_deref() {
        None => Ok(DEFAULT_TITLE.to_string()),
        Some(t) => clean_title(t),
    };
    if title.is_err() {
        fe.add("title", "Use 1 to 120 characters.");
    }
    let state = body.state.unwrap_or_else(GraphState::blank);
    check_state(&state, "state", &mut fe);
    fe.check()?;
    let title = title?;
    let row = graphs::insert(&st.pool, me.user.id, &title, &to_json(&state)?, body.sample.unwrap_or(false)).await?;
    created(row.into())
}

pub async fn get(State(st): State<AppState>, me: CurrentUser, Path(id): Path<String>) -> AppResult<Json<Graph>> {
    let id = path_id(&id, "Graph")?;
    let row = graphs::get(&st.pool, id, me.user.id).await?.ok_or_else(|| not_found(id))?;
    Ok(Json(row.into()))
}

pub async fn update(
    State(st): State<AppState>,
    me: CurrentUser,
    Path(id): Path<String>,
    ApiJson(body): ApiJson<GraphUpdate>,
) -> AppResult<Json<GraphSaved>> {
    let id = path_id(&id, "Graph")?;
    let mut fe = FieldErrors::new();
    if body.base_revision < 1 {
        fe.add("base_revision", "Must be at least 1.");
    }
    if body.title.is_none() && body.state.is_none() {
        fe.add("body", "Send a title, a state, or both.");
    }
    let title = body.title.as_deref().map(clean_title).transpose();
    if title.is_err() {
        fe.add("title", "Use 1 to 120 characters.");
    }
    if let Some(s) = &body.state {
        check_state(s, "state", &mut fe);
    }
    fe.check()?;
    let title = title?;
    let state_json = body.state.as_ref().map(to_json).transpose()?;

    let mut tx = st.pool.begin().await?;
    let cur = graphs::lock(&mut *tx, id, me.user.id).await?.ok_or_else(|| not_found(id))?;
    if cur.revision != body.base_revision {
        return Err(AppError::StaleRevision {
            base_revision: body.base_revision,
            current_revision: cur.revision,
            updated_at: cur.updated_at,
        });
    }
    let mut checkpoint = None;
    if let Some(new_state) = &body.state {
        if *new_state != cur.state.0 {
            let newest = versions::newest(&mut *tx, id).await?;
            let old_enough = newest
                .as_ref()
                .is_none_or(|v| (Utc::now() - v.created_at).num_seconds() > CHECKPOINT_AFTER_SECS);
            let same = newest.as_ref().is_some_and(|v| v.state.0 == cur.state.0);
            if old_enough && !same {
                let (total, autos) = versions::counts(&mut *tx, id).await?;
                if !(total >= versions::MAX_VERSIONS && autos == 0) {
                    let seq = versions::next_seq(&mut *tx, id).await?;
                    checkpoint = Some(versions::insert(&mut *tx, id, seq, "auto", None, &to_json(&cur.state.0)?).await?);
                    versions::prune(&mut *tx, id).await?;
                }
            }
        }
    }
    let saved = graphs::save(&mut *tx, id, title.as_deref(), state_json.as_ref()).await?;
    tx.commit().await?;
    Ok(Json(GraphSaved { revision: saved.revision, title: saved.title, updated_at: saved.updated_at, checkpoint }))
}

pub async fn delete(State(st): State<AppState>, me: CurrentUser, Path(id): Path<String>) -> AppResult<StatusCode> {
    let id = path_id(&id, "Graph")?;
    if graphs::delete(&st.pool, id, me.user.id).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(not_found(id))
    }
}

pub async fn duplicate(State(st): State<AppState>, me: CurrentUser, Path(id): Path<String>) -> AppResult<Response> {
    let id = path_id(&id, "Graph")?;
    let src = graphs::get(&st.pool, id, me.user.id).await?.ok_or_else(|| not_found(id))?;
    let title: String = format!("Copy of {}", src.title).chars().take(120).collect();
    let row = graphs::insert(&st.pool, me.user.id, title.trim(), &to_json(&src.state.0)?, src.sample).await?;
    created(row.into())
}

pub fn svg_response(svg: String, cache: &'static str) -> Response {
    let mut res = (StatusCode::OK, svg).into_response();
    let h = res.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("image/svg+xml"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("default-src 'none'; style-src 'unsafe-inline'"));
    res
}

/// Render a thumbnail on a blocking thread (100 ms deadline). Waits up to 2 s for an engine slot,
/// then renders anyway (the deadline bounds the work). Returns (svg, complete).
pub async fn render_thumbnail(st: &AppState, state: GraphState) -> AppResult<(String, bool)> {
    let permit = tokio::time::timeout(Duration::from_secs(2), st.engine.clone().acquire_owned()).await.ok().and_then(Result::ok);
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        svg::render(&state, &Deadline::after(Duration::from_millis(100)))
    })
    .await
    .map_err(AppError::internal)
}

pub async fn thumbnail(State(st): State<AppState>, me: CurrentUser, Path(id): Path<String>, Params(q): Params) -> AppResult<Response> {
    let id = path_id(&id, "Graph")?;
    let dark = q.get("theme").map(String::as_str) == Some("dark");
    let row = graphs::thumbnail(&st.pool, id, me.user.id).await?.ok_or_else(|| not_found(id))?;
    let body = match (row.thumbnail_svg, row.thumbnail_revision) {
        (Some(s), Some(r)) if r == row.revision => s,
        _ => {
            let (s, complete) = render_thumbnail(&st, row.state.0).await?;
            if complete {
                graphs::store_thumbnail(&st.pool, id, row.revision, &s).await?;
            }
            s
        }
    };
    Ok(svg_response(svg::with_theme(&body, dark), "private, max-age=86400"))
}

/// 12 CSPRNG bytes -> 16 base64url characters.
pub fn new_slug() -> AppResult<String> {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut b = [0u8; 12];
    getrandom::getrandom(&mut b).map_err(AppError::internal)?;
    let mut s = String::with_capacity(16);
    for chunk in b.chunks_exact(3) {
        let n = (u32::from(chunk[0]) << 16) | (u32::from(chunk[1]) << 8) | u32::from(chunk[2]);
        for shift in [18, 12, 6, 0] {
            s.push(char::from(ALPHABET[((n >> shift) & 63) as usize]));
        }
    }
    Ok(s)
}

pub async fn share(
    State(st): State<AppState>,
    me: CurrentUser,
    Path(id): Path<String>,
    ApiJson(body): ApiJson<ShareUpdate>,
) -> AppResult<Json<ShareState>> {
    let id = path_id(&id, "Graph")?;
    let profile = match &body.profile {
        Some(p) => {
            p.validate().map_err(|m| AppError::field("profile.disabled", m))?;
            Some(serde_json::to_value(p).map_err(AppError::internal)?)
        }
        None => None,
    };
    for _ in 0..3 {
        match graphs::set_share(&st.pool, id, me.user.id, body.public, &new_slug()?, profile.as_ref()).await {
            Ok(Some(r)) => return Ok(Json(ShareState { share_slug: r.share_slug, profile: r.share_profile.0 })),
            Ok(None) => return Err(not_found(id)),
            Err(AppError::Conflict { .. }) => continue, // slug collision: mint another
            Err(e) => return Err(e),
        }
    }
    Err(AppError::internal("could not mint a unique share slug"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_and_cursors() {
        let s = new_slug().unwrap();
        assert_eq!(s.len(), 16);
        assert!(s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'));
        let t = Utc::now();
        let c = encode_cursor(t, 42);
        let (t2, id) = decode_cursor(&c).unwrap();
        assert_eq!((t2.timestamp_micros(), id), (t.timestamp_micros(), 42));
        assert!(decode_cursor("nope").is_none() && decode_cursor("1.0").is_none());
        assert_eq!(escape_like("50%_a\\"), "%50\\%\\_a\\\\%");
        assert!(clean_title("   ").is_err() && clean_title(&"x".repeat(121)).is_err());
        assert_eq!(clean_title("  Hi ").unwrap(), "Hi");
    }
}
