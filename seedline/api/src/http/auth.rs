//! POST /auth/login, POST /auth/logout, GET /auth/me.

use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::Utc;

use super::dto::{LoginRequest, Me, User};
use super::middleware::{clear_cookie, session_cookie, ClientIp, CurrentUser, ABSOLUTE, IDLE};
use super::{ApiJson, AppState};
use crate::app::auth::{new_token, verify_password, EMAIL_LIMIT, IP_LIMIT};
use crate::error::{AppError, AppResult, FieldError, Problem};
use crate::store;

async fn shell(st: &AppState, user: User) -> AppResult<Me> {
    let mut conn = st.pool.acquire().await?;
    let sim = store::sim::state(&mut conn).await?;
    let pending = store::requests::pending_count(&mut conn).await?;
    Ok(Me {
        user,
        shop_name: sim.as_ref().map_or_else(|| "Seedline".to_string(), |s| s.shop_name.clone()),
        sim_day: sim.map_or(0, |s| s.current_day),
        pending_requests: i32::try_from(pending).unwrap_or(i32::MAX),
    })
}

fn validate_login(body: &LoginRequest) -> Result<String, AppError> {
    let mut errs = Vec::new();
    let email = body.email.trim().to_lowercase();
    if email.len() < 3 || email.len() > 254 || !email.contains('@') || email.starts_with('@') {
        errs.push(FieldError::new("/email", "Enter a valid email address."));
    }
    if body.password.is_empty() || body.password.len() > 256 {
        errs.push(FieldError::new("/password", "Password must be 1-256 characters."));
    }
    if errs.is_empty() {
        Ok(email)
    } else {
        Err(AppError::Validation(errs))
    }
}

#[utoipa::path(post, path = "/api/v1/auth/login", tag = "auth", request_body = LoginRequest, security(()),
    responses(
        (status = 200, description = "Signed in", body = Me),
        (status = 401, description = "Wrong credentials", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Bad origin", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Validation failed", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Rate limited", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn login(
    State(st): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    ApiJson(body): ApiJson<LoginRequest>,
) -> AppResult<Response> {
    let email = validate_login(&body)?;
    let email_key = format!("email:{email}");
    // fail closed: an unknown client address shares one bucket
    let ip_key = format!("ip:{}", ip.map_or_else(|| "unknown".to_string(), |i| i.to_string()));
    st.limiter
        .check(&[(email_key.as_str(), EMAIL_LIMIT), (ip_key.as_str(), IP_LIMIT)])
        .map_err(|retry_after_secs| AppError::RateLimited { retry_after_secs })?;

    let user = {
        let mut conn = st.pool.acquire().await?;
        store::auth::user_by_email(&mut conn, &email).await?
    };
    let hash = user.as_ref().map_or_else(|| st.dummy_hash.as_str().to_string(), |u| u.password_hash.clone());
    let permit = st.hash_permits.clone().acquire_owned().await.map_err(AppError::internal)?;
    let password = body.password;
    let ok = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        verify_password(&hash, &password)
    })
    .await
    .map_err(AppError::internal)?;
    let user = match (ok, user) {
        (true, Some(u)) => u,
        _ => {
            st.limiter.record_failure(&[&email_key, &ip_key]);
            return Err(AppError::Unauthorized("Email or password is incorrect."));
        }
    };
    st.limiter.reset(&email_key);

    let (token, token_hash) = new_token(st.cfg.session_secret.as_deref());
    let now = Utc::now();
    let ua = headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).map(|s| s.chars().take(512).collect::<String>());
    {
        let mut conn = st.pool.acquire().await?;
        store::auth::insert_session(&mut conn, &token_hash, user.id, now, now + IDLE, now + ABSOLUTE, ua.as_deref()).await?;
    }
    tracing::info!(user_id = user.id, "login");
    let me = shell(&st, User { id: user.id, email: user.email, display_name: user.display_name }).await?;
    let mut resp = Json(me).into_response();
    if let Some(c) = session_cookie(&token, IDLE.num_seconds(), st.cfg.cookie_secure) {
        resp.headers_mut().append(header::SET_COOKIE, c);
    }
    Ok(resp)
}

#[utoipa::path(post, path = "/api/v1/auth/logout", tag = "auth",
    responses(
        (status = 204, description = "Signed out"),
        (status = 401, description = "Unauthorized", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Bad origin", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn logout(State(st): State<AppState>, user: CurrentUser) -> AppResult<Response> {
    let mut conn = st.pool.acquire().await?;
    store::auth::delete_session(&mut conn, user.session_id).await?;
    let mut resp = StatusCode::NO_CONTENT.into_response();
    if let Some(c) = clear_cookie(st.cfg.cookie_secure) {
        resp.headers_mut().append(header::SET_COOKIE, c);
    }
    Ok(resp)
}

#[utoipa::path(get, path = "/api/v1/auth/me", tag = "auth",
    responses(
        (status = 200, description = "Current session context", body = Me),
        (status = 401, description = "Unauthorized", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn me(State(st): State<AppState>, user: CurrentUser) -> AppResult<Json<Me>> {
    Ok(Json(shell(&st, User { id: user.id, email: user.email, display_name: user.display_name }).await?))
}
