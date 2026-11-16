//! /api/v1/auth/*: console + hosted sign-in, logout, current user, simulated MFA approval.

use crate::auth::{clear_cookie, cookie_value, create_session, session_cookie, AuthUser, ClientIp, SESSION_COOKIE};
use crate::crypto::{sha256, verify_password};
use crate::error::{AppError, AppResult};
use crate::extract::ApiJson;
use crate::state::AppState;
use axum::extract::State;
use axum::http::header::{SET_COOKIE, USER_AGENT};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{AppendHeaders, IntoResponse};
use axum::Json;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Deserialize, ToSchema)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
    #[serde(default)]
    pub return_to: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SessionUser {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
    pub is_admin: bool,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct LoginResponse {
    pub user: SessionUser,
    pub redirect_to: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct MfaApproveRequest {
    pub interaction_id: Uuid,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct RedirectResponse {
    pub redirect_to: String,
}

pub fn normalize_email(e: &str) -> String {
    e.trim().to_lowercase()
}

pub fn valid_email(e: &str) -> bool {
    if e.is_empty() || e.len() > 254 || e.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    match e.split_once('@') {
        Some((local, domain)) => {
            !local.is_empty() && !domain.contains('@') && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.')
        }
        None => false,
    }
}

/// Accepts a same-origin `/oidc/authorize?...` URL (relative or absolute on the public URL); returns its path form.
fn safe_return_to(st: &AppState, rt: &str) -> Option<String> {
    let rel = if let Some(rest) = rt.strip_prefix(&st.cfg.public_url) { rest } else { rt };
    let ok = rel.starts_with("/oidc/authorize?") && rel.len() <= 4096 && !rel.chars().any(|c| c == '\\' || c.is_control());
    ok.then(|| rel.to_string())
}

#[utoipa::path(post, path = "/api/v1/auth/login", tag = "auth", request_body = LoginRequest,
    responses((status = 200, body = LoginResponse), (status = 401, body = crate::error::Problem), (status = 403, body = crate::error::Problem),
              (status = 422, body = crate::error::Problem), (status = 429, body = crate::error::Problem)))]
pub async fn login(
    State(st): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    ApiJson(body): ApiJson<LoginRequest>,
) -> AppResult<impl IntoResponse> {
    let email = normalize_email(&body.email);
    if !valid_email(&email) {
        return Err(AppError::field("email", "Enter an email address like name@company.com."));
    }
    if body.password.is_empty() || body.password.len() > crate::auth::MAX_PASSWORD_LEN {
        return Err(AppError::field("password", "Enter your password."));
    }
    let return_to = match body.return_to.as_deref().filter(|s| !s.is_empty()) {
        Some(rt) => Some(safe_return_to(&st, rt).ok_or_else(|| AppError::field("return_to", "Invalid return URL."))?),
        None => None,
    };
    st.limiter.check_attempt(ip, &email).map_err(|retry_after| AppError::RateLimited { retry_after })?;

    let user = sqlx::query!(
        "SELECT id, email, display_name, is_admin, status, password_hash FROM users WHERE email = $1",
        email
    )
    .fetch_optional(&st.pool)
    .await?;
    let hash = user.as_ref().and_then(|u| u.password_hash.clone()).unwrap_or_else(|| st.dummy_hash.clone());
    let pw = body.password;
    let verified = tokio::task::spawn_blocking(move || verify_password(&pw, &hash)).await?;
    let user = match user {
        Some(u) if verified && u.password_hash.is_some() && u.status == "active" => u,
        _ => {
            st.limiter.record_failure(&email);
            return Err(AppError::Unauthenticated("Email or password is incorrect."));
        }
    };
    st.limiter.clear_failures(&email);
    if return_to.is_none() && !user.is_admin {
        return Err(AppError::NotAdmin);
    }
    // Session rotation: never keep a pre-login session.
    if let Some(old) = cookie_value(&headers, SESSION_COOKIE) {
        sqlx::query!("DELETE FROM sessions WHERE token_hash = $1", sha256(old.as_bytes())).execute(&st.pool).await?;
    }
    let ua = headers.get(USER_AGENT).and_then(|v| v.to_str().ok());
    let token = create_session(&st, user.id, ip, ua).await?;
    if return_to.is_none() {
        sqlx::query!("UPDATE users SET last_signin_at = now() WHERE id = $1", user.id).execute(&st.pool).await?;
    }
    let res = LoginResponse {
        user: SessionUser { id: user.id, email: user.email, display_name: user.display_name, is_admin: user.is_admin },
        redirect_to: return_to.unwrap_or_else(|| "/overview".into()),
    };
    Ok((AppendHeaders([(SET_COOKIE, session_cookie(&token, st.cfg.cookie_secure))]), Json(res)))
}

#[utoipa::path(post, path = "/api/v1/auth/logout", tag = "auth",
    responses((status = 204), (status = 401, body = crate::error::Problem)))]
pub async fn logout(State(st): State<AppState>, AuthUser(sess): AuthUser) -> AppResult<impl IntoResponse> {
    sqlx::query!("DELETE FROM sessions WHERE id = $1", sess.session_id).execute(&st.pool).await?;
    Ok((StatusCode::NO_CONTENT, AppendHeaders([(SET_COOKIE, clear_cookie(st.cfg.cookie_secure))])))
}

#[utoipa::path(get, path = "/api/v1/auth/me", tag = "auth",
    responses((status = 200, body = SessionUser), (status = 401, body = crate::error::Problem)))]
pub async fn me(AuthUser(sess): AuthUser) -> Json<SessionUser> {
    Json(SessionUser { id: sess.user_id, email: sess.email, display_name: sess.display_name, is_admin: sess.is_admin })
}

#[utoipa::path(post, path = "/api/v1/auth/mfa", tag = "auth", request_body = MfaApproveRequest,
    responses((status = 200, body = RedirectResponse), (status = 401, body = crate::error::Problem),
              (status = 404, body = crate::error::Problem), (status = 422, body = crate::error::Problem)))]
pub async fn approve_mfa(
    State(st): State<AppState>,
    AuthUser(sess): AuthUser,
    ApiJson(body): ApiJson<MfaApproveRequest>,
) -> AppResult<Json<RedirectResponse>> {
    let row = sqlx::query!(
        r#"SELECT a.required_factor, u.totp_enrolled_at IS NOT NULL AS "totp!", u.webauthn_enrolled_at IS NOT NULL AS "webauthn!"
           FROM oidc_authorizations a JOIN users u ON u.id = a.user_id
           WHERE a.id = $1 AND a.user_id = $2 AND a.status = 'pending_mfa' AND a.expires_at > now()"#,
        body.interaction_id,
        sess.user_id
    )
    .fetch_optional(&st.pool)
    .await?
    .ok_or(AppError::NotFound("No pending sign-in with that id."))?;
    let factor = match row.required_factor.as_deref() {
        Some("totp") if row.totp => "totp",
        Some("webauthn") if row.webauthn => "webauthn",
        Some("any") | None if row.webauthn => "webauthn",
        Some("any") | None if row.totp => "totp",
        _ => return Err(AppError::field("interaction_id", "No enrolled factor can satisfy this sign-in.")),
    };
    sqlx::query!(
        "UPDATE sessions SET mfa_verified_at = now(), mfa_factor = $2 WHERE id = $1",
        sess.session_id,
        factor
    )
    .execute(&st.pool)
    .await?;
    Ok(Json(RedirectResponse { redirect_to: format!("/oidc/authorize?interaction={}", body.interaction_id) }))
}
