//! Sign-in, sign-out and the current user.

use std::time::Instant;

use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};

use crate::auth::{clear_cookie, create_session, session_cookie, verify_password, CurrentUser};
use crate::config::MAX_PASSWORD_LEN;
use crate::error::{ApiError, ApiResult};
use crate::extract::ApiJson;
use crate::rate_limit::{client_ip, Decision, PeerAddr};
use crate::state::AppState;

#[derive(Deserialize)]
pub struct SignInRequest {
    email: String,
    password: String,
}

#[derive(Serialize)]
pub struct MeUser {
    id: i64,
    email: String,
    display_name: String,
}

#[derive(Serialize)]
pub struct ProjectRef {
    id: i32,
    slug: String,
    name: String,
}

#[derive(Serialize)]
pub struct Me {
    user: MeUser,
    projects: Vec<ProjectRef>,
}

async fn load_me(state: &AppState, id: i64, email: String, display_name: String) -> ApiResult<Me> {
    let projects = sqlx::query_as!(
        ProjectRef,
        "SELECT id, slug, name FROM projects ORDER BY id"
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Me {
        user: MeUser {
            id,
            email,
            display_name,
        },
        projects,
    })
}

/// `POST /api/v1/auth/session`
pub async fn sign_in(
    State(state): State<AppState>,
    PeerAddr(peer): PeerAddr,
    headers: HeaderMap,
    ApiJson(body): ApiJson<SignInRequest>,
) -> ApiResult<Response> {
    let email = body.email.trim().to_lowercase();
    if email.is_empty() || email.len() > 254 || !email.contains('@') {
        return Err(ApiError::bad_request("email must be a valid address."));
    }
    if body.password.is_empty() || body.password.len() > MAX_PASSWORD_LEN {
        return Err(ApiError::bad_request("password must be 1-256 characters."));
    }

    // Rate limit before any database or argon2 work. Unknown client address = deny.
    let ip = client_ip(peer, &headers, state.config.trusted_proxy_hops).ok_or(
        ApiError::RateLimited {
            retry_after_secs: 60,
        },
    )?;
    let keys = [format!("ip:{ip}"), format!("email:{email}")];
    if let Decision::Deny { retry_after_secs } = state.limiter.check(&keys, Instant::now()) {
        tracing::warn!(%ip, "sign-in rate limited");
        return Err(ApiError::RateLimited { retry_after_secs });
    }

    let user = sqlx::query!(
        r#"SELECT id, email::text AS "email!", display_name, password_hash
           FROM users WHERE email = $1::text::citext"#,
        email
    )
    .fetch_optional(&state.pool)
    .await?;
    let ok = verify_password(
        user.as_ref().map(|u| u.password_hash.clone()),
        body.password,
    )
    .await;
    let user = match user {
        Some(u) if ok => u,
        _ => return Err(ApiError::unauthorized("Email or password is wrong.")),
    };

    let (token, expires_at) = create_session(&state.pool, user.id).await?;
    let me = load_me(&state, user.id, user.email, user.display_name).await?;
    let mut res = Json(me).into_response();
    if let Some(cookie) = session_cookie(&token, expires_at, state.config.insecure_cookies) {
        res.headers_mut().insert(header::SET_COOKIE, cookie);
    }
    tracing::info!(user_id = user.id, "signed in");
    Ok(res)
}

/// `DELETE /api/v1/auth/session`
pub async fn sign_out(State(state): State<AppState>, user: CurrentUser) -> ApiResult<Response> {
    sqlx::query!(
        "DELETE FROM sessions WHERE token_hash = $1",
        user.session_hash
    )
    .execute(&state.pool)
    .await?;
    let mut res = StatusCode::NO_CONTENT.into_response();
    res.headers_mut().insert(
        header::SET_COOKIE,
        clear_cookie(state.config.insecure_cookies),
    );
    Ok(res)
}

/// `GET /api/v1/me`
pub async fn me(State(state): State<AppState>, user: CurrentUser) -> ApiResult<Json<Me>> {
    Ok(Json(
        load_me(&state, user.id, user.email, user.display_name).await?,
    ))
}
