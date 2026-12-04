//! Staff sign-in, sign-out and the app-shell probe.

use axum::extract::State;
use axum::http::{header, HeaderMap};
use axum::response::{IntoResponse, Response};
use axum::Extension;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::{cookie_header, client_ip, peer_addr, Api, ApiJson, AppState, Staff, SESSION_COOKIE, SESSION_IDLE_SECS};
use crate::error::{AppError, ApiResult};
use crate::openapi::{R400, R401, R403, R429};
use crate::security::{new_token, verify_password, DUMMY_HASH};
use crate::store;

#[derive(Deserialize, ToSchema)]
pub struct LoginRequest {
    #[schema(format = "email")]
    pub email: String,
    #[schema(min_length = 1, max_length = 256)]
    pub password: String,
}

#[derive(Serialize, ToSchema)]
pub struct MeUser {
    pub id: i64,
    pub email: String,
    pub name: String,
}

#[derive(Serialize, ToSchema)]
pub struct Me {
    pub user: MeUser,
    pub program_name: String,
}

#[utoipa::path(post, path = "/api/auth/login", tag = "auth", operation_id = "login", security(()), request_body = LoginRequest,
    responses((status = 200, description = "The signed-in user; Set-Cookie carries a fresh pl_session.", body = Me), R400, R401, R403, R429))]
pub async fn login(State(st): State<AppState>, req: axum::extract::Request) -> Response {
    match login_inner(st, req).await {
        Ok(r) => r,
        Err(e) => e.into_response(),
    }
}

async fn login_inner(st: AppState, req: axum::extract::Request) -> ApiResult<Response> {
    let ip = client_ip(&st.cfg, req.headers(), peer_addr(req.extensions()));
    let ApiJson(body) = <ApiJson<LoginRequest> as axum::extract::FromRequest<()>>::from_request(req, &()).await?;
    let email = body.email.trim().to_lowercase();
    if email.is_empty() || email.len() > 254 || body.password.is_empty() || body.password.chars().count() > 256 {
        return Err(AppError::BadRequest("email and password (1-256 characters) are required".into()));
    }
    let k_email = format!("email:{email}");
    let k_ip = format!("ip:{ip}");
    let keys = [k_email.as_str(), k_ip.as_str()];
    st.login_limiter.check(&keys).map_err(|s| AppError::RateLimited { retry_after: s })?;

    let user = sqlx::query!("SELECT id, email, name, password_hash FROM users WHERE lower(email) = $1", email)
        .fetch_optional(&st.pool)
        .await?;
    let phc = user.as_ref().map_or(DUMMY_HASH.to_string(), |u| u.password_hash.clone());
    let pw = body.password;
    let ok = tokio::task::spawn_blocking(move || verify_password(&pw, &phc)).await.map_err(AppError::internal)?;
    let user = match (ok, user) {
        (true, Some(u)) => u,
        _ => {
            st.login_limiter.record_failure(&keys).map_err(|s| AppError::RateLimited { retry_after: s })?;
            tracing::info!(ip = %ip, "login failed");
            return Err(AppError::BadCredentials);
        }
    };

    let (token, hash) = new_token();
    let now = Utc::now();
    let expires = now + chrono::Duration::seconds(SESSION_IDLE_SECS);
    sqlx::query!(
        "INSERT INTO sessions (token_hash, kind, user_id, created_at, last_seen_at, expires_at) VALUES ($1, 'staff', $2, $3, $3, $4)",
        hash,
        user.id,
        now,
        expires
    )
    .execute(&st.pool)
    .await?;
    let program = store::program(&mut *st.pool.acquire().await?).await?;
    let me = Me { user: MeUser { id: user.id, email: user.email, name: user.name }, program_name: program.name };
    let mut res = Api(me).into_response();
    if let Some(c) = cookie_header(&st.cfg, SESSION_COOKIE, &token, "/api", "Lax", SESSION_IDLE_SECS) {
        res.headers_mut().append(header::SET_COOKIE, c);
    }
    Ok(res)
}

#[utoipa::path(post, path = "/api/auth/logout", tag = "auth", operation_id = "logout",
    responses((status = 204, description = "Session deleted; cookie cleared."), R401, R403))]
pub async fn logout(State(st): State<AppState>, Extension(staff): Extension<Staff>) -> ApiResult<Response> {
    sqlx::query!("DELETE FROM sessions WHERE token_hash = $1", staff.token_hash).execute(&st.pool).await?;
    let mut headers = HeaderMap::new();
    if let Some(c) = cookie_header(&st.cfg, SESSION_COOKIE, "", "/api", "Lax", 0) {
        headers.append(header::SET_COOKIE, c);
    }
    Ok((axum::http::StatusCode::NO_CONTENT, headers).into_response())
}

#[utoipa::path(get, path = "/api/auth/me", tag = "auth", operation_id = "getMe",
    responses((status = 200, description = "The signed-in user.", body = Me), R401))]
pub async fn me(State(st): State<AppState>, Extension(staff): Extension<Staff>) -> ApiResult<Api<Me>> {
    let program = store::program(&mut *st.pool.acquire().await?).await?;
    Ok(Api(Me { user: MeUser { id: staff.user_id, email: staff.email, name: staff.name }, program_name: program.name }))
}
