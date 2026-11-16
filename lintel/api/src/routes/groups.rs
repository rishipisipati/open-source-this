//! Groups: list, create, detail, rename / app assignment, members.

use crate::auth::AdminUser;
use crate::dto::Ref;
use crate::error::{name_taken, unique_violation, AppError, AppResult};
use crate::extract::{ApiJson, ApiPath, ApiQuery};
use crate::routes::audit_admin;
use crate::routes::users::{user_page, PageQuery, UserPage};
use crate::state::AppState;
use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct GroupSummary {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub member_count: i64,
    pub app_count: i64,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct GroupDetail {
    #[serde(flatten)]
    pub summary: GroupSummary,
    pub apps: Vec<Ref>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct GroupList {
    pub items: Vec<GroupSummary>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct GroupCreate {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct GroupPatch {
    pub name: Option<String>,
    pub description: Option<String>,
    pub app_ids: Option<Vec<Uuid>>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AddMembersRequest {
    pub user_ids: Vec<Uuid>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AddMembersResponse {
    pub added: i64,
    pub member_count: i64,
}

fn check_name(name: &str) -> AppResult<()> {
    let n = name.trim();
    if n.is_empty() || n.chars().count() > 80 {
        return Err(AppError::field("name", "Name must be 1-80 characters."));
    }
    Ok(())
}

fn check_description(d: &str) -> AppResult<()> {
    if d.chars().count() > 500 {
        return Err(AppError::field("description", "Description is at most 500 characters."));
    }
    Ok(())
}

#[utoipa::path(get, path = "/api/v1/groups", tag = "groups",
    responses((status = 200, body = GroupList), (status = 401, body = crate::error::Problem)))]
pub async fn list_groups(State(st): State<AppState>, _a: AdminUser) -> AppResult<Json<GroupList>> {
    let items = sqlx::query_as!(
        GroupSummary,
        r#"SELECT g.id, g.name, g.description,
                  (SELECT count(*) FROM memberships m WHERE m.group_id = g.id) AS "member_count!",
                  (SELECT count(*) FROM app_groups ag WHERE ag.group_id = g.id) AS "app_count!"
           FROM groups g ORDER BY lower(g.name), g.id"#
    )
    .fetch_all(&st.pool)
    .await?;
    Ok(Json(GroupList { items }))
}

async fn group_detail(pool: &PgPool, id: Uuid) -> AppResult<GroupDetail> {
    let g = sqlx::query!(
        r#"SELECT g.id, g.name, g.description, g.created_at, g.updated_at,
                  (SELECT count(*) FROM memberships m WHERE m.group_id = g.id) AS "member_count!"
           FROM groups g WHERE g.id = $1"#,
        id
    )
    .fetch_optional(pool)
    .await?
    .ok_or(AppError::NotFound("No group with that id."))?;
    let apps = sqlx::query_as!(
        Ref,
        "SELECT a.id, a.display_name FROM app_groups ag JOIN apps a ON a.id = ag.app_id WHERE ag.group_id = $1 ORDER BY lower(a.display_name)",
        id
    )
    .fetch_all(pool)
    .await?;
    Ok(GroupDetail {
        summary: GroupSummary {
            id: g.id,
            name: g.name,
            description: g.description,
            member_count: g.member_count,
            app_count: apps.len() as i64,
        },
        apps,
        created_at: g.created_at,
        updated_at: g.updated_at,
    })
}

async fn group_exists(pool: &PgPool, id: Uuid) -> AppResult<()> {
    sqlx::query_scalar!("SELECT id FROM groups WHERE id = $1", id)
        .fetch_optional(pool)
        .await?
        .map(|_| ())
        .ok_or(AppError::NotFound("No group with that id."))
}

#[utoipa::path(post, path = "/api/v1/groups", tag = "groups", request_body = GroupCreate,
    responses((status = 201, body = GroupDetail), (status = 409, body = crate::error::Problem), (status = 422, body = crate::error::Problem)))]
pub async fn create_group(
    State(st): State<AppState>,
    AdminUser(admin): AdminUser,
    ApiJson(b): ApiJson<GroupCreate>,
) -> AppResult<(StatusCode, Json<GroupDetail>)> {
    check_name(&b.name)?;
    let desc = b.description.unwrap_or_default();
    check_description(&desc)?;
    let id = Uuid::now_v7();
    let mut tx = st.pool.begin().await?;
    let res = sqlx::query!("INSERT INTO groups (id, name, description) VALUES ($1, $2, $3)", id, b.name.trim(), desc.trim())
        .execute(&mut *tx)
        .await;
    if let Err(e) = res {
        return Err(if unique_violation(&e).is_some() { name_taken("group") } else { e.into() });
    }
    audit_admin(&mut tx, admin.user_id, "group.created", None, None, None, serde_json::json!({ "group_id": id })).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(group_detail(&st.pool, id).await?)))
}

#[utoipa::path(get, path = "/api/v1/groups/{groupId}", tag = "groups", params(("groupId" = Uuid, Path)),
    responses((status = 200, body = GroupDetail), (status = 404, body = crate::error::Problem)))]
pub async fn get_group(State(st): State<AppState>, _a: AdminUser, ApiPath(id): ApiPath<Uuid>) -> AppResult<Json<GroupDetail>> {
    Ok(Json(group_detail(&st.pool, id).await?))
}

#[utoipa::path(patch, path = "/api/v1/groups/{groupId}", tag = "groups", params(("groupId" = Uuid, Path)), request_body = GroupPatch,
    responses((status = 200, body = GroupDetail), (status = 404, body = crate::error::Problem),
              (status = 409, body = crate::error::Problem), (status = 422, body = crate::error::Problem)))]
pub async fn update_group(
    State(st): State<AppState>,
    AdminUser(admin): AdminUser,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(b): ApiJson<GroupPatch>,
) -> AppResult<Json<GroupDetail>> {
    if b.name.is_none() && b.description.is_none() && b.app_ids.is_none() {
        return Err(AppError::field("body", "Provide at least one field to change."));
    }
    if let Some(n) = &b.name {
        check_name(n)?;
    }
    if let Some(d) = &b.description {
        check_description(d)?;
    }
    let mut app_ids = b.app_ids.clone();
    if let Some(ids) = app_ids.as_mut() {
        ids.sort();
        ids.dedup();
        if ids.len() > 500 {
            return Err(AppError::field("app_ids", "At most 500 apps."));
        }
        let n = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM apps WHERE id = ANY($1)"#, &ids[..]).fetch_one(&st.pool).await?;
        if n as usize != ids.len() {
            return Err(AppError::field("app_ids", "One or more apps do not exist."));
        }
    }
    let mut tx = st.pool.begin().await?;
    let res = sqlx::query!(
        "UPDATE groups SET name = COALESCE($2, name), description = COALESCE($3, description), updated_at = now() WHERE id = $1",
        id,
        b.name.as_deref().map(str::trim),
        b.description.as_deref().map(str::trim)
    )
    .execute(&mut *tx)
    .await;
    match res {
        Err(e) => return Err(if unique_violation(&e).is_some() { name_taken("group") } else { e.into() }),
        Ok(r) if r.rows_affected() == 0 => return Err(AppError::NotFound("No group with that id.")),
        Ok(_) => {}
    }
    if let Some(ids) = &app_ids {
        sqlx::query!("DELETE FROM app_groups WHERE group_id = $1 AND NOT (app_id = ANY($2))", id, &ids[..])
            .execute(&mut *tx)
            .await?;
        sqlx::query!(
            "INSERT INTO app_groups (app_id, group_id) SELECT a, $2 FROM UNNEST($1::uuid[]) AS a ON CONFLICT DO NOTHING",
            &ids[..],
            id
        )
        .execute(&mut *tx)
        .await?;
    }
    audit_admin(&mut tx, admin.user_id, "group.updated", None, None, None, serde_json::json!({ "group_id": id })).await?;
    tx.commit().await?;
    Ok(Json(group_detail(&st.pool, id).await?))
}

#[utoipa::path(get, path = "/api/v1/groups/{groupId}/members", tag = "groups",
    params(("groupId" = Uuid, Path), ("limit" = Option<i64>, Query), ("cursor" = Option<String>, Query)),
    responses((status = 200, body = UserPage), (status = 404, body = crate::error::Problem)))]
pub async fn list_members(
    State(st): State<AppState>,
    _a: AdminUser,
    ApiPath(id): ApiPath<Uuid>,
    ApiQuery(q): ApiQuery<PageQuery>,
) -> AppResult<Json<UserPage>> {
    group_exists(&st.pool, id).await?;
    Ok(Json(user_page(&st.pool, None, Some(id), None, q.limit, q.cursor.as_deref()).await?))
}

#[utoipa::path(post, path = "/api/v1/groups/{groupId}/members", tag = "groups", params(("groupId" = Uuid, Path)),
    request_body = AddMembersRequest,
    responses((status = 200, body = AddMembersResponse), (status = 404, body = crate::error::Problem), (status = 422, body = crate::error::Problem)))]
pub async fn add_members(
    State(st): State<AppState>,
    AdminUser(admin): AdminUser,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(b): ApiJson<AddMembersRequest>,
) -> AppResult<Json<AddMembersResponse>> {
    let mut ids = b.user_ids;
    ids.sort();
    ids.dedup();
    if ids.is_empty() || ids.len() > 500 {
        return Err(AppError::field("user_ids", "Pick 1-500 people."));
    }
    group_exists(&st.pool, id).await?;
    let n = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM users WHERE id = ANY($1)"#, &ids[..]).fetch_one(&st.pool).await?;
    if n as usize != ids.len() {
        return Err(AppError::field("user_ids", "One or more people do not exist."));
    }
    let mut tx = st.pool.begin().await?;
    let added = sqlx::query!(
        "INSERT INTO memberships (group_id, user_id) SELECT $1, u FROM UNNEST($2::uuid[]) AS u ON CONFLICT DO NOTHING",
        id,
        &ids[..]
    )
    .execute(&mut *tx)
    .await?
    .rows_affected() as i64;
    audit_admin(&mut tx, admin.user_id, "group.members_added", None, None, None, serde_json::json!({ "group_id": id, "added": added }))
        .await?;
    tx.commit().await?;
    let member_count = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM memberships WHERE group_id = $1"#, id)
        .fetch_one(&st.pool)
        .await?;
    Ok(Json(AddMembersResponse { added, member_count }))
}

#[utoipa::path(delete, path = "/api/v1/groups/{groupId}/members/{userId}", tag = "groups",
    params(("groupId" = Uuid, Path), ("userId" = Uuid, Path)),
    responses((status = 204), (status = 404, body = crate::error::Problem)))]
pub async fn remove_member(
    State(st): State<AppState>,
    AdminUser(admin): AdminUser,
    ApiPath((gid, uid)): ApiPath<(Uuid, Uuid)>,
) -> AppResult<StatusCode> {
    group_exists(&st.pool, gid).await?;
    sqlx::query_scalar!("SELECT id FROM users WHERE id = $1", uid)
        .fetch_optional(&st.pool)
        .await?
        .ok_or(AppError::NotFound("No user with that id."))?;
    let mut tx = st.pool.begin().await?;
    let n = sqlx::query!("DELETE FROM memberships WHERE group_id = $1 AND user_id = $2", gid, uid).execute(&mut *tx).await?;
    if n.rows_affected() > 0 {
        audit_admin(&mut tx, admin.user_id, "group.member_removed", Some(uid), None, None, serde_json::json!({ "group_id": gid })).await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
