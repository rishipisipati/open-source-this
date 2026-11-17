//! #1 login, #2 logout, #3 me.

use std::net::SocketAddr;

use axum::extract::{ConnectInfo, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;

use crate::auth::{self, parse_role, CurrentUser};
use crate::error::{ApiError, ApiJson, ApiResult, Problem};
use crate::AppState;

#[derive(Deserialize, utoipa::ToSchema)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[utoipa::path(post, path = "/api/v1/auth/login", operation_id = "login", security(()),
    request_body = LoginRequest,
    responses((status = 200, body = CurrentUser), (status = 401, body = Problem), (status = 429, body = Problem), (status = "4XX", body = Problem)))]
pub async fn login(
    State(st): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    ApiJson(body): ApiJson<LoginRequest>,
) -> ApiResult<Response> {
    let email = body.email.trim().to_string();
    if email.is_empty() || email.len() > 254 || !email.contains('@') {
        return Err(ApiError::validation("email", "Enter a valid email address."));
    }
    if body.password.is_empty() || body.password.len() > auth::MAX_PASSWORD_LEN {
        return Err(ApiError::validation("password", "Enter your password."));
    }
    let ip = auth::client_ip(peer, &headers, st.cfg.trusted_proxy_hops);
    st.limiter.check(ip, &email).map_err(|retry_after| ApiError::RateLimited { retry_after })?;

    let user = sqlx::query!(
        r#"SELECT id, email::text AS "email!", name, role, password_hash FROM users WHERE email = ($1::text)::citext"#,
        email
    )
    .fetch_optional(&st.pool)
    .await?;
    let phc = user.as_ref().map(|u| u.password_hash.clone()).unwrap_or_else(|| st.dummy_hash.to_string());
    let password = body.password;
    let permit = st.hash_sem.clone().acquire_owned().await.map_err(|e| ApiError::Internal(e.to_string()))?;
    let ok = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        auth::verify_password(&password, &phc)
    })
    .await
    .map_err(|e| ApiError::Internal(e.to_string()))?;

    let user = match (ok, user) {
        (true, Some(u)) => u,
        _ => {
            st.limiter.record_failure(ip, &email).map_err(|retry_after| ApiError::RateLimited { retry_after })?;
            return Err(ApiError::invalid_credentials());
        }
    };
    st.limiter.clear(ip, &email);
    let cookie = auth::create_session(&st, user.id).await?;
    let me = CurrentUser { id: user.id, email: user.email, name: user.name, role: parse_role(&user.role) };
    let mut res = Json(me).into_response();
    res.headers_mut().append(header::SET_COOKIE, cookie);
    Ok(res)
}

#[utoipa::path(post, path = "/api/v1/auth/logout", operation_id = "logout",
    responses((status = 204), (status = "4XX", body = Problem)))]
pub async fn logout(State(st): State<AppState>, headers: HeaderMap) -> ApiResult<Response> {
    if let Some(token) = auth::read_cookie(&headers) {
        let th = auth::hash_token(&token);
        sqlx::query!("DELETE FROM auth_sessions WHERE token_hash = $1", th).execute(&st.pool).await?;
    }
    let mut res = StatusCode::NO_CONTENT.into_response();
    if let Some(c) = auth::clear_cookie(st.cfg.cookie_secure) {
        res.headers_mut().append(header::SET_COOKIE, c);
    }
    Ok(res)
}

#[utoipa::path(get, path = "/api/v1/auth/me", operation_id = "getMe",
    responses((status = 200, body = CurrentUser), (status = "4XX", body = Problem)))]
pub async fn me(user: CurrentUser) -> Json<CurrentUser> {
    Json(user)
}
