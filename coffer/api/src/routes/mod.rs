//! HTTP routes. Every handler is annotated for the utoipa spec that the contract test compares with
//! handoff/arch/openapi.yaml.

pub mod access;
pub mod agents;
pub mod audit_log;
pub mod items;
pub mod meta;
pub mod policy;
pub mod reach;

use std::collections::HashMap;

use axum::extract::DefaultBodyLimit;
use axum::http::{header, HeaderName, HeaderValue, Method};
use axum::routing::{delete, get, post};
use axum::{middleware, Router};
use chrono::{DateTime, Utc};
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use uuid::Uuid;

use crate::auth::{session_layer, Ctx};
use crate::dto::{ItemRef, ItemSummary, LabelState};
use crate::engine::{Dec, Snapshot, Subject, Target};
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use crate::types::*;
use crate::util::child_path;

pub const MAX_FILE_BYTES: usize = 25 * 1024 * 1024;
pub const MAX_UPLOAD_BYTES: usize = 100 * 1024 * 1024;

pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .route("/meta", get(meta::get_meta))
        .route("/auth/login", post(meta::login))
        .route("/auth/logout", post(meta::logout))
        .route("/auth/session", get(meta::get_session))
        .route("/principals", get(meta::list_principals))
        .route("/sources", get(policy::list_sources))
        .route("/sources/{source_id}/scan", post(policy::scan_source))
        .route("/items/trash", post(items::trash_items))
        .route("/items/{item_id}", get(items::get_item).patch(items::rename_item))
        .route("/items/{item_id}/children", get(items::list_children))
        .route("/items/{item_id}/preview", get(items::preview_item))
        .route("/items/{item_id}/content", get(items::download_item))
        .route(
            "/items/{item_id}/files",
            post(items::upload_files).layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES + 1024 * 1024)),
        )
        .route("/items/{item_id}/folders", post(items::create_folder))
        .route("/items/{item_id}/access", get(access::get_item_access))
        .route("/items/{item_id}/label", axum::routing::put(items::set_item_label))
        .route("/items/{item_id}/links", post(access::create_link))
        .route("/links/{link_id}", delete(access::revoke_link))
        .route("/grants", post(access::create_grant))
        .route("/grants/{grant_id}", delete(access::delete_grant))
        .route("/reach/summary", get(reach::get_reach_summary))
        .route("/reach/trace", get(reach::get_reach_trace))
        .route("/reach/preview", post(reach::preview_reach_change))
        .route("/label-rules", get(policy::get_label_rules).patch(policy::update_label_rules))
        .route("/search", get(agents::search))
        .route("/agents", get(agents::list_agents).post(agents::create_agent))
        .route("/agents/{agent_id}/query", post(agents::query_as_agent))
        .route("/agent-api/search", post(agents::agent_search))
        .route("/receipts", get(agents::list_receipts))
        .route("/receipts/{receipt_id}", get(agents::get_receipt))
        .route("/audit", get(audit_log::list_audit_events))
        .route("/s/{token}", get(access::open_share_link))
        .fallback(|| async { ApiError::NotFound });

    let mut app = Router::new()
        .nest("/api", api)
        .layer(DefaultBodyLimit::max(1024 * 1024))
        .layer(middleware::from_fn_with_state(state.clone(), session_layer))
        .layer(TraceLayer::new_for_http());
    if let Some(origin) = state.cfg.dev_cors_origin.as_deref().and_then(|o| HeaderValue::from_str(o).ok()) {
        app = app.layer(
            CorsLayer::new()
                .allow_origin(origin)
                .allow_credentials(true)
                .allow_methods([Method::GET, Method::POST, Method::PATCH, Method::PUT, Method::DELETE])
                .allow_headers([header::CONTENT_TYPE, HeaderName::from_static("x-view-as")]),
        );
    }
    app.with_state(state)
}

/// Live item row as most handlers need it.
#[derive(Debug, Clone)]
pub struct ItemRow {
    pub id: Uuid,
    pub source_id: Uuid,
    pub parent_id: Option<Uuid>,
    pub kind: ItemKind,
    pub name: String,
    pub key: String,
    pub label: Option<Label>,
    pub size_bytes: Option<i64>,
    pub etag: Option<String>,
    pub modified_at: DateTime<Utc>,
}

pub async fn fetch_item(db: &sqlx::PgPool, id: Uuid) -> ApiResult<Option<ItemRow>> {
    Ok(sqlx::query_as!(
        ItemRow,
        r#"SELECT id, source_id, parent_id, kind AS "kind: ItemKind", name, key, label AS "label: Label",
                  size_bytes, etag, modified_at
           FROM items WHERE id = $1 AND deleted_at IS NULL"#,
        id
    )
    .fetch_optional(db)
    .await?)
}

/// Live item rows for many ids in one query (order not preserved; missing or trashed ids are absent).
pub async fn fetch_items(db: &sqlx::PgPool, ids: &[Uuid]) -> ApiResult<HashMap<Uuid, ItemRow>> {
    let rows = sqlx::query_as!(
        ItemRow,
        r#"SELECT id, source_id, parent_id, kind AS "kind: ItemKind", name, key, label AS "label: Label",
                  size_bytes, etag, modified_at
           FROM items WHERE id = ANY($1) AND deleted_at IS NULL"#,
        ids
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.id, r)).collect())
}

pub fn target_for(snap: &Snapshot, it: &ItemRow) -> Option<Target> {
    match it.kind {
        ItemKind::Folder => snap.folder_idx.get(&it.id).map(|&f| Target { folder: f, file: None }),
        ItemKind::File => {
            let f = *snap.folder_idx.get(&it.parent_id?)?;
            Some(Target { folder: f, file: Some((it.id, it.label)) })
        }
    }
}

pub fn path_of(snap: &Snapshot, it: &ItemRow, t: Target) -> String {
    match it.kind {
        ItemKind::Folder => snap.folders[t.folder as usize].path.clone(),
        ItemKind::File => child_path(&snap.folders[t.folder as usize].path, &it.name),
    }
}

pub fn label_state(snap: &Snapshot, t: Target) -> LabelState {
    let folder = &snap.folders[t.folder as usize];
    let (own, effective) = match t.file {
        Some((_, own)) => (own, own.or(folder.eff_label)),
        None => (folder.own_label, folder.eff_label),
    };
    let inherited_from = if own.is_some() {
        None
    } else {
        folder.label_from.map(|f| ItemRef { id: snap.folders[f as usize].id, path: snap.folders[f as usize].path.clone() })
    };
    LabelState { effective, own, inherited_from }
}

pub fn summary(snap: &Snapshot, it: &ItemRow, t: Target) -> ItemSummary {
    let is_folder = it.kind == ItemKind::Folder;
    ItemSummary {
        id: it.id,
        kind: it.kind,
        name: it.name.clone(),
        path: path_of(snap, it, t),
        parent_id: it.parent_id,
        size_bytes: if is_folder { None } else { it.size_bytes },
        modified_at: it.modified_at,
        label: label_state(snap, t),
        access_count: snap.access_count(t),
        file_count: is_folder.then(|| snap.subtree_file_count(t.folder) as i64),
        has_children: is_folder.then(|| !snap.folders[t.folder as usize].children.is_empty()),
    }
}

/// Subject for an id, or 404.
pub fn subject(snap: &Snapshot, id: Uuid) -> ApiResult<Subject> {
    snap.subject(id).ok_or(ApiError::NotFound)
}

/// Everything a handler needs about one item for the caller: 404 unless the caller's subject has a role
/// on it (blocked items are reported as such by the handlers that care, see `require_reached`).
pub struct Seen {
    pub snap: Snapshot,
    pub item: ItemRow,
    pub target: Target,
    pub dec: Dec,
}

pub async fn see_item(state: &AppState, ctx: &Ctx, id: Uuid, extra_split: &[Uuid]) -> ApiResult<Seen> {
    let item = fetch_item(&state.db, id).await?.ok_or(ApiError::NotFound)?;
    let mut split = extra_split.to_vec();
    if item.kind == ItemKind::File {
        split.push(item.id);
    }
    let snap = Snapshot::load(&state.db, &split).await?;
    let target = target_for(&snap, &item).ok_or(ApiError::NotFound)?;
    let s = subject(&snap, ctx.subject_id())?;
    let dec = snap.item_dec(&s, target);
    if dec.role.is_none() {
        return Err(ApiError::NotFound);
    }
    Ok(Seen { snap, item, target, dec })
}

impl Seen {
    /// 404 when the caller is blocked from seeing the item at all (listing/detail semantics).
    pub fn require_reached(&self) -> ApiResult<()> {
        if self.dec.reached {
            Ok(())
        } else {
            Err(ApiError::NotFound)
        }
    }
    /// 403 blocked_by_label_rule when a rule blocks the caller; 403 forbidden when the role is too low.
    pub fn require_role(&self, min: Role) -> ApiResult<()> {
        if !self.dec.reached {
            let label = self.snap.target_label(self.target);
            let reason = self.dec.block.unwrap_or(BlockReason::OwnerLacksAccess);
            return Err(ApiError::blocked(reason.detail(label)));
        }
        if self.dec.role.is_some_and(|r| r >= min) {
            Ok(())
        } else {
            Err(ApiError::forbidden())
        }
    }
    pub fn path(&self) -> String {
        path_of(&self.snap, &self.item, self.target)
    }
}

/// Takes the org_state row lock and compares the caller's policy version (409 stale_policy).
pub async fn check_policy_version(tx: &mut sqlx::PgConnection, sent: Option<i64>) -> ApiResult<i64> {
    let now = sqlx::query_scalar!("SELECT policy_version FROM org_state FOR UPDATE").fetch_one(&mut *tx).await?;
    if let Some(v) = sent {
        if v != now {
            return Err(ApiError::StalePolicy { sent: v, now });
        }
    }
    Ok(now)
}

pub async fn policy_version(db: impl sqlx::PgExecutor<'_>) -> ApiResult<i64> {
    Ok(sqlx::query_scalar!("SELECT policy_version FROM org_state").fetch_one(db).await?)
}
