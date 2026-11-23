//! Files screen: item detail, children, preview, download, upload, new folder, rename, trash, label.

use std::cmp::Ordering;

use axum::body::Body;
use axum::extract::{Multipart, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use bytes::{Bytes, BytesMut};
use futures_util::TryStreamExt;
use serde::{Deserialize, Serialize};
use utoipa::IntoParams;
use uuid::Uuid;

use super::*;
use crate::audit;
use crate::auth::Ctx;
use crate::dto::{self, ItemDetail, ItemPage, NameRequest, NamedRef, SetLabelRequest, SetLabelResult, ShareLink, TrashRequest, UploadResult};
use crate::error::{is_unique_violation, Problem};
use crate::extract::{Json, Path, Query};
use crate::util::{self, content_disposition, decode_cursor, encode_cursor, like_escape, validate_name};

fn breadcrumb(snap: &Snapshot, t: Target, is_folder: bool) -> Vec<NamedRef> {
    let mut out = Vec::new();
    let mut cur = if is_folder { snap.folders[t.folder as usize].parent } else { Some(t.folder) };
    while let Some(f) = cur {
        let fo = &snap.folders[f as usize];
        if fo.parent.is_none() {
            break; // the source root is not part of the breadcrumb
        }
        out.push(NamedRef { id: fo.id, name: fo.name.clone() });
        cur = fo.parent;
    }
    out.reverse();
    out
}

pub async fn links_of(state: &AppState, snap: &Snapshot, item: Uuid) -> ApiResult<Vec<ShareLink>> {
    let rows = sqlx::query!(
        r#"SELECT id, access AS "access: LinkAccess", token_prefix, expires_at, created_at, revoked_at
           FROM share_links WHERE item_id = $1 ORDER BY created_at DESC"#,
        item
    )
    .fetch_all(&state.db)
    .await?;
    let now = chrono::Utc::now();
    Ok(rows
        .into_iter()
        .map(|r| {
            let (status, blocked_by) = snap.link_status(item, r.expires_at, r.revoked_at.is_some(), now);
            ShareLink {
                id: r.id,
                access: r.access,
                token_prefix: r.token_prefix,
                url: None,
                status: status.into(),
                blocked_by,
                expires_at: r.expires_at,
                created_at: r.created_at,
            }
        })
        .collect())
}

#[utoipa::path(get, path = "/items/{item_id}", operation_id = "getItem", params(("item_id" = Uuid, Path)),
    responses((status = 200, body = ItemDetail), (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn get_item(State(state): State<AppState>, ctx: Ctx, Path(item_id): Path<Uuid>) -> ApiResult<axum::Json<ItemDetail>> {
    let seen = see_item(&state, &ctx, item_id, &[]).await?;
    seen.require_reached()?;
    let is_folder = seen.item.kind == ItemKind::Folder;
    let is_root = seen.item.parent_id.is_none();
    let role = seen.dec.effective_role();
    let mut can: Vec<String> = Vec::new();
    let has = |r: Role| role.is_some_and(|x| x >= r);
    if has(Role::Previewer) {
        can.push("preview".into());
    }
    if has(Role::Viewer) && !is_folder {
        can.push("download".into());
    }
    let read_only = ctx.view_as.is_some();
    if !read_only {
        if has(Role::Editor) && is_folder {
            can.push("upload".into());
        }
        if has(Role::Editor) && !is_root {
            can.push("rename".into());
            can.push("trash".into());
        }
        if has(Role::Manager) {
            can.extend(["share", "set_label", "manage_links"].map(String::from));
        }
    }
    let links = if has(Role::Manager) { links_of(&state, &seen.snap, item_id).await? } else { Vec::new() };
    Ok(axum::Json(ItemDetail {
        summary: summary(&seen.snap, &seen.item, seen.target),
        breadcrumb: breadcrumb(&seen.snap, seen.target, is_folder),
        my_role: role,
        can,
        read_only_reason: read_only.then(|| "Read-only while viewing as someone else".to_string()),
        links,
    }))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ChildrenQuery {
    pub kind: Option<String>,
    /// Case-insensitive substring filter on name.
    pub q: Option<String>,
    pub sort: Option<String>,
    pub cursor: Option<String>,
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct SortKey {
    s: String,
    g: u8,
    n: i64,
    t: String,
    m: String,
    i: Uuid,
}

fn cmp_keys(a: &SortKey, b: &SortKey, desc: bool) -> Ordering {
    let primary = a.n.cmp(&b.n).then_with(|| a.t.cmp(&b.t));
    a.g.cmp(&b.g)
        .then(if desc { primary.reverse() } else { primary })
        .then_with(|| a.m.cmp(&b.m))
        .then(a.i.cmp(&b.i))
}

/// Folders where the subject reaches something in the subtree (so guests can navigate down to a grant).
pub fn traversable(snap: &Snapshot, s: &Subject) -> (Vec<bool>, crate::engine::Eval) {
    let ev = snap.evaluate(s);
    let n = snap.folders.len();
    let mut r = vec![false; n];
    for i in (0..n).rev() {
        let fo = &snap.folders[i];
        let here = snap.decide(s, ev.roles[i], fo.eff_label, i as u32).reached || snap.direct_cells(i as u32).any(|c| ev.cells[c].reached);
        r[i] |= here;
        if r[i] {
            if let Some(p) = fo.parent {
                r[p as usize] = true;
            }
        }
    }
    (r, ev)
}

#[utoipa::path(get, path = "/items/{item_id}/children", operation_id = "listChildren",
    params(("item_id" = Uuid, Path), ChildrenQuery),
    responses((status = 200, body = ItemPage), (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn list_children(
    State(state): State<AppState>,
    ctx: Ctx,
    Path(item_id): Path<Uuid>,
    Query(q): Query<ChildrenQuery>,
) -> ApiResult<axum::Json<ItemPage>> {
    let kind = q.kind.as_deref().unwrap_or("all");
    if !matches!(kind, "all" | "folder" | "file") {
        return Err(ApiError::validation("kind must be all, folder or file."));
    }
    let sort = q.sort.clone().unwrap_or_else(|| "name".into());
    let (desc, field) = match sort.strip_prefix('-') {
        Some(f) => (true, f.to_string()),
        None => (false, sort.clone()),
    };
    if !matches!(field.as_str(), "name" | "size" | "modified" | "label") {
        return Err(ApiError::validation("sort must be name, size, modified or label (prefix - for descending)."));
    }
    let limit = q.limit.unwrap_or(100);
    if !(1..=200).contains(&limit) {
        return Err(ApiError::validation("limit must be between 1 and 200."));
    }
    if q.q.as_ref().is_some_and(|s| s.chars().count() > 100) {
        return Err(ApiError::validation("q is limited to 100 characters."));
    }
    let after: Option<SortKey> = match &q.cursor {
        Some(c) if c.len() > 512 => return Err(ApiError::validation("Invalid cursor.")),
        Some(c) => {
            let k: SortKey = decode_cursor(c)?;
            if k.s != sort {
                return Err(ApiError::validation("The cursor belongs to a different sort."));
            }
            Some(k)
        }
        None => None,
    };

    let folder = fetch_item(&state.db, item_id).await?.ok_or(ApiError::NotFound)?;
    if folder.kind != ItemKind::Folder {
        return Err(ApiError::validation("Only folders have children."));
    }
    let snap = Snapshot::load(&state.db, &[]).await?;
    let t = target_for(&snap, &folder).ok_or(ApiError::NotFound)?;
    let s = subject(&snap, ctx.subject_id())?;
    let (trav, _ev) = traversable(&snap, &s);
    if !trav[t.folder as usize] {
        return Err(ApiError::NotFound);
    }
    let kind_filter = (kind != "all").then(|| kind.to_string());
    let name_filter = q.q.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(|s| format!("%{}%", like_escape(&s.to_lowercase())));
    let rows = sqlx::query_as!(
        ItemRow,
        r#"SELECT id, source_id, parent_id, kind AS "kind: ItemKind", name, key, label AS "label: Label",
                  size_bytes, etag, modified_at
           FROM items
           WHERE parent_id = $1 AND deleted_at IS NULL
             AND ($2::text IS NULL OR kind::text = $2)
             AND ($3::text IS NULL OR lower(name) LIKE $3 ESCAPE '\')"#,
        item_id,
        kind_filter,
        name_filter
    )
    .fetch_all(&state.db)
    .await?;

    let mut visible: Vec<(SortKey, ItemRow, Target)> = Vec::new();
    for r in rows {
        let ct = match r.kind {
            ItemKind::Folder => match snap.folder_idx.get(&r.id) {
                Some(&f) => Target { folder: f, file: None },
                None => continue,
            },
            ItemKind::File => Target { folder: t.folder, file: Some((r.id, r.label)) },
        };
        let ok = match r.kind {
            ItemKind::Folder => trav[ct.folder as usize],
            ItemKind::File => snap.item_dec(&s, ct).reached,
        };
        if !ok {
            continue;
        }
        let label = snap.target_label(ct);
        let (n, tkey) = match field.as_str() {
            "size" => (r.size_bytes.unwrap_or(0), String::new()),
            "modified" => (r.modified_at.timestamp_micros(), String::new()),
            "label" => (label.map(|l| l.idx() as i64).unwrap_or(9), String::new()),
            _ => (0, r.name.to_lowercase()),
        };
        let key = SortKey {
            s: sort.clone(),
            g: if r.kind == ItemKind::Folder { 0 } else { 1 },
            n,
            t: tkey,
            m: r.name.to_lowercase(),
            i: r.id,
        };
        visible.push((key, r, ct));
    }
    visible.sort_by(|a, b| cmp_keys(&a.0, &b.0, desc));
    let start = match &after {
        Some(k) => visible.iter().position(|v| cmp_keys(&v.0, k, desc) == Ordering::Greater).unwrap_or(visible.len()),
        None => 0,
    };
    let page: Vec<&(SortKey, ItemRow, Target)> = visible[start..].iter().take(limit as usize).collect();
    let next_cursor = if start + page.len() < visible.len() { page.last().map(|v| encode_cursor(&v.0)) } else { None };
    let items = page.iter().map(|(_, r, ct)| summary(&snap, r, *ct)).collect();
    Ok(axum::Json(ItemPage { items, next_cursor }))
}

#[utoipa::path(get, path = "/items/{item_id}/preview", operation_id = "previewItem", params(("item_id" = Uuid, Path)),
    responses((status = 200, body = dto::Preview), (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn preview_item(State(state): State<AppState>, ctx: Ctx, Path(item_id): Path<Uuid>) -> ApiResult<axum::Json<dto::Preview>> {
    let seen = see_item(&state, &ctx, item_id, &[]).await?;
    seen.require_role(Role::Previewer)?;
    if seen.item.kind == ItemKind::Folder {
        return Ok(axum::Json(dto::Preview { item_id, kind: "none".into(), text: None, truncated: false }));
    }
    let r = sqlx::query!("SELECT text_content, text_truncated FROM items WHERE id = $1", item_id).fetch_one(&state.db).await?;
    let kind = util::preview_kind(&seen.item.name);
    let (text, truncated) = if kind == "none" { (None, false) } else { (r.text_content, r.text_truncated) };
    Ok(axum::Json(dto::Preview { item_id, kind: kind.into(), text, truncated }))
}

async fn audit_blocked(state: &AppState, ctx: &Ctx, seen: &Seen, what: &str) -> ApiResult<()> {
    let label = seen.snap.target_label(seen.target);
    let reason = seen.dec.block.unwrap_or(BlockReason::OwnerLacksAccess);
    let path = seen.path();
    audit::record(
        &state.db,
        audit::Event {
            actor_id: Some(ctx.user.id),
            actor_display: Some(&ctx.user.name),
            action: "access.blocked",
            target_kind: "item",
            target_id: Some(seen.item.id),
            target_display: &path,
            summary: format!("Blocked {what} of {path}: {}", reason.detail(label)),
            detail: serde_json::json!({"reason": reason, "label": label, "viewing_as": ctx.view_as}),
        },
    )
    .await
}

/// Streams an object as an attachment, never rendered inline by the browser.
pub async fn stream_file(state: &AppState, item: &ItemRow) -> ApiResult<Response> {
    let st = state.storage(item.source_id)?;
    let (info, stream) = st.get(&item.key).await?;
    if info.etag.is_some() && item.etag.is_some() && info.etag != item.etag {
        return Err(ApiError::StorageChanged);
    }
    let mut resp = Response::new(Body::from_stream(stream.map_err(std::io::Error::other)));
    let h = resp.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));
    h.insert(header::CONTENT_LENGTH, HeaderValue::from(info.size));
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("default-src 'none'; sandbox"));
    if let Ok(v) = HeaderValue::from_str(&content_disposition(&item.name)) {
        h.insert(header::CONTENT_DISPOSITION, v);
    }
    Ok(resp)
}

#[utoipa::path(get, path = "/items/{item_id}/content", operation_id = "downloadItem", params(("item_id" = Uuid, Path)),
    responses((status = 200, description = "Bytes streamed from the source.", content_type = "application/octet-stream"),
        (status = 409, body = Problem, content_type = "application/problem+json"),
        (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn download_item(State(state): State<AppState>, ctx: Ctx, Path(item_id): Path<Uuid>) -> ApiResult<Response> {
    let seen = see_item(&state, &ctx, item_id, &[]).await?;
    if seen.item.kind != ItemKind::File {
        return Err(ApiError::validation("Only files can be downloaded."));
    }
    if !seen.dec.reached {
        audit_blocked(&state, &ctx, &seen, "download").await?;
    }
    seen.require_role(Role::Viewer)?;
    let resp = stream_file(&state, &seen.item).await?;
    let path = seen.path();
    audit::record(
        &state.db,
        audit::Event {
            actor_id: Some(ctx.user.id),
            actor_display: Some(&ctx.user.name),
            action: "item.download",
            target_kind: "item",
            target_id: Some(item_id),
            target_display: &path,
            summary: format!("{} downloaded {path}", ctx.user.name),
            detail: serde_json::json!({"size_bytes": seen.item.size_bytes, "viewing_as": ctx.view_as}),
        },
    )
    .await?;
    Ok(resp)
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct UploadQuery {
    /// rename appends " (1)", " (2)"; fail returns 409 name_taken and writes nothing.
    pub on_conflict: Option<String>,
}

/// (id, name, key, object info, sha256, extracted text) of an object written by an upload.
type Written = (Uuid, String, String, crate::storage::ObjectInfo, Vec<u8>, Option<(String, bool)>);

fn numbered(name: &str, n: u32) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => format!("{stem} ({n}).{ext}"),
        _ => format!("{name} ({n})"),
    }
}

fn mb(n: usize) -> String {
    format!("{:.1} MB", n as f64 / (1024.0 * 1024.0))
}

async fn sibling_names(state: &AppState, parent: Uuid) -> ApiResult<std::collections::HashSet<String>> {
    Ok(sqlx::query_scalar!("SELECT lower(name) AS \"n!\" FROM items WHERE parent_id = $1 AND deleted_at IS NULL", parent)
        .fetch_all(&state.db)
        .await?
        .into_iter()
        .collect())
}

#[utoipa::path(post, path = "/items/{item_id}/files", operation_id = "uploadFiles",
    params(("item_id" = Uuid, Path), UploadQuery),
    request_body(content = dto::UploadRequest, content_type = "multipart/form-data"),
    responses((status = 201, body = UploadResult),
        (status = 409, body = Problem, content_type = "application/problem+json"),
        (status = 413, body = Problem, content_type = "application/problem+json"),
        (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn upload_files(
    State(state): State<AppState>,
    ctx: Ctx,
    Path(item_id): Path<Uuid>,
    Query(q): Query<UploadQuery>,
    multipart: Result<Multipart, axum::extract::multipart::MultipartRejection>,
) -> ApiResult<Response> {
    ctx.require_write()?;
    let fail_on_conflict = match q.on_conflict.as_deref() {
        None | Some("rename") => false,
        Some("fail") => true,
        Some(_) => return Err(ApiError::validation("on_conflict must be rename or fail.")),
    };
    let seen = see_item(&state, &ctx, item_id, &[]).await?;
    if seen.item.kind != ItemKind::Folder {
        return Err(ApiError::validation("Upload into a folder."));
    }
    seen.require_role(Role::Editor)?;
    let mut multipart = multipart.map_err(|e| ApiError::Validation(e.body_text()))?;
    let mp_err = |e: axum::extract::multipart::MultipartError| {
        if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
            ApiError::PayloadTooLarge("The upload is over 100 MB. Upload fewer files at once.".into())
        } else {
            ApiError::Validation(e.body_text())
        }
    };
    let mut files: Vec<(String, Bytes)> = Vec::new();
    let mut total = 0usize;
    while let Some(mut field) = multipart.next_field().await.map_err(mp_err)? {
        if !matches!(field.name(), Some("files") | Some("files[]")) {
            continue;
        }
        let name = field.file_name().map(|n| n.rsplit(['/', '\\']).next().unwrap_or(n).to_string()).unwrap_or_default();
        validate_name(&name)?;
        let mut buf = BytesMut::new();
        while let Some(chunk) = field.chunk().await.map_err(mp_err)? {
            buf.extend_from_slice(&chunk);
            total += chunk.len();
            if buf.len() > MAX_FILE_BYTES {
                return Err(ApiError::PayloadTooLarge(format!("{name} is over {}. The limit is 25 MB per file.", mb(buf.len()))));
            }
            if total > MAX_UPLOAD_BYTES {
                return Err(ApiError::PayloadTooLarge("The upload is over 100 MB. Upload fewer files at once.".into()));
            }
        }
        files.push((name, buf.freeze()));
        if files.len() > 50 {
            return Err(ApiError::validation("Upload at most 50 files at once."));
        }
    }
    if files.is_empty() {
        return Err(ApiError::validation("Add at least one file in the files field."));
    }

    let mut taken = sibling_names(&state, item_id).await?;
    for (name, _) in files.iter_mut() {
        if taken.contains(&name.to_lowercase()) {
            if fail_on_conflict {
                return Err(ApiError::NameTaken(format!("{name} already exists in this folder.")));
            }
            let mut n = 1;
            while taken.contains(&numbered(name, n).to_lowercase()) {
                n += 1;
            }
            *name = numbered(name, n);
        }
        taken.insert(name.to_lowercase());
    }

    let st = state.storage(seen.item.source_id)?;
    let folder_path = seen.path();
    let mut written: Vec<Written> = Vec::new();
    for (name, data) in &files {
        let key = format!("{}{}", seen.item.key, name);
        let hash = util::sha256(data);
        let text = util::extract_text(name, data);
        match st.put(&key, data.clone()).await {
            Ok(info) => written.push((Uuid::new_v4(), name.clone(), key, info, hash, text)),
            Err(e) => {
                for w in &written {
                    let _ = st.delete(&w.2).await;
                }
                return Err(e);
            }
        }
    }
    let res: ApiResult<()> = async {
        let mut tx = state.db.begin().await?;
        for (id, name, key, info, hash, text) in &written {
            let (txt, trunc) = match text {
                Some((t, tr)) => (Some(t.clone()), *tr),
                None => (None, false),
            };
            sqlx::query!(
                "INSERT INTO items (id, source_id, parent_id, kind, name, key, size_bytes, mime, etag, content_hash,
                                    text_content, text_truncated, modified_at, indexed_at, created_by)
                 VALUES ($1, $2, $3, 'file', $4, $5, $6, $7, $8, $9, $10, $11, $12, now(), $13)",
                id,
                seen.item.source_id,
                item_id,
                name,
                key,
                info.size as i64,
                util::mime_for(name),
                info.etag,
                hash,
                txt,
                trunc,
                info.modified,
                ctx.user.id
            )
            .execute(&mut *tx)
            .await
            .map_err(|e| if is_unique_violation(&e, None) { ApiError::NameTaken(format!("{name} already exists in this folder.")) } else { e.into() })?;
            let path = util::child_path(&folder_path, name);
            audit::record(
                &mut *tx,
                audit::Event {
                    actor_id: Some(ctx.user.id),
                    actor_display: Some(&ctx.user.name),
                    action: "item.upload",
                    target_kind: "item",
                    target_id: Some(*id),
                    target_display: &path,
                    summary: format!("{} uploaded {path}", ctx.user.name),
                    detail: serde_json::json!({"size_bytes": info.size}),
                },
            )
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }
    .await;
    if let Err(e) = res {
        for w in &written {
            let _ = st.delete(&w.2).await;
        }
        return Err(e);
    }
    let ids: Vec<Uuid> = written.iter().map(|w| w.0).collect();
    let rows = fetch_items(&state.db, &ids).await?;
    let mut items = Vec::new();
    for id in &ids {
        if let Some(row) = rows.get(id) {
            let t = Target { folder: seen.target.folder, file: Some((row.id, row.label)) };
            items.push(summary(&seen.snap, row, t));
        }
    }
    Ok((StatusCode::CREATED, axum::Json(UploadResult { items })).into_response())
}

#[utoipa::path(post, path = "/items/{item_id}/folders", operation_id = "createFolder", params(("item_id" = Uuid, Path)),
    request_body = NameRequest,
    responses((status = 201, body = dto::ItemSummary),
        (status = 409, body = Problem, content_type = "application/problem+json"),
        (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn create_folder(
    State(state): State<AppState>,
    ctx: Ctx,
    Path(item_id): Path<Uuid>,
    Json(body): Json<NameRequest>,
) -> ApiResult<Response> {
    ctx.require_write()?;
    validate_name(&body.name)?;
    let seen = see_item(&state, &ctx, item_id, &[]).await?;
    if seen.item.kind != ItemKind::Folder {
        return Err(ApiError::validation("Create folders inside a folder."));
    }
    seen.require_role(Role::Editor)?;
    if sibling_names(&state, item_id).await?.contains(&body.name.to_lowercase()) {
        return Err(ApiError::NameTaken(format!("{} already exists in this folder.", body.name)));
    }
    let key = format!("{}{}/", seen.item.key, body.name);
    let st = state.storage(seen.item.source_id)?;
    st.create_folder(&key).await?;
    let path = util::child_path(&seen.path(), &body.name);
    let mut tx = state.db.begin().await?;
    let row = sqlx::query!(
        "INSERT INTO items (source_id, parent_id, kind, name, key, created_by) VALUES ($1, $2, 'folder', $3, $4, $5)
         RETURNING id, modified_at",
        seen.item.source_id,
        item_id,
        body.name,
        key,
        ctx.user.id
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| if is_unique_violation(&e, None) { ApiError::NameTaken(format!("{} already exists in this folder.", body.name)) } else { e.into() })?;
    audit::record(
        &mut *tx,
        audit::Event {
            actor_id: Some(ctx.user.id),
            actor_display: Some(&ctx.user.name),
            action: "item.create_folder",
            target_kind: "item",
            target_id: Some(row.id),
            target_display: &path,
            summary: format!("{} created folder {path}", ctx.user.name),
            detail: serde_json::json!({}),
        },
    )
    .await?;
    tx.commit().await?;
    let parent = &seen.snap.folders[seen.target.folder as usize];
    let label = dto::LabelState {
        effective: parent.eff_label,
        own: None,
        inherited_from: parent.label_from.map(|f| dto::ItemRef { id: seen.snap.folders[f as usize].id, path: seen.snap.folders[f as usize].path.clone() }),
    };
    let out = dto::ItemSummary {
        id: row.id,
        kind: ItemKind::Folder,
        name: body.name.clone(),
        path,
        parent_id: Some(item_id),
        size_bytes: None,
        modified_at: row.modified_at,
        label,
        access_count: seen.snap.access_count(seen.target),
        file_count: Some(0),
        has_children: Some(false),
    };
    Ok((StatusCode::CREATED, axum::Json(out)).into_response())
}

#[utoipa::path(patch, path = "/items/{item_id}", operation_id = "renameItem", params(("item_id" = Uuid, Path)),
    request_body = NameRequest,
    responses((status = 200, body = dto::ItemSummary),
        (status = 409, body = Problem, content_type = "application/problem+json"),
        (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn rename_item(
    State(state): State<AppState>,
    ctx: Ctx,
    Path(item_id): Path<Uuid>,
    Json(body): Json<NameRequest>,
) -> ApiResult<axum::Json<dto::ItemSummary>> {
    ctx.require_write()?;
    validate_name(&body.name)?;
    let seen = see_item(&state, &ctx, item_id, &[]).await?;
    seen.require_role(Role::Editor)?;
    let Some(parent_id) = seen.item.parent_id else {
        return Err(ApiError::Forbidden("The source root cannot be renamed.".into()));
    };
    let old_path = seen.path();
    if body.name != seen.item.name {
        let clash = sqlx::query_scalar!(
            "SELECT EXISTS (SELECT 1 FROM items WHERE parent_id = $1 AND deleted_at IS NULL AND lower(name) = lower($2) AND id <> $3) AS \"e!\"",
            parent_id,
            body.name,
            item_id
        )
        .fetch_one(&state.db)
        .await?;
        if clash {
            return Err(ApiError::NameTaken(format!("{} already exists in this folder.", body.name)));
        }
        let is_folder = seen.item.kind == ItemKind::Folder;
        let old_key = seen.item.key.clone();
        let base = old_key.trim_end_matches('/');
        let parent_key = match base.rsplit_once('/') {
            Some((p, _)) => format!("{p}/"),
            None => String::new(),
        };
        let new_key = format!("{parent_key}{}{}", body.name, if is_folder { "/" } else { "" });
        let folder = &seen.snap.folders[seen.target.folder as usize];
        let parent_path = match (is_folder, folder.parent) {
            (true, Some(p)) => seen.snap.folders[p as usize].path.clone(),
            _ => folder.path.clone(),
        };
        let st = state.storage(seen.item.source_id)?;
        st.rename(&old_key, &new_key).await?;
        let db_res: ApiResult<()> = async {
            let mut tx = state.db.begin().await?;
            sqlx::query!("UPDATE items SET name = $2, key = $3 WHERE id = $1", item_id, body.name, new_key)
                .execute(&mut *tx)
                .await?;
            if is_folder {
                sqlx::query!(
                    "UPDATE items SET key = $2 || substr(key, length($1) + 1)
                     WHERE source_id = $3 AND deleted_at IS NULL AND id <> $4 AND starts_with(key, $1)",
                    old_key,
                    new_key,
                    seen.item.source_id,
                    item_id
                )
                .execute(&mut *tx)
                .await?;
            }
            let new_path = util::child_path(&parent_path, &body.name);
            audit::record(
                &mut *tx,
                audit::Event {
                    actor_id: Some(ctx.user.id),
                    actor_display: Some(&ctx.user.name),
                    action: "item.rename",
                    target_kind: "item",
                    target_id: Some(item_id),
                    target_display: &new_path,
                    summary: format!("{} renamed {old_path} to {}", ctx.user.name, body.name),
                    detail: serde_json::json!({"from": seen.item.name, "to": body.name}),
                },
            )
            .await?;
            tx.commit().await?;
            Ok(())
        }
        .await;
        if let Err(e) = db_res {
            let _ = st.rename(&new_key, &old_key).await;
            return Err(e);
        }
        if !st.rename_keeps_etags() {
            // Copy-based backends (S3) may assign new etags; record them so downloads keep working.
            let moved = sqlx::query!(
                "SELECT id, key FROM items WHERE source_id = $1 AND kind = 'file' AND deleted_at IS NULL AND (id = $2 OR ($3::text IS NOT NULL AND starts_with(key, $3)))",
                seen.item.source_id,
                item_id,
                is_folder.then(|| new_key.clone())
            )
            .fetch_all(&state.db)
            .await?;
            let (mut ids, mut etags) = (Vec::new(), Vec::new());
            for m in moved {
                if let Ok(info) = st.head(&m.key).await {
                    ids.push(m.id);
                    etags.push(info.etag);
                }
            }
            sqlx::query!(
                "UPDATE items i SET etag = u.etag FROM unnest($1::uuid[], $2::text[]) AS u(id, etag) WHERE i.id = u.id",
                &ids,
                &etags as &[Option<String>]
            )
            .execute(&state.db)
            .await?;
        }
    }
    let item = fetch_item(&state.db, item_id).await?.ok_or(ApiError::NotFound)?;
    let snap = Snapshot::load(&state.db, &[item_id]).await?;
    let t = target_for(&snap, &item).ok_or(ApiError::NotFound)?;
    Ok(axum::Json(summary(&snap, &item, t)))
}

#[utoipa::path(post, path = "/items/trash", operation_id = "trashItems", request_body = TrashRequest,
    responses((status = 204, description = "Moved to trash."), (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn trash_items(State(state): State<AppState>, ctx: Ctx, Json(body): Json<TrashRequest>) -> ApiResult<StatusCode> {
    ctx.require_write()?;
    if body.item_ids.is_empty() || body.item_ids.len() > 200 {
        return Err(ApiError::validation("Send 1 to 200 item ids."));
    }
    let snap = Snapshot::load(&state.db, &body.item_ids).await?;
    let s = subject(&snap, ctx.subject_id())?;
    let mut paths = Vec::new();
    let found = fetch_items(&state.db, &body.item_ids).await?;
    for id in &body.item_ids {
        let it = found.get(id).ok_or(ApiError::NotFound)?.clone();
        let t = target_for(&snap, &it).ok_or(ApiError::NotFound)?;
        let d = snap.item_dec(&s, t);
        if d.role.is_none() {
            return Err(ApiError::NotFound);
        }
        if it.parent_id.is_none() {
            return Err(ApiError::Forbidden("The source root cannot be trashed.".into()));
        }
        if !d.reached || d.effective_role() < Some(Role::Editor) {
            return Err(ApiError::Forbidden(format!("You need Editor on {} to delete it.", path_of(&snap, &it, t))));
        }
        paths.push((it.id, path_of(&snap, &it, t)));
    }
    let mut tx = state.db.begin().await?;
    sqlx::query!(
        "WITH RECURSIVE t AS (
             SELECT id FROM items WHERE id = ANY($1) AND deleted_at IS NULL
             UNION SELECT i.id FROM items i JOIN t ON i.parent_id = t.id WHERE i.deleted_at IS NULL)
         UPDATE items SET deleted_at = now(), deleted_reason = 'trashed' WHERE id IN (SELECT id FROM t)",
        &body.item_ids
    )
    .execute(&mut *tx)
    .await?;
    for (id, path) in &paths {
        audit::record(
            &mut *tx,
            audit::Event {
                actor_id: Some(ctx.user.id),
                actor_display: Some(&ctx.user.name),
                action: "item.trash",
                target_kind: "item",
                target_id: Some(*id),
                target_display: path,
                summary: format!("{} moved {path} to trash", ctx.user.name),
                detail: serde_json::json!({}),
            },
        )
        .await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(put, path = "/items/{item_id}/label", operation_id = "setItemLabel", params(("item_id" = Uuid, Path)),
    request_body = SetLabelRequest,
    responses((status = 200, body = SetLabelResult),
        (status = 409, body = Problem, content_type = "application/problem+json"),
        (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn set_item_label(
    State(state): State<AppState>,
    ctx: Ctx,
    Path(item_id): Path<Uuid>,
    Json(body): Json<SetLabelRequest>,
) -> ApiResult<axum::Json<SetLabelResult>> {
    ctx.require_write()?;
    let seen = see_item(&state, &ctx, item_id, &[]).await?;
    seen.require_role(Role::Manager)?;
    let path = seen.path();
    let mut tx = state.db.begin().await?;
    check_policy_version(&mut tx, body.if_policy_version).await?;
    let label_text = body.label.map(Label::as_str);
    sqlx::query!("UPDATE items SET label = $2::text::label_name WHERE id = $1", item_id, label_text)
        .execute(&mut *tx)
        .await?;
    let (action, summary_text) = match body.label {
        Some(l) => ("label.set", format!("{} labeled {path} {}", ctx.user.name, l.title())),
        None => ("label.clear", format!("{} cleared the label on {path}", ctx.user.name)),
    };
    audit::record(
        &mut *tx,
        audit::Event {
            actor_id: Some(ctx.user.id),
            actor_display: Some(&ctx.user.name),
            action,
            target_kind: "item",
            target_id: Some(item_id),
            target_display: &path,
            summary: summary_text,
            detail: serde_json::json!({"from": seen.item.label, "to": body.label}),
        },
    )
    .await?;
    tx.commit().await?;
    let item = fetch_item(&state.db, item_id).await?.ok_or(ApiError::NotFound)?;
    let snap = Snapshot::load(&state.db, &[item_id]).await?;
    let t = target_for(&snap, &item).ok_or(ApiError::NotFound)?;
    Ok(axum::Json(SetLabelResult { policy_version: snap.policy_version, item: summary(&snap, &item, t) }))
}
