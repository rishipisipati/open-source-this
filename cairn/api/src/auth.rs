//! Sessions, password hashing, login rate limiting, CSRF origin check, auth middleware.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use axum::extract::{FromRequestParts, Request, State};
use axum::http::request::Parts;
use axum::http::{header, HeaderMap, HeaderValue, Method};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use base64::Engine;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::config::normalize_origin;
use crate::error::{ApiError, ApiResult};
use crate::AppState;

pub const COOKIE_NAME: &str = "cairn_session";
pub const IDLE_SECS: i64 = 12 * 3600;
pub const ABSOLUTE_SECS: i64 = 7 * 24 * 3600;
/// Refresh the sliding expiry when fewer than this many seconds remain.
pub const REFRESH_BELOW_SECS: i64 = 11 * 3600;
pub const MIN_PASSWORD_LEN: usize = 12;
pub const MAX_PASSWORD_LEN: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Teacher,
    Admin,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct CurrentUser {
    pub id: Uuid,
    pub email: String,
    pub name: String,
    pub role: Role,
}

impl CurrentUser {
    pub fn is_admin(&self) -> bool {
        self.role == Role::Admin
    }
    pub fn require_admin(&self) -> ApiResult<()> {
        if self.is_admin() {
            Ok(())
        } else {
            Err(ApiError::forbidden())
        }
    }
}

impl<S: Send + Sync> FromRequestParts<S> for CurrentUser {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts.extensions.get::<CurrentUser>().cloned().ok_or_else(ApiError::unauthenticated)
    }
}

pub fn parse_role(s: &str) -> Role {
    if s == "admin" {
        Role::Admin
    } else {
        Role::Teacher
    }
}

// ------------------------------------------------------------------ passwords

fn argon2() -> ApiResult<Argon2<'static>> {
    let params = Params::new(19_456, 2, 1, None).map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
}

/// Hash a new password. Every path that sets a password goes through here (length policy).
pub fn hash_password(password: &str) -> ApiResult<String> {
    if password.chars().count() < MIN_PASSWORD_LEN {
        return Err(ApiError::validation("password", format!("Use at least {MIN_PASSWORD_LEN} characters.")));
    }
    if password.len() > MAX_PASSWORD_LEN {
        return Err(ApiError::validation("password", format!("Use at most {MAX_PASSWORD_LEN} characters.")));
    }
    let mut salt = [0u8; 16];
    rand::rngs::OsRng.fill_bytes(&mut salt);
    let salt = SaltString::encode_b64(&salt).map_err(|e| ApiError::Internal(e.to_string()))?;
    let hash = argon2()?
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    Ok(hash.to_string())
}

pub fn verify_password(password: &str, phc: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(phc) else {
        return false;
    };
    match argon2() {
        Ok(a) => a.verify_password(password.as_bytes(), &parsed).is_ok(),
        Err(_) => false,
    }
}

/// A hash of a random password, verified for unknown emails (constant-ish timing).
pub fn dummy_hash() -> ApiResult<String> {
    let mut b = [0u8; 24];
    rand::rngs::OsRng.fill_bytes(&mut b);
    hash_password(&base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b))
}

// ------------------------------------------------------------------ tokens & cookies

pub fn new_token() -> String {
    let mut b = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut b);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

pub fn hash_token(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

pub fn session_cookie(token: &str, max_age: i64, secure: bool) -> Option<HeaderValue> {
    let mut s = format!("{COOKIE_NAME}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={}", max_age.max(0));
    if secure {
        s.push_str("; Secure");
    }
    HeaderValue::from_str(&s).ok()
}

pub fn clear_cookie(secure: bool) -> Option<HeaderValue> {
    session_cookie("", 0, secure)
}

pub fn read_cookie(headers: &HeaderMap) -> Option<String> {
    for v in headers.get_all(header::COOKIE) {
        let Ok(s) = v.to_str() else { continue };
        for part in s.split(';') {
            let mut kv = part.trim().splitn(2, '=');
            if kv.next() == Some(COOKIE_NAME) {
                if let Some(val) = kv.next() {
                    let val = val.trim().trim_matches('"');
                    if !val.is_empty() && val.len() <= 128 {
                        return Some(val.to_string());
                    }
                }
            }
        }
    }
    None
}

/// Create a server-side session; returns the Set-Cookie value.
pub async fn create_session(state: &AppState, user_id: Uuid) -> ApiResult<HeaderValue> {
    let token = new_token();
    let th = hash_token(&token);
    sqlx::query!(
        r#"INSERT INTO auth_sessions (token_hash, user_id, expires_at, absolute_expires_at)
           VALUES ($1, $2, now() + make_interval(secs => $3), now() + make_interval(secs => $4))"#,
        th,
        user_id,
        IDLE_SECS as f64,
        ABSOLUTE_SECS as f64
    )
    .execute(&state.pool)
    .await?;
    session_cookie(&token, IDLE_SECS, state.cfg.cookie_secure).ok_or_else(|| ApiError::Internal("cookie".into()))
}

/// Middleware: resolve the session, slide its expiry, and attach `CurrentUser`.
pub async fn require_auth(State(state): State<AppState>, mut req: Request, next: Next) -> Response {
    let Some(token) = read_cookie(req.headers()) else {
        return ApiError::unauthenticated().into_response();
    };
    let th = hash_token(&token);
    let row = match sqlx::query!(
        r#"SELECT u.id, u.email::text AS "email!", u.name, u.role,
                  EXTRACT(EPOCH FROM (s.expires_at - now()))::float8 AS "remaining!"
           FROM auth_sessions s JOIN users u ON u.id = s.user_id
           WHERE s.token_hash = $1 AND s.expires_at > now() AND s.absolute_expires_at > now()"#,
        th
    )
    .fetch_optional(&state.pool)
    .await
    {
        Ok(Some(r)) => r,
        Ok(None) => {
            let mut res = ApiError::unauthenticated().into_response();
            if let Some(c) = clear_cookie(state.cfg.cookie_secure) {
                res.headers_mut().append(header::SET_COOKIE, c);
            }
            return res;
        }
        Err(e) => return ApiError::from(e).into_response(),
    };
    let mut refresh: Option<HeaderValue> = None;
    if row.remaining < REFRESH_BELOW_SECS as f64 {
        match sqlx::query_scalar!(
            r#"UPDATE auth_sessions
               SET expires_at = LEAST(now() + make_interval(secs => $2), absolute_expires_at), last_seen_at = now()
               WHERE token_hash = $1
               RETURNING EXTRACT(EPOCH FROM (expires_at - now()))::float8 AS "remaining!""#,
            th,
            IDLE_SECS as f64
        )
        .fetch_one(&state.pool)
        .await
        {
            Ok(rem) => refresh = session_cookie(&token, rem.floor() as i64, state.cfg.cookie_secure),
            Err(e) => return ApiError::from(e).into_response(),
        }
    }
    req.extensions_mut().insert(CurrentUser { id: row.id, email: row.email, name: row.name, role: parse_role(&row.role) });
    let mut res = next.run(req).await;
    if let Some(c) = refresh {
        res.headers_mut().append(header::SET_COOKIE, c);
    }
    res
}

// ------------------------------------------------------------------ CSRF

fn origin_of_url(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let host = rest.split(['/', '?', '#']).next()?;
    if host.is_empty() {
        return None;
    }
    Some(normalize_origin(&format!("{scheme}://{host}")))
}

/// Middleware: unsafe methods must carry an allowed Origin (or Referer origin).
pub async fn check_origin(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let safe = matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    if !safe {
        let h = req.headers();
        let origin = h
            .get(header::ORIGIN)
            .and_then(|v| v.to_str().ok())
            .filter(|s| !s.is_empty() && *s != "null")
            .map(normalize_origin)
            .or_else(|| h.get(header::REFERER).and_then(|v| v.to_str().ok()).and_then(origin_of_url));
        let ok = origin.map(|o| state.cfg.allowed_origins.contains(&o)).unwrap_or(false);
        if !ok {
            return ApiError::bad_origin().into_response();
        }
    }
    next.run(req).await
}

// ------------------------------------------------------------------ client IP & rate limit

/// Client IP: the socket peer, unless `hops` trusted proxies append X-Forwarded-For,
/// in which case the hops-th entry from the right is the client.
pub fn client_ip(peer: SocketAddr, headers: &HeaderMap, hops: usize) -> IpAddr {
    if hops == 0 {
        return peer.ip();
    }
    let mut entries: Vec<String> = Vec::new();
    for v in headers.get_all("x-forwarded-for") {
        if let Ok(s) = v.to_str() {
            entries.extend(s.split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()));
        }
    }
    if entries.len() >= hops {
        if let Ok(ip) = entries[entries.len() - hops].parse::<IpAddr>() {
            return ip;
        }
    }
    peer.ip()
}

pub const MAX_FAILURES: usize = 10;
pub const MAX_FAILURES_PER_IP: usize = 50;
pub const WINDOW: Duration = Duration::from_secs(15 * 60);
const MAX_KEYS: usize = 100_000;

/// In-process login limiter: 10 failures / 15 min per (IP, email), 50 per IP. Fails closed.
#[derive(Default)]
pub struct RateLimiter {
    inner: Mutex<HashMap<(IpAddr, String), Vec<Instant>>>,
}

impl RateLimiter {
    fn keys(ip: IpAddr, email: &str) -> [((IpAddr, String), usize); 2] {
        [((ip, email.to_ascii_lowercase()), MAX_FAILURES), ((ip, "*".to_string()), MAX_FAILURES_PER_IP)]
    }

    /// Ok if an attempt is allowed; Err(retry_after_secs) otherwise (also on internal failure).
    pub fn check(&self, ip: IpAddr, email: &str) -> Result<(), u64> {
        let Ok(mut map) = self.inner.lock() else {
            return Err(WINDOW.as_secs());
        };
        let now = Instant::now();
        let mut retry = 0u64;
        for (key, limit) in Self::keys(ip, email) {
            if let Some(v) = map.get_mut(&key) {
                v.retain(|t| now.duration_since(*t) < WINDOW);
                if v.len() >= limit {
                    let oldest = v.iter().min().copied().unwrap_or(now);
                    let wait = WINDOW.saturating_sub(now.duration_since(oldest)).as_secs().max(1);
                    retry = retry.max(wait);
                }
            }
        }
        if retry > 0 {
            Err(retry)
        } else {
            Ok(())
        }
    }

    pub fn record_failure(&self, ip: IpAddr, email: &str) -> Result<(), u64> {
        let Ok(mut map) = self.inner.lock() else {
            return Err(WINDOW.as_secs());
        };
        let now = Instant::now();
        if map.len() >= MAX_KEYS {
            map.retain(|_, v| v.iter().any(|t| now.duration_since(*t) < WINDOW));
            if map.len() >= MAX_KEYS {
                return Err(60);
            }
        }
        for (key, _) in Self::keys(ip, email) {
            map.entry(key).or_default().push(now);
        }
        Ok(())
    }

    pub fn clear(&self, ip: IpAddr, email: &str) {
        if let Ok(mut map) = self.inner.lock() {
            map.remove(&(ip, email.to_ascii_lowercase()));
        }
    }

    pub fn prune(&self) {
        if let Ok(mut map) = self.inner.lock() {
            let now = Instant::now();
            map.retain(|_, v| {
                v.retain(|t| now.duration_since(*t) < WINDOW);
                !v.is_empty()
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xff_parsing() {
        let peer: SocketAddr = "10.0.0.5:4000".parse().expect("addr");
        let mut h = HeaderMap::new();
        h.insert("x-forwarded-for", HeaderValue::from_static("1.2.3.4, 5.6.7.8"));
        assert_eq!(client_ip(peer, &h, 0).to_string(), "10.0.0.5");
        assert_eq!(client_ip(peer, &h, 1).to_string(), "5.6.7.8");
        assert_eq!(client_ip(peer, &h, 2).to_string(), "1.2.3.4");
        assert_eq!(client_ip(peer, &h, 3).to_string(), "10.0.0.5");
    }

    #[test]
    fn limiter_blocks_after_ten() {
        let l = RateLimiter::default();
        let ip: IpAddr = "1.1.1.1".parse().expect("ip");
        for _ in 0..MAX_FAILURES {
            assert!(l.check(ip, "a@b.c").is_ok());
            assert!(l.record_failure(ip, "A@b.c").is_ok());
        }
        assert!(l.check(ip, "a@b.c").is_err());
        assert!(l.check(ip, "other@b.c").is_ok());
        l.clear(ip, "a@b.c");
        assert!(l.check(ip, "a@b.c").is_ok());
    }

    #[test]
    fn password_policy() {
        assert!(hash_password("short").is_err());
        let h = hash_password("cairn-demo-2026").expect("hash");
        assert!(h.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"));
        assert!(verify_password("cairn-demo-2026", &h));
        assert!(!verify_password("cairn-demo-2027", &h));
    }

    #[test]
    fn cookie_parse() {
        let mut h = HeaderMap::new();
        h.insert(header::COOKIE, HeaderValue::from_static("a=1; cairn_session=abc; b=2"));
        assert_eq!(read_cookie(&h).as_deref(), Some("abc"));
        assert_eq!(origin_of_url("https://x.org:8443/a/b?c").as_deref(), Some("https://x.org:8443"));
    }
}
