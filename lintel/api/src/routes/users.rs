//! People: directory table, drawer, create/edit, access.

use crate::auth::{hash_password_blocking, validate_password, AdminUser};
use crate::dto::{cursor, factors, limit, EvalContext, Factor, NamedRef, PolicyRef, Ref, UserStatus};
use crate::error::{unique_violation, AppError, AppResult};
use crate::extract::{ApiJson, ApiPath, ApiQuery};
use crate::routes::audit_admin;
use crate::routes::auth::{normalize_email, valid_email};
use crate::snapshot;
use crate::state::AppState;
use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, Utc};
use lintel_policy::{Context, Decision, Platform, Risk};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use std::collections::{BTreeMap, HashMap};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct UserSummary {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
    pub department: String,
    pub country: String,
    pub status: UserStatus,
    pub is_admin: bool,
    pub factors: Vec<Factor>,
    #[schema(required = true)]
    pub last_signin_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct UserDetail {
    #[serde(flatten)]
    pub summary: UserSummary,
    pub has_password: bool,
    pub groups: Vec<NamedRef>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct UserPage {
    pub items: Vec<UserSummary>,
    pub total: i64,
    #[schema(required = true)]
    pub next_cursor: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UserCreate {
    pub email: String,
    pub display_name: String,
    pub department: String,
    pub country: String,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub is_admin: Option<bool>,
    #[serde(default)]
    pub group_ids: Option<Vec<Uuid>>,
}

#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct UserPatch {
    pub email: Option<String>,
    pub display_name: Option<String>,
    pub department: Option<String>,
    pub country: Option<String>,
    pub password: Option<String>,
    pub is_admin: Option<bool>,
    pub status: Option<UserStatus>,
    pub factors: Option<Vec<Factor>>,
}

#[derive(Debug, Deserialize)]
pub struct UserListQuery {
    pub q: Option<String>,
    pub group_id: Option<Uuid>,
    pub status: Option<UserStatus>,
    pub limit: Option<i64>,
    pub cursor: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PageQuery {
    pub limit: Option<i64>,
    pub cursor: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct UserCursor {
    n: String,
    id: Uuid,
}

fn like_pattern(q: &str) -> String {
    let esc = q.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
    format!("%{esc}%")
}

/// Shared by GET /users and GET /groups/{id}/members.
pub async fn user_page(
    pool: &PgPool,
    q: Option<&str>,
    group_id: Option<Uuid>,
    status: Option<UserStatus>,
    lim: Option<i64>,
    cur: Option<&str>,
) -> AppResult<UserPage> {
    let lim = limit(lim)?;
    let q = q.map(str::trim).filter(|s| !s.is_empty());
    if q.is_some_and(|s| s.chars().count() > 100) {
        return Err(AppError::field("q", "Search is at most 100 characters."));
    }
    let pat = q.map(like_pattern);
    let status = status.map(|s| s.as_str().to_string());
    let c: Option<UserCursor> = cursor::decode(cur)?;
    let rows = sqlx::query!(
        r#"SELECT u.id, u.email, u.display_name, u.department, u.country, u.status, u.is_admin, u.last_signin_at,
                  u.totp_enrolled_at IS NOT NULL AS "totp!", u.webauthn_enrolled_at IS NOT NULL AS "webauthn!"
           FROM users u
           WHERE ($1::text IS NULL OR u.display_name ILIKE $1 ESCAPE '\' OR u.email ILIKE $1 ESCAPE '\')
             AND ($2::uuid IS NULL OR EXISTS (SELECT 1 FROM memberships m WHERE m.user_id = u.id AND m.group_id = $2))
             AND ($3::text IS NULL OR u.status = $3)
             AND ($4::text IS NULL OR (lower(u.display_name), u.id) > ($4, $5::uuid))
           ORDER BY lower(u.display_name), u.id
           LIMIT $6"#,
        pat,
        group_id,
        status,
        c.as_ref().map(|c| c.n.clone()),
        c.as_ref().map(|c| c.id),
        lim + 1
    )
    .fetch_all(pool)
    .await?;
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM users u
           WHERE ($1::text IS NULL OR u.display_name ILIKE $1 ESCAPE '\' OR u.email ILIKE $1 ESCAPE '\')
             AND ($2::uuid IS NULL OR EXISTS (SELECT 1 FROM memberships m WHERE m.user_id = u.id AND m.group_id = $2))
             AND ($3::text IS NULL OR u.status = $3)"#,
        pat,
        group_id,
        status
    )
    .fetch_one(pool)
    .await?;
    let has_more = rows.len() as i64 > lim;
    let items: Vec<UserSummary> = rows
        .into_iter()
        .take(lim as usize)
        .map(|r| UserSummary {
            id: r.id,
            email: r.email,
            display_name: r.display_name,
            department: r.department,
            country: r.country,
            status: UserStatus::from_db(&r.status),
            is_admin: r.is_admin,
            factors: factors(r.totp, r.webauthn),
            last_signin_at: r.last_signin_at,
        })
        .collect();
    let next_cursor = if has_more {
        items.last().map(|u| cursor::encode(&UserCursor { n: u.display_name.to_lowercase(), id: u.id }))
    } else {
        None
    };
    Ok(UserPage { items, total, next_cursor })
}

#[utoipa::path(get, path = "/api/v1/users", tag = "users",
    params(("q" = Option<String>, Query), ("group_id" = Option<Uuid>, Query), ("status" = Option<UserStatus>, Query),
           ("limit" = Option<i64>, Query), ("cursor" = Option<String>, Query)),
    responses((status = 200, body = UserPage), (status = 401, body = crate::error::Problem)))]
pub async fn list_users(
    State(st): State<AppState>,
    _a: AdminUser,
    ApiQuery(q): ApiQuery<UserListQuery>,
) -> AppResult<Json<UserPage>> {
    Ok(Json(user_page(&st.pool, q.q.as_deref(), q.group_id, q.status, q.limit, q.cursor.as_deref()).await?))
}

pub async fn user_detail(pool: &PgPool, id: Uuid) -> AppResult<UserDetail> {
    let r = sqlx::query!(
        r#"SELECT id, email, display_name, department, country, status, is_admin, last_signin_at, created_at, updated_at,
                  password_hash IS NOT NULL AS "has_password!",
                  totp_enrolled_at IS NOT NULL AS "totp!", webauthn_enrolled_at IS NOT NULL AS "webauthn!"
           FROM users WHERE id = $1"#,
        id
    )
    .fetch_optional(pool)
    .await?
    .ok_or(AppError::NotFound("No user with that id."))?;
    let groups = sqlx::query_as!(
        NamedRef,
        "SELECT g.id, g.name FROM memberships m JOIN groups g ON g.id = m.group_id WHERE m.user_id = $1 ORDER BY lower(g.name)",
        id
    )
    .fetch_all(pool)
    .await?;
    Ok(UserDetail {
        summary: UserSummary {
            id: r.id,
            email: r.email,
            display_name: r.display_name,
            department: r.department,
            country: r.country,
            status: UserStatus::from_db(&r.status),
            is_admin: r.is_admin,
            factors: factors(r.totp, r.webauthn),
            last_signin_at: r.last_signin_at,
        },
        has_password: r.has_password,
        groups,
        created_at: r.created_at,
        updated_at: r.updated_at,
    })
}

fn is_country(s: &str) -> bool {
    s.len() == 2 && s.bytes().all(|b| b.is_ascii_uppercase())
}

fn check_profile(
    errs: &mut BTreeMap<String, String>,
    email: Option<&str>,
    name: Option<&str>,
    dept: Option<&str>,
    country: Option<&str>,
) {
    if let Some(e) = email {
        if !valid_email(e) {
            errs.insert("email".into(), "Enter an email address like name@company.com.".into());
        }
    }
    if let Some(n) = name {
        let n = n.trim();
        if n.is_empty() || n.chars().count() > 120 {
            errs.insert("display_name".into(), "Name must be 1-120 characters.".into());
        }
    }
    if let Some(d) = dept {
        if d.trim().chars().count() > 80 {
            errs.insert("department".into(), "Department is at most 80 characters.".into());
        }
    }
    if let Some(c) = country {
        if !is_country(c) {
            errs.insert("country".into(), "Use a two-letter country code like US.".into());
        }
    }
}

fn email_taken() -> AppError {
    AppError::Conflict { code: "email-taken", title: "Email already in use", detail: "Another person already has that email.".into() }
}

async fn check_groups_exist(pool: &PgPool, ids: &[Uuid], field: &str) -> AppResult<()> {
    let n = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM groups WHERE id = ANY($1)"#, ids).fetch_one(pool).await?;
    if n as usize != ids.len() {
        return Err(AppError::field(field, "One or more groups do not exist."));
    }
    Ok(())
}

#[utoipa::path(post, path = "/api/v1/users", tag = "users", request_body = UserCreate,
    responses((status = 201, body = UserDetail), (status = 409, body = crate::error::Problem), (status = 422, body = crate::error::Problem)))]
pub async fn create_user(
    State(st): State<AppState>,
    AdminUser(admin): AdminUser,
    ApiJson(b): ApiJson<UserCreate>,
) -> AppResult<(StatusCode, Json<UserDetail>)> {
    let email = normalize_email(&b.email);
    let country = b.country.trim().to_string();
    let mut errs = BTreeMap::new();
    check_profile(&mut errs, Some(&email), Some(&b.display_name), Some(&b.department), Some(&country));
    if let Some(pw) = &b.password {
        if let Err(AppError::Validation(e)) = validate_password("password", pw) {
            errs.extend(e);
        }
    }
    let mut group_ids = b.group_ids.clone().unwrap_or_default();
    group_ids.sort();
    group_ids.dedup();
    if group_ids.len() > 100 {
        errs.insert("group_ids".into(), "At most 100 groups.".into());
    }
    if !errs.is_empty() {
        return Err(AppError::Validation(errs));
    }
    check_groups_exist(&st.pool, &group_ids, "group_ids").await?;
    let hash = match b.password {
        Some(pw) => Some(hash_password_blocking(pw).await?),
        None => None,
    };
    let id = Uuid::now_v7();
    let mut tx = st.pool.begin().await?;
    let res = sqlx::query!(
        "INSERT INTO users (id, email, display_name, department, country, is_admin, password_hash) VALUES ($1, $2, $3, $4, $5, $6, $7)",
        id,
        email,
        b.display_name.trim(),
        b.department.trim(),
        country,
        b.is_admin.unwrap_or(false),
        hash
    )
    .execute(&mut *tx)
    .await;
    if let Err(e) = res {
        return Err(if unique_violation(&e).is_some() { email_taken() } else { e.into() });
    }
    sqlx::query!(
        "INSERT INTO memberships (group_id, user_id) SELECT g, $2 FROM UNNEST($1::uuid[]) AS g ON CONFLICT DO NOTHING",
        &group_ids,
        id
    )
    .execute(&mut *tx)
    .await?;
    audit_admin(&mut tx, admin.user_id, "user.created", Some(id), None, None, serde_json::json!({ "email": email })).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(user_detail(&st.pool, id).await?)))
}

#[utoipa::path(get, path = "/api/v1/users/{userId}", tag = "users", params(("userId" = Uuid, Path)),
    responses((status = 200, body = UserDetail), (status = 404, body = crate::error::Problem)))]
pub async fn get_user(State(st): State<AppState>, _a: AdminUser, ApiPath(id): ApiPath<Uuid>) -> AppResult<Json<UserDetail>> {
    Ok(Json(user_detail(&st.pool, id).await?))
}

#[utoipa::path(patch, path = "/api/v1/users/{userId}", tag = "users", params(("userId" = Uuid, Path)), request_body = UserPatch,
    responses((status = 200, body = UserDetail), (status = 404, body = crate::error::Problem),
              (status = 409, body = crate::error::Problem), (status = 422, body = crate::error::Problem)))]
pub async fn update_user(
    State(st): State<AppState>,
    AdminUser(admin): AdminUser,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(b): ApiJson<UserPatch>,
) -> AppResult<Json<UserDetail>> {
    let email = b.email.as_deref().map(normalize_email);
    let country = b.country.as_deref().map(|c| c.trim().to_string());
    let empty = email.is_none()
        && b.display_name.is_none()
        && b.department.is_none()
        && country.is_none()
        && b.password.is_none()
        && b.is_admin.is_none()
        && b.status.is_none()
        && b.factors.is_none();
    if empty {
        return Err(AppError::field("body", "Provide at least one field to change."));
    }
    let mut errs = BTreeMap::new();
    check_profile(&mut errs, email.as_deref(), b.display_name.as_deref(), b.department.as_deref(), country.as_deref());
    if let Some(pw) = &b.password {
        if let Err(AppError::Validation(e)) = validate_password("password", pw) {
            errs.extend(e);
        }
    }
    if id == admin.user_id {
        if b.status == Some(UserStatus::Suspended) {
            errs.insert("status".into(), "You can't suspend yourself.".into());
        }
        if b.is_admin == Some(false) {
            errs.insert("is_admin".into(), "You can't remove your own admin access.".into());
        }
    }
    if !errs.is_empty() {
        return Err(AppError::Validation(errs));
    }
    let hash = match b.password.clone() {
        Some(pw) => Some(hash_password_blocking(pw).await?),
        None => None,
    };
    let totp = b.factors.as_ref().map(|f| f.contains(&Factor::Totp));
    let webauthn = b.factors.as_ref().map(|f| f.contains(&Factor::Webauthn));

    let mut tx = st.pool.begin().await?;
    let before = sqlx::query!("SELECT is_admin, status FROM users WHERE id = $1 FOR UPDATE", id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AppError::NotFound("No user with that id."))?;
    let res = sqlx::query!(
        r#"UPDATE users SET
              email = COALESCE($2, email),
              display_name = COALESCE($3, display_name),
              department = COALESCE($4, department),
              country = COALESCE($5, country),
              is_admin = COALESCE($6, is_admin),
              status = COALESCE($7, status),
              password_hash = COALESCE($8, password_hash),
              totp_enrolled_at = CASE WHEN $9::bool IS NULL THEN totp_enrolled_at WHEN $9 THEN COALESCE(totp_enrolled_at, now()) ELSE NULL END,
              webauthn_enrolled_at = CASE WHEN $10::bool IS NULL THEN webauthn_enrolled_at WHEN $10 THEN COALESCE(webauthn_enrolled_at, now()) ELSE NULL END,
              updated_at = now()
           WHERE id = $1"#,
        id,
        email,
        b.display_name.as_deref().map(str::trim),
        b.department.as_deref().map(str::trim),
        country,
        b.is_admin,
        b.status.map(|s| s.as_str()),
        hash,
        totp,
        webauthn
    )
    .execute(&mut *tx)
    .await;
    if let Err(e) = res {
        return Err(if unique_violation(&e).is_some() { email_taken() } else { e.into() });
    }
    let suspended = b.status == Some(UserStatus::Suspended) && before.status != "suspended";
    let demoted = before.is_admin && b.is_admin == Some(false);
    if suspended || demoted || b.password.is_some() {
        // Keep the acting admin's own session when they change their own password.
        sqlx::query!("DELETE FROM sessions WHERE user_id = $1 AND id <> $2", id, admin.session_id)
            .execute(&mut *tx)
            .await?;
    }
    let action = match b.status {
        Some(UserStatus::Suspended) if before.status != "suspended" => "user.suspended",
        Some(UserStatus::Active) if before.status == "suspended" => "user.activated",
        _ => "user.updated",
    };
    audit_admin(&mut tx, admin.user_id, action, Some(id), None, None, serde_json::json!({ "password_changed": b.password.is_some() }))
        .await?;
    tx.commit().await?;
    Ok(Json(user_detail(&st.pool, id).await?))
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AccessItem {
    pub app: Ref,
    pub via_groups: Vec<String>,
    pub policy: PolicyRef,
    pub decision: Decision,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct UserAccess {
    pub context: EvalContext,
    pub items: Vec<AccessItem>,
}

#[utoipa::path(get, path = "/api/v1/users/{userId}/access", tag = "users", params(("userId" = Uuid, Path)),
    responses((status = 200, body = UserAccess), (status = 404, body = crate::error::Problem)))]
pub async fn user_access(State(st): State<AppState>, _a: AdminUser, ApiPath(id): ApiPath<Uuid>) -> AppResult<Json<UserAccess>> {
    let subj = snapshot::load_subject(&st.pool, id).await?.ok_or(AppError::NotFound("No user with that id."))?;
    let names = snapshot::load_names(&st.pool).await?;
    let zone = snapshot::default_zone(&st.pool).await?;
    let ctx = Context { zone_id: zone, country: subj.country.clone(), platform: Platform::Windows, risk: Risk::Low };
    let policies: HashMap<Uuid, String> =
        sqlx::query!("SELECT id, name FROM policies").fetch_all(&st.pool).await?.into_iter().map(|r| (r.id, r.name)).collect();
    let mut cache: HashMap<Uuid, snapshot::Published> = HashMap::new();
    let mut items = Vec::new();
    for a in snapshot::load_apps(&st.pool).await? {
        let mut via: Vec<String> = subj
            .group_ids
            .iter()
            .filter(|g| a.app.group_ids.contains(g))
            .filter_map(|g| names.groups.get(g).cloned())
            .collect();
        if via.is_empty() {
            continue;
        }
        via.sort_by_key(|s| s.to_lowercase());
        if let std::collections::hash_map::Entry::Vacant(e) = cache.entry(a.policy_id) {
            e.insert(snapshot::published(&st.pool, a.policy_id).await?);
        }
        let Some(p) = cache.get(&a.policy_id) else { continue };
        let decision = lintel_policy::decide(&p.set, &subj, &a.app, &ctx);
        items.push(AccessItem {
            app: Ref { id: a.app.id, display_name: a.name },
            via_groups: via,
            policy: PolicyRef { id: a.policy_id, name: policies.get(&a.policy_id).cloned().unwrap_or_default(), version: Some(p.version) },
            decision,
        });
    }
    Ok(Json(UserAccess {
        context: EvalContext { zone_id: Some(zone), platform: Some(Platform::Windows), risk: Some(Risk::Low), country: Some(subj.country) },
        items,
    }))
}
