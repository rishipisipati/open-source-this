//! Version history: list, named snapshot, get, rename, restore.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;

use super::auth::CurrentUser;
use super::graphs::{not_found, to_json};
use super::{path_id, ApiJson, AppState};
use crate::error::{AppError, AppResult};
use crate::model::{RestoreRequest, RestoreResult, SnapshotCreate, Version, VersionRename, VersionSummary};
use crate::store::{graphs, versions};

fn seq_of(raw: &str) -> AppResult<i32> {
    raw.parse::<i32>()
        .ok()
        .filter(|v| *v >= 1)
        .ok_or_else(|| AppError::NotFound(format!("Version {raw} does not exist.")))
}

fn version_missing(seq: i32) -> AppError {
    AppError::NotFound(format!("Version {seq} does not exist."))
}

fn clean_label(raw: &str) -> AppResult<String> {
    let t = raw.trim();
    let n = t.chars().count();
    if n == 0 || n > 80 {
        return Err(AppError::field("label", "Use 1 to 80 characters."));
    }
    Ok(t.to_string())
}

pub async fn list(State(st): State<AppState>, me: CurrentUser, Path(id): Path<String>) -> AppResult<Json<Vec<VersionSummary>>> {
    let id = path_id(&id, "Graph")?;
    if !graphs::exists(&st.pool, id, me.user.id).await? {
        return Err(not_found(id));
    }
    Ok(Json(versions::list(&st.pool, id).await?))
}

pub async fn snapshot(
    State(st): State<AppState>,
    me: CurrentUser,
    Path(id): Path<String>,
    ApiJson(body): ApiJson<SnapshotCreate>,
) -> AppResult<(StatusCode, Json<VersionSummary>)> {
    let id = path_id(&id, "Graph")?;
    if body.base_revision < 1 {
        return Err(AppError::field("base_revision", "Must be at least 1."));
    }
    let label = body.label.as_deref().map(clean_label).transpose()?;
    let mut tx = st.pool.begin().await?;
    let cur = graphs::lock(&mut *tx, id, me.user.id).await?.ok_or_else(|| not_found(id))?;
    if cur.revision != body.base_revision {
        return Err(AppError::StaleRevision { base_revision: body.base_revision, current_revision: cur.revision, updated_at: cur.updated_at });
    }
    let (total, autos) = versions::counts(&mut *tx, id).await?;
    if total >= versions::MAX_VERSIONS && autos == 0 {
        return Err(AppError::VersionLimit);
    }
    let seq = versions::next_seq(&mut *tx, id).await?;
    let v = versions::insert(&mut *tx, id, seq, "manual", label.as_deref(), &to_json(&cur.state.0)?).await?;
    versions::prune(&mut *tx, id).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(v)))
}

pub async fn get(State(st): State<AppState>, me: CurrentUser, Path((id, seq)): Path<(String, String)>) -> AppResult<Json<Version>> {
    let id = path_id(&id, "Graph")?;
    let seq = seq_of(&seq)?;
    let v = versions::get(&st.pool, id, me.user.id, seq).await?.ok_or_else(|| version_missing(seq))?;
    Ok(Json(Version { summary: v.summary(), state: v.state.0 }))
}

pub async fn rename(
    State(st): State<AppState>,
    me: CurrentUser,
    Path((id, seq)): Path<(String, String)>,
    ApiJson(body): ApiJson<VersionRename>,
) -> AppResult<Json<VersionSummary>> {
    let id = path_id(&id, "Graph")?;
    let seq = seq_of(&seq)?;
    let label = match body.label {
        None => return Err(AppError::field("label", "Send a label, or null to clear it.")),
        Some(None) => None,
        Some(Some(l)) => Some(clean_label(&l)?),
    };
    let v = versions::rename(&st.pool, id, me.user.id, seq, label.as_deref()).await?.ok_or_else(|| version_missing(seq))?;
    Ok(Json(v))
}

pub async fn restore(
    State(st): State<AppState>,
    me: CurrentUser,
    Path((id, seq)): Path<(String, String)>,
    ApiJson(body): ApiJson<RestoreRequest>,
) -> AppResult<Json<RestoreResult>> {
    let id = path_id(&id, "Graph")?;
    let seq = seq_of(&seq)?;
    if body.base_revision < 1 {
        return Err(AppError::field("base_revision", "Must be at least 1."));
    }
    let mut tx = st.pool.begin().await?;
    let cur = graphs::lock(&mut *tx, id, me.user.id).await?.ok_or_else(|| not_found(id))?;
    let target = versions::get(&mut *tx, id, me.user.id, seq).await?.ok_or_else(|| version_missing(seq))?;
    if cur.revision != body.base_revision {
        return Err(AppError::StaleRevision { base_revision: body.base_revision, current_revision: cur.revision, updated_at: cur.updated_at });
    }
    let newest = versions::newest(&mut *tx, id).await?;
    let mut backup = None;
    if newest.as_ref().is_none_or(|v| v.state.0 != cur.state.0) {
        let (total, autos) = versions::counts(&mut *tx, id).await?;
        if total >= versions::MAX_VERSIONS && autos == 0 {
            return Err(AppError::VersionLimit);
        }
        let bseq = versions::next_seq(&mut *tx, id).await?;
        let label = format!("Before restoring version {seq}");
        backup = Some(versions::insert(&mut *tx, id, bseq, "auto", Some(&label), &to_json(&cur.state.0)?).await?);
        versions::prune(&mut *tx, id).await?;
    }
    let saved = graphs::save(&mut *tx, id, None, Some(&to_json(&target.state.0)?)).await?;
    tx.commit().await?;
    Ok(Json(RestoreResult { graph: saved.into(), backup }))
}
