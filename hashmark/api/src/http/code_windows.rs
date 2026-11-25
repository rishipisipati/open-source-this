//! Code windows (templates): list, create (document or football template), get, save, archive.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;

use super::auth::CurrentUser;
use super::params::check;
use super::{path_id, ApiJson, AppState};
use crate::domain::codewin::{self, Existing};
use crate::error::{AppError, AppResult};
use crate::model::{CodeWindow, CodeWindowSummary, CodeWindowWrite};
use crate::store::code_windows;

fn not_found(id: i64) -> AppError {
    AppError::NotFound(format!("Code window {id} does not exist."))
}

pub async fn list(State(st): State<AppState>, _me: CurrentUser) -> AppResult<Json<Vec<CodeWindowSummary>>> {
    Ok(Json(code_windows::list(&st.pool).await?))
}

/// Create a window from a document (shared with the demo seed).
pub async fn create_doc(conn: &mut sqlx::PgConnection, doc: &CodeWindowWrite) -> AppResult<i64> {
    check(codewin::validate(doc, &Existing::default()))?;
    let id = code_windows::insert_window(&mut *conn, &doc.name).await?;
    code_windows::write_document(conn, id, doc).await?;
    Ok(id)
}

pub async fn create(State(st): State<AppState>, _me: CurrentUser, ApiJson(b): ApiJson<CodeWindowWrite>) -> AppResult<Response> {
    let doc = match b.from_template.as_deref() {
        None => b,
        Some("football") => codewin::football_template(&b.name),
        Some(_) => return Err(AppError::field("from_template", "The only template is football.")),
    };
    let mut tx = st.pool.begin().await?;
    let id = create_doc(&mut tx, &doc).await?;
    let w = code_windows::get(&mut tx, id).await?.ok_or_else(|| not_found(id))?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(w)).into_response())
}

pub async fn get(State(st): State<AppState>, _me: CurrentUser, Path(raw): Path<String>) -> AppResult<Json<CodeWindow>> {
    let id = path_id(&raw, "Code window")?;
    let mut conn = st.pool.acquire().await?;
    Ok(Json(code_windows::get(&mut conn, id).await?.ok_or_else(|| not_found(id))?))
}

pub async fn replace(State(st): State<AppState>, _me: CurrentUser, Path(raw): Path<String>, ApiJson(b): ApiJson<CodeWindowWrite>) -> AppResult<Json<CodeWindow>> {
    let id = path_id(&raw, "Code window")?;
    let mut tx = st.pool.begin().await?;
    let version = code_windows::lock_version(&mut tx, id).await?.ok_or_else(|| not_found(id))?;
    let Some(sent) = b.version else {
        return Err(AppError::field("version", "Send the version you loaded."));
    };
    if b.from_template.is_some() {
        return Err(AppError::field("from_template", "Templates apply on create only."));
    }
    if sent != version {
        return Err(AppError::conflict(
            "stale-version",
            "Code window changed",
            format!("Someone saved this window since you opened it (version {version}). Reload to see their changes."),
        ));
    }
    let existing = code_windows::existing(&mut tx, id).await?;
    check(codewin::validate(&b, &existing))?;
    code_windows::write_document(&mut tx, id, &b).await?;
    code_windows::bump(&mut *tx, id, &b.name).await?;
    let w = code_windows::get(&mut tx, id).await?.ok_or_else(|| not_found(id))?;
    tx.commit().await?;
    Ok(Json(w))
}

pub async fn delete(State(st): State<AppState>, _me: CurrentUser, Path(raw): Path<String>) -> AppResult<StatusCode> {
    let id = path_id(&raw, "Code window")?;
    if code_windows::archive(&st.pool, id).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(not_found(id))
    }
}
