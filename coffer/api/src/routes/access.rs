//! Access tab, grants, share links (create, revoke, open).

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::Utc;
use uuid::Uuid;

use super::meta::principal_ref;
use super::*;
use crate::audit;
use crate::auth::{Ctx, MaybeUser};
use crate::dto::{AccessEntry, AccessList, CreateGrantRequest, CreateLinkRequest, Grant, ShareLink};
use crate::engine::block_of;
use crate::error::Problem;
use crate::extract::{Json, Path};
use crate::util::{new_link_token, sha256};

#[utoipa::path(get, path = "/items/{item_id}/access", operation_id = "getItemAccess", params(("item_id" = Uuid, Path)),
    responses((status = 200, body = AccessList), (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn get_item_access(State(state): State<AppState>, ctx: Ctx, Path(item_id): Path<Uuid>) -> ApiResult<axum::Json<AccessList>> {
    let seen = see_item(&state, &ctx, item_id, &[]).await?;
    seen.require_reached()?;
    let snap = &seen.snap;
    let entries = snap
        .access_list(item_id, seen.target)
        .into_iter()
        .filter_map(|r| {
            Some(AccessEntry {
                principal: principal_ref(snap, r.principal)?,
                role: r.role,
                source: r.source.into(),
                why: r.why,
                granted_on: r.granted_on.map(|g| snap.item_ref(g)),
                grant_id: r.grant_id,
                blocked: r.block,
            })
        })
        .collect();
    Ok(axum::Json(AccessList { item_id, entries }))
}

#[utoipa::path(post, path = "/grants", operation_id = "createGrant", request_body = CreateGrantRequest,
    responses((status = 201, body = Grant),
        (status = 409, body = Problem, content_type = "application/problem+json"),
        (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn create_grant(State(state): State<AppState>, ctx: Ctx, Json(body): Json<CreateGrantRequest>) -> ApiResult<Response> {
    ctx.require_write()?;
    let seen = see_item(&state, &ctx, body.item_id, &[]).await?;
    seen.require_role(Role::Manager)?;
    let p = seen.snap.principals.get(&body.principal_id).ok_or_else(|| ApiError::validation("Unknown principal."))?;
    let kind = match p.kind {
        PrincipalKind::User => "user",
        PrincipalKind::Group => "group",
        PrincipalKind::Agent => return Err(ApiError::validation("Agents get reach through their owner and scope, never grants.")),
    };
    let path = seen.path();
    let pname = p.name.clone();
    let mut tx = state.db.begin().await?;
    check_policy_version(&mut tx, body.if_policy_version).await?;
    let row = sqlx::query!(
        r#"INSERT INTO grants (principal_id, principal_kind, item_id, role, created_by)
           VALUES ($1, $2::text::principal_kind, $3, $4::text::grant_role, $5)
           ON CONFLICT (principal_id, item_id) DO UPDATE SET role = EXCLUDED.role, updated_at = now()
           RETURNING id, (xmax = 0) AS "inserted!""#,
        body.principal_id,
        kind,
        body.item_id,
        body.role.as_str(),
        ctx.user.id
    )
    .fetch_one(&mut *tx)
    .await?;
    let action = if row.inserted { "grant.create" } else { "grant.update" };
    audit::record(
        &mut *tx,
        audit::Event {
            actor_id: Some(ctx.user.id),
            actor_display: Some(&ctx.user.name),
            action,
            target_kind: "item",
            target_id: Some(body.item_id),
            target_display: &path,
            summary: format!("Granted {} on {path} to {pname}", body.role.title()),
            detail: serde_json::json!({"principal": pname, "principal_id": body.principal_id, "role": body.role, "grant_id": row.id}),
        },
    )
    .await?;
    tx.commit().await?;
    let pv = policy_version(&state.db).await?;
    let out = Grant {
        id: row.id,
        principal: principal_ref(&seen.snap, body.principal_id).ok_or(ApiError::NotFound)?,
        item: crate::dto::ItemRef { id: body.item_id, path },
        role: body.role,
        policy_version: pv,
    };
    Ok((StatusCode::CREATED, axum::Json(out)).into_response())
}

#[utoipa::path(delete, path = "/grants/{grant_id}", operation_id = "deleteGrant", params(("grant_id" = Uuid, Path)),
    responses((status = 204, description = "Removed."), (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn delete_grant(State(state): State<AppState>, ctx: Ctx, Path(grant_id): Path<Uuid>) -> ApiResult<StatusCode> {
    ctx.require_write()?;
    let g = sqlx::query!(
        r#"SELECT g.item_id, g.principal_id, g.role AS "role: Role", p.name FROM grants g JOIN principals p ON p.id = g.principal_id WHERE g.id = $1"#,
        grant_id
    )
    .fetch_optional(&state.db)
    .await?
    .ok_or(ApiError::NotFound)?;
    let seen = see_item(&state, &ctx, g.item_id, &[]).await?;
    seen.require_role(Role::Manager)?;
    let path = seen.path();
    let mut tx = state.db.begin().await?;
    sqlx::query!("DELETE FROM grants WHERE id = $1", grant_id).execute(&mut *tx).await?;
    audit::record(
        &mut *tx,
        audit::Event {
            actor_id: Some(ctx.user.id),
            actor_display: Some(&ctx.user.name),
            action: "grant.delete",
            target_kind: "item",
            target_id: Some(g.item_id),
            target_display: &path,
            summary: format!("Removed {}'s {} on {path}", g.name, g.role.title()),
            detail: serde_json::json!({"principal": g.name, "principal_id": g.principal_id, "role": g.role, "grant_id": grant_id}),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post, path = "/items/{item_id}/links", operation_id = "createLink", params(("item_id" = Uuid, Path)),
    request_body = CreateLinkRequest,
    responses((status = 201, body = ShareLink),
        (status = 409, body = Problem, content_type = "application/problem+json"),
        (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn create_link(
    State(state): State<AppState>,
    ctx: Ctx,
    Path(item_id): Path<Uuid>,
    Json(body): Json<CreateLinkRequest>,
) -> ApiResult<Response> {
    ctx.require_write()?;
    let seen = see_item(&state, &ctx, item_id, &[]).await?;
    seen.require_role(Role::Manager)?;
    if body.expires_at.is_some_and(|e| e <= Utc::now()) {
        return Err(ApiError::validation("expires_at must be in the future."));
    }
    let label = seen.snap.target_label(seen.target);
    if seen.snap.rule(label).is_some_and(|r| r.links == Effect::Block) {
        return Err(ApiError::blocked_conflict(BlockReason::LabelBlocksLinks.detail(label)));
    }
    let (token, prefix) = new_link_token();
    let path = seen.path();
    let access_text = match body.access {
        LinkAccess::Org => "org",
        LinkAccess::Anyone => "anyone",
    };
    let mut tx = state.db.begin().await?;
    let row = sqlx::query!(
        "INSERT INTO share_links (item_id, token_hash, token_prefix, access, expires_at, created_by)
         VALUES ($1, $2, $3, $4::text::link_access, $5, $6) RETURNING id, created_at",
        item_id,
        sha256(token.as_bytes()),
        prefix,
        access_text,
        body.expires_at,
        ctx.user.id
    )
    .fetch_one(&mut *tx)
    .await?;
    audit::record(
        &mut *tx,
        audit::Event {
            actor_id: Some(ctx.user.id),
            actor_display: Some(&ctx.user.name),
            action: "link.create",
            target_kind: "link",
            target_id: Some(row.id),
            target_display: &path,
            summary: format!("{} created an {access_text} link to {path}", ctx.user.name),
            detail: serde_json::json!({"access": body.access, "expires_at": body.expires_at, "item_id": item_id, "token_prefix": prefix}),
        },
    )
    .await?;
    tx.commit().await?;
    let out = ShareLink {
        id: row.id,
        access: body.access,
        token_prefix: prefix,
        url: Some(format!("{}/api/s/{token}", state.cfg.public_origin)),
        status: "active".into(),
        blocked_by: None,
        expires_at: body.expires_at,
        created_at: row.created_at,
    };
    Ok((StatusCode::CREATED, axum::Json(out)).into_response())
}

#[utoipa::path(delete, path = "/links/{link_id}", operation_id = "revokeLink", params(("link_id" = Uuid, Path)),
    responses((status = 204, description = "Revoked."), (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn revoke_link(State(state): State<AppState>, ctx: Ctx, Path(link_id): Path<Uuid>) -> ApiResult<StatusCode> {
    ctx.require_write()?;
    let l = sqlx::query!("SELECT item_id, revoked_at FROM share_links WHERE id = $1", link_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or(ApiError::NotFound)?;
    let seen = see_item(&state, &ctx, l.item_id, &[]).await?;
    seen.require_role(Role::Manager)?;
    if l.revoked_at.is_some() {
        return Ok(StatusCode::NO_CONTENT);
    }
    let path = seen.path();
    let mut tx = state.db.begin().await?;
    sqlx::query!("UPDATE share_links SET revoked_at = now() WHERE id = $1 AND revoked_at IS NULL", link_id)
        .execute(&mut *tx)
        .await?;
    audit::record(
        &mut *tx,
        audit::Event {
            actor_id: Some(ctx.user.id),
            actor_display: Some(&ctx.user.name),
            action: "link.revoke",
            target_kind: "link",
            target_id: Some(link_id),
            target_display: &path,
            summary: format!("{} revoked a link to {path}", ctx.user.name),
            detail: serde_json::json!({"item_id": l.item_id}),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/s/{token}", operation_id = "openShareLink", security((), ("cookieAuth" = [])),
    params(("token" = String, Path)),
    responses((status = 200, description = "File bytes as an attachment.", content_type = "application/octet-stream"),
        (status = 404, body = Problem, content_type = "application/problem+json"),
        (status = 409, body = Problem, content_type = "application/problem+json"),
        (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn open_share_link(State(state): State<AppState>, MaybeUser(user): MaybeUser, Path(token): Path<String>) -> ApiResult<Response> {
    if token.len() != 32 || !token.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(ApiError::LinkNotFound);
    }
    let l = sqlx::query!(
        r#"SELECT l.id, l.item_id, l.access AS "access: LinkAccess", l.expires_at, l.revoked_at, i.kind AS "kind: ItemKind"
           FROM share_links l JOIN items i ON i.id = l.item_id AND i.deleted_at IS NULL
           WHERE l.token_hash = $1"#,
        sha256(token.as_bytes())
    )
    .fetch_optional(&state.db)
    .await?
    .ok_or(ApiError::LinkNotFound)?;
    if l.revoked_at.is_some() || l.expires_at.is_some_and(|e| e <= Utc::now()) {
        return Err(ApiError::LinkNotFound);
    }
    if l.access == LinkAccess::Org {
        match &user {
            None => return Err(ApiError::Unauthenticated),
            Some(u) if u.is_external => return Err(ApiError::Forbidden("This link is for members of the organization.".into())),
            Some(_) => {}
        }
    }
    if l.kind == ItemKind::Folder {
        return Err(ApiError::FolderLinkUnsupported);
    }
    let item = fetch_item(&state.db, l.item_id).await?.ok_or(ApiError::LinkNotFound)?;
    let snap = Snapshot::load(&state.db, &[item.id]).await?;
    let t = target_for(&snap, &item).ok_or(ApiError::LinkNotFound)?;
    let path = path_of(&snap, &item, t);
    let label = snap.target_label(t);
    let (actor_id, actor_name) = match &user {
        Some(u) => (Some(u.id), u.name.clone()),
        None => (None, "Anyone with the link".to_string()),
    };
    if snap.rule(label).is_some_and(|r| r.links == Effect::Block) {
        let b = block_of(BlockReason::LabelBlocksLinks, label);
        audit::record(
            &state.db,
            audit::Event {
                actor_id,
                actor_display: Some(&actor_name),
                action: "access.blocked",
                target_kind: "link",
                target_id: Some(l.id),
                target_display: &path,
                summary: format!("Blocked link open of {path}: {}", b.detail),
                detail: serde_json::json!({"reason": b.reason, "label": label, "item_id": item.id}),
            },
        )
        .await?;
        return Err(ApiError::blocked(b.detail));
    }
    let resp = stream_file(&state, &item).await?;
    audit::record(
        &state.db,
        audit::Event {
            actor_id,
            actor_display: Some(&actor_name),
            action: "link.open",
            target_kind: "link",
            target_id: Some(l.id),
            target_display: &path,
            summary: format!("{actor_name} opened a link to {path}"),
            detail: serde_json::json!({"item_id": item.id, "access": l.access}),
        },
    )
    .await?;
    Ok(resp)
}

use super::items::stream_file;
