//! Sign-in, server-side sessions (sliding expiry, re-issued cookie), the Origin CSRF guard and
//! the login rate limiter.

use std::collections::HashMap;
use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use argon2::password_hash::SaltString;
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use axum::extract::{ConnectInfo, FromRequestParts, Request, State};
use axum::http::request::Parts;
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand_core::{OsRng, RngCore};
use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::config::MIN_PASSWORD_LEN;
use crate::error::{AppError, AppResult, Problem};
use crate::extract::ApiJson;
use crate::models::{LoginRequest, Me, User};
use crate::state::AppState;

pub const SESSION_COOKIE: &str = "muster_session";
const SESSION_IDLE: time::Duration = time::Duration::hours(12);
const SESSION_TOUCH_EVERY: time::Duration = time::Duration::seconds(60);
const MAX_PASSWORD_LEN: usize = 256;

// ------------------------------------------------------------------ passwords and tokens

/// Hash a password that is being set. Enforces the minimum length on every path that sets one.
pub fn hash_password(password: &str) -> AppResult<String> {
    if password.chars().count() < MIN_PASSWORD_LEN {
        return Err(AppError::validation("password", format!("Use at least {MIN_PASSWORD_LEN} characters.")));
    }
    if password.len() > MAX_PASSWORD_LEN {
        return Err(AppError::validation("password", "Use at most 256 characters."));
    }
    hash_password_unchecked(password)
}

/// argon2id (m=19 MiB, t=2, p=1) PHC string. Only for the timing dummy and via `hash_password`.
pub(crate) fn hash_password_unchecked(password: &str) -> AppResult<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| AppError::Internal(format!("argon2: {e}")))
}

pub fn verify_password(hash: &str, password: &str) -> bool {
    match PasswordHash::new(hash) {
        Ok(parsed) => Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok(),
        Err(_) => false,
    }
}

/// 32 random bytes, base64url. Returns (raw token, sha256 hash to store).
pub fn new_token() -> (String, Vec<u8>) {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    let raw = URL_SAFE_NO_PAD.encode(bytes);
    let hash = hash_token(&raw);
    (raw, hash)
}

pub fn hash_token(raw: &str) -> Vec<u8> {
    Sha256::digest(raw.as_bytes()).to_vec()
}

// ------------------------------------------------------------------ rate limiting

#[derive(Clone, Copy)]
pub struct Rule {
    pub max_failures: u32,
    pub window: Duration,
    pub lock: Duration,
}

/// Unknown emails get the same lockout as real accounts (no enumeration via 429).
pub const EMAIL_RULE: Rule =
    Rule { max_failures: 5, window: Duration::from_secs(15 * 60), lock: Duration::from_secs(60) };
/// Per client IP, across all emails.
pub const IP_RULE: Rule =
    Rule { max_failures: 30, window: Duration::from_secs(10 * 60), lock: Duration::from_secs(300) };
const LIMITER_MAX_KEYS: usize = 50_000;

struct Entry {
    failures: u32,
    first: Instant,
    locked_until: Option<Instant>,
}

/// In-memory failure counters. Fails closed: a poisoned lock or a full table denies the attempt.
#[derive(Default)]
pub struct LoginLimiter {
    map: Mutex<HashMap<String, Entry>>,
}

fn retry_secs(until: Instant, now: Instant) -> u64 {
    until.saturating_duration_since(now).as_secs().max(1)
}

impl LoginLimiter {
    pub fn check(&self, key: &str) -> AppResult<()> {
        let map = self.map.lock().map_err(|_| AppError::RateLimited { retry_after: 60 })?;
        let now = Instant::now();
        if let Some(until) = map.get(key).and_then(|e| e.locked_until) {
            if until > now {
                return Err(AppError::RateLimited { retry_after: retry_secs(until, now) });
            }
        }
        Ok(())
    }

    pub fn record_failure(&self, key: &str, rule: Rule) -> AppResult<()> {
        let mut map = self.map.lock().map_err(|_| AppError::RateLimited { retry_after: 60 })?;
        let now = Instant::now();
        if map.len() >= LIMITER_MAX_KEYS && !map.contains_key(key) {
            map.retain(|_, e| match e.locked_until {
                Some(until) => until > now,
                None => now.duration_since(e.first) < rule.window.max(IP_RULE.window),
            });
            if map.len() >= LIMITER_MAX_KEYS {
                return Err(AppError::RateLimited { retry_after: 60 });
            }
        }
        let e = map.entry(key.to_string()).or_insert(Entry { failures: 0, first: now, locked_until: None });
        let lock_expired = e.locked_until.is_some_and(|u| u <= now);
        if lock_expired || now.duration_since(e.first) > rule.window {
            *e = Entry { failures: 0, first: now, locked_until: None };
        }
        e.failures += 1;
        if e.failures >= rule.max_failures {
            e.locked_until = Some(now + rule.lock);
            e.failures = 0;
            e.first = now;
        }
        Ok(())
    }

    pub fn reset(&self, key: &str) {
        if let Ok(mut map) = self.map.lock() {
            map.remove(key);
        }
    }
}

/// The TCP peer address, if the server was started with connect info.
pub struct ClientAddr(pub Option<SocketAddr>);

impl<S: Send + Sync> FromRequestParts<S> for ClientAddr {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        Ok(ClientAddr(parts.extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0)))
    }
}

/// Client IP: the socket peer unless `hops` trusted proxies append to X-Forwarded-For, in which
/// case the entry `hops` from the right. None (caller fails closed) when it cannot be determined.
pub fn client_ip(headers: &HeaderMap, peer: Option<SocketAddr>, hops: usize) -> Option<IpAddr> {
    if hops == 0 {
        return peer.map(|p| p.ip());
    }
    let entries: Vec<&str> = headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if entries.len() < hops {
        return None;
    }
    entries[entries.len() - hops].parse().ok()
}

// ------------------------------------------------------------------ sessions

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub user_id: Uuid,
    pub email: String,
    pub display_name: String,
    pub token_hash: Vec<u8>,
    pub expires_at: OffsetDateTime,
}

fn session_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|kv| kv.trim().strip_prefix("muster_session="))
        .find(|t| !t.is_empty() && t.len() <= 128)
        .map(str::to_string)
}

fn cookie_header(state: &AppState, token: &str, max_age: i64) -> AppResult<HeaderValue> {
    let secure = if state.config.cookie_secure { "; Secure" } else { "" };
    let v = format!("{SESSION_COOKIE}={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age={max_age}{secure}");
    HeaderValue::from_str(&v).map_err(|e| AppError::Internal(format!("cookie header: {e}")))
}

async fn load_session(state: &AppState, token: &str) -> AppResult<Option<(AuthUser, bool)>> {
    let hash = hash_token(token);
    let row = sqlx::query!(
        r#"SELECT s.user_id, s.last_seen_at, s.expires_at, s.absolute_expires_at, u.email, u.display_name
           FROM sessions s JOIN users u ON u.id = s.user_id
           WHERE s.token_hash = $1 AND s.expires_at > now() AND s.absolute_expires_at > now()"#,
        &hash
    )
    .fetch_optional(&state.db)
    .await?;
    let Some(row) = row else { return Ok(None) };
    let now = OffsetDateTime::now_utc();
    let mut expires_at = row.expires_at;
    let mut slid = false;
    if now - row.last_seen_at >= SESSION_TOUCH_EVERY {
        expires_at = (now + SESSION_IDLE).min(row.absolute_expires_at);
        sqlx::query!(
            "UPDATE sessions SET last_seen_at = $2, expires_at = $3 WHERE token_hash = $1",
            &hash,
            now,
            expires_at
        )
        .execute(&state.db)
        .await?;
        slid = true;
    }
    Ok(Some((
        AuthUser {
            user_id: row.user_id,
            email: row.email,
            display_name: row.display_name,
            token_hash: hash,
            expires_at,
        },
        slid,
    )))
}

/// Route layer for every cookie-authenticated endpoint: 401 without a live session; slides the
/// session and re-issues the cookie with the new Max-Age.
pub async fn require_session(State(state): State<AppState>, mut req: Request, next: Next) -> Response {
    let Some(token) = session_token(req.headers()) else {
        return AppError::Unauthorized.into_response();
    };
    match load_session(&state, &token).await {
        Ok(Some((user, slid))) => {
            let max_age = (user.expires_at - OffsetDateTime::now_utc()).whole_seconds().max(0);
            req.extensions_mut().insert(user);
            let mut resp = next.run(req).await;
            if slid && !resp.headers().contains_key(header::SET_COOKIE) {
                match cookie_header(&state, &token, max_age) {
                    Ok(v) => {
                        resp.headers_mut().insert(header::SET_COOKIE, v);
                    }
                    Err(e) => return e.into_response(),
                }
            }
            resp
        }
        Ok(None) => AppError::Unauthorized.into_response(),
        Err(e) => e.into_response(),
    }
}

/// CSRF guard for cookie routes: unsafe methods need `Origin` equal to MUSTER_PUBLIC_ORIGIN.
pub async fn check_origin(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let safe = matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    if !safe {
        let ok = req
            .headers()
            .get(header::ORIGIN)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|o| o == state.config.public_origin);
        if !ok {
            return AppError::BadOrigin.into_response();
        }
    }
    next.run(req).await
}

// ------------------------------------------------------------------ handlers

#[utoipa::path(post, path = "/api/auth/login", tag = "auth", operation_id = "login",
    security(()),
    request_body = LoginRequest,
    responses(
        (status = 200, description = "Signed in.", body = Me),
        (status = 401, description = "Email and password do not match.", body = Problem),
        (status = 403, description = "Origin header missing or not the console origin.", body = Problem),
        (status = 422, description = "Validation failed.", body = Problem),
        (status = 429, description = "Too many failed sign-ins.", body = Problem),
    ))]
pub async fn login(
    State(state): State<AppState>,
    ClientAddr(peer): ClientAddr,
    headers: HeaderMap,
    ApiJson(body): ApiJson<LoginRequest>,
) -> AppResult<Response> {
    // Fail closed: without a client address the attempt cannot be rate limited.
    let ip =
        client_ip(&headers, peer, state.config.trusted_proxy_hops).ok_or(AppError::RateLimited { retry_after: 60 })?;
    let ip_key = format!("ip:{ip}");
    state.limiter.check(&ip_key)?;

    let email = body.email.trim().to_lowercase();
    let mut errors = Vec::new();
    if email.is_empty() || email.len() > 254 || !email.contains('@') {
        errors.push(crate::error::FieldError { field: "email".into(), message: "Enter your email address.".into() });
    }
    if body.password.is_empty() || body.password.len() > MAX_PASSWORD_LEN {
        errors.push(crate::error::FieldError { field: "password".into(), message: "Enter your password.".into() });
    }
    if !errors.is_empty() {
        return Err(AppError::Validation(errors));
    }
    let email_key = format!("email:{email}");
    state.limiter.check(&email_key)?;

    let user = sqlx::query!(
        "SELECT id, email, display_name, password_hash, locked_until FROM users WHERE lower(email) = $1",
        email
    )
    .fetch_optional(&state.db)
    .await?;
    let now = OffsetDateTime::now_utc();
    if let Some(until) = user.as_ref().and_then(|u| u.locked_until) {
        if until > now {
            let secs = (until - now).whole_seconds().max(1) as u64;
            return Err(AppError::RateLimited { retry_after: secs });
        }
    }

    let hash = user.as_ref().map(|u| u.password_hash.clone()).unwrap_or_else(|| state.dummy_hash.to_string());
    let password = body.password;
    let ok = tokio::task::spawn_blocking(move || verify_password(&hash, &password))
        .await
        .map_err(|e| AppError::Internal(format!("verify task: {e}")))?;

    let Some(user) = user else {
        state.limiter.record_failure(&email_key, EMAIL_RULE)?;
        state.limiter.record_failure(&ip_key, IP_RULE)?;
        return Err(AppError::InvalidCredentials);
    };
    if !ok {
        sqlx::query!(
            r#"UPDATE users SET
                 locked_until = CASE WHEN failed_logins + 1 >= 5 THEN now() + interval '60 seconds' ELSE locked_until END,
                 failed_logins = CASE WHEN failed_logins + 1 >= 5 THEN 0 ELSE failed_logins + 1 END
               WHERE id = $1"#,
            user.id
        )
        .execute(&state.db)
        .await?;
        state.limiter.record_failure(&ip_key, IP_RULE)?;
        return Err(AppError::InvalidCredentials);
    }

    sqlx::query!("UPDATE users SET failed_logins = 0, locked_until = NULL WHERE id = $1", user.id)
        .execute(&state.db)
        .await?;
    state.limiter.reset(&email_key);

    let (token, token_hash) = new_token();
    let expires_at = sqlx::query_scalar!(
        r#"INSERT INTO sessions (token_hash, user_id, expires_at, absolute_expires_at)
           VALUES ($1, $2, now() + interval '12 hours', now() + interval '7 days')
           RETURNING expires_at"#,
        &token_hash,
        user.id
    )
    .fetch_one(&state.db)
    .await?;
    let max_age = (expires_at - OffsetDateTime::now_utc()).whole_seconds().max(0);
    let cookie = cookie_header(&state, &token, max_age)?;
    tracing::info!(user_id = %user.id, "signed in");
    let me = Me {
        user: User { id: user.id, email: user.email, display_name: user.display_name },
        session_expires_at: expires_at,
    };
    let mut resp = Json(me).into_response();
    resp.headers_mut().insert(header::SET_COOKIE, cookie);
    Ok(resp)
}

#[utoipa::path(post, path = "/api/auth/logout", tag = "auth", operation_id = "logout",
    responses(
        (status = 204, description = "Session deleted; cookie cleared with Max-Age=0."),
        (status = 401, description = "No valid session.", body = Problem),
        (status = 403, description = "Bad origin.", body = Problem),
    ))]
pub async fn logout(State(state): State<AppState>, Extension(user): Extension<AuthUser>) -> AppResult<Response> {
    sqlx::query!("DELETE FROM sessions WHERE token_hash = $1", &user.token_hash).execute(&state.db).await?;
    let mut resp = StatusCode::NO_CONTENT.into_response();
    resp.headers_mut().insert(header::SET_COOKIE, cookie_header(&state, "", 0)?);
    Ok(resp)
}

#[utoipa::path(get, path = "/api/auth/me", tag = "auth", operation_id = "getMe",
    responses(
        (status = 200, description = "Signed-in user.", body = Me),
        (status = 401, description = "No valid session.", body = Problem),
    ))]
pub async fn me(Extension(user): Extension<AuthUser>) -> Json<Me> {
    Json(Me {
        user: User { id: user.user_id, email: user.email, display_name: user.display_name },
        session_expires_at: user.expires_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_min_length_enforced() {
        assert!(matches!(hash_password("short"), Err(AppError::Validation(_))));
        let h = hash_password("long-enough-password").ok();
        assert!(h.as_deref().is_some_and(|h| h.starts_with("$argon2id$")));
        assert!(h.is_some_and(|h| verify_password(&h, "long-enough-password")));
    }

    #[test]
    fn client_ip_uses_socket_unless_hops_configured() {
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-for", HeaderValue::from_static("6.6.6.6, 1.2.3.4, 10.0.0.2"));
        let peer = Some(SocketAddr::from(([10, 0, 0, 9], 4000)));
        assert_eq!(client_ip(&headers, peer, 0), Some(IpAddr::from([10, 0, 0, 9])));
        assert_eq!(client_ip(&headers, peer, 2), Some(IpAddr::from([1, 2, 3, 4])));
        assert_eq!(client_ip(&headers, peer, 1), Some(IpAddr::from([10, 0, 0, 2])));
        assert_eq!(client_ip(&headers, peer, 4), None);
        assert_eq!(client_ip(&HeaderMap::new(), None, 0), None);
    }

    #[test]
    fn limiter_locks_after_max_failures() {
        let l = LoginLimiter::default();
        let rule = Rule { max_failures: 3, window: Duration::from_secs(60), lock: Duration::from_secs(60) };
        for _ in 0..2 {
            assert!(l.record_failure("k", rule).is_ok());
            assert!(l.check("k").is_ok());
        }
        assert!(l.record_failure("k", rule).is_ok());
        assert!(matches!(l.check("k"), Err(AppError::RateLimited { .. })));
        l.reset("k");
        assert!(l.check("k").is_ok());
    }
}
