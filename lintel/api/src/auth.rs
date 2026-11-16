//! Sessions (cookie -> server-side row), admin extractors, CSRF origin check, login rate limiting.

use crate::crypto::{random_token, sha256};
use crate::error::AppError;
use crate::state::AppState;
use axum::extract::{ConnectInfo, FromRequestParts, Request, State};
use axum::http::header::{CONTENT_LENGTH, CONTENT_TYPE, COOKIE, ORIGIN, SET_COOKIE, TRANSFER_ENCODING};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, Method};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use uuid::Uuid;

pub const SESSION_COOKIE: &str = "lintel_session";
pub const MIN_PASSWORD_LEN: usize = 12;
pub const MAX_PASSWORD_LEN: usize = 1024;
const IDLE_SECS: i64 = 12 * 3600;
const ABSOLUTE_SECS: i64 = 7 * 24 * 3600;

/// The signed-in user for this request (inserted by [`session_layer`]).
#[derive(Debug, Clone)]
pub struct CurrentSession {
    pub session_id: Uuid,
    pub user_id: Uuid,
    pub email: String,
    pub display_name: String,
    pub is_admin: bool,
    pub created_at: DateTime<Utc>,
    pub mfa_verified_at: Option<DateTime<Utc>>,
    pub mfa_factor: Option<String>,
}

pub fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    headers.get_all(COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).find_map(|kv| {
        let (k, v) = kv.trim().split_once('=')?;
        (k == name && !v.is_empty()).then(|| v.to_string())
    })
}

pub fn session_cookie(token: &str, secure: bool) -> String {
    let sec = if secure { "; Secure" } else { "" };
    format!("{SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={IDLE_SECS}{sec}")
}

pub fn clear_cookie(secure: bool) -> String {
    let sec = if secure { "; Secure" } else { "" };
    format!("{SESSION_COOKIE}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0{sec}")
}

/// Creates a session row and returns the raw cookie token (only its SHA-256 is stored).
pub async fn create_session(
    st: &AppState,
    user_id: Uuid,
    ip: Option<IpAddr>,
    user_agent: Option<&str>,
) -> Result<String, AppError> {
    let token = random_token();
    let hash = sha256(token.as_bytes());
    let ip = ip.map(sqlx::types::ipnetwork::IpNetwork::from);
    let ua = user_agent.map(|s| s.chars().take(512).collect::<String>());
    sqlx::query!(
        r#"INSERT INTO sessions (id, token_hash, user_id, expires_at, absolute_expires_at, ip, user_agent)
           VALUES ($1, $2, $3, now() + make_interval(secs => $4), now() + make_interval(secs => $5), $6, $7)"#,
        Uuid::now_v7(),
        hash,
        user_id,
        IDLE_SECS as f64,
        ABSOLUTE_SECS as f64,
        ip,
        ua
    )
    .execute(&st.pool)
    .await?;
    Ok(token)
}

async fn load_session(st: &AppState, token: &str) -> Result<Option<(CurrentSession, bool)>, AppError> {
    let hash = sha256(token.as_bytes());
    let row = sqlx::query!(
        r#"SELECT s.id, s.user_id, s.created_at, s.mfa_verified_at, s.mfa_factor,
                  (s.last_seen_at < now() - interval '5 minutes') AS "stale!",
                  u.email, u.display_name, u.is_admin, u.status
           FROM sessions s JOIN users u ON u.id = s.user_id
           WHERE s.token_hash = $1 AND s.expires_at > now() AND s.absolute_expires_at > now()"#,
        hash
    )
    .fetch_optional(&st.pool)
    .await?;
    let Some(r) = row else { return Ok(None) };
    if r.status != "active" {
        return Ok(None);
    }
    if r.stale {
        sqlx::query!(
            r#"UPDATE sessions SET last_seen_at = now(),
                   expires_at = LEAST(now() + make_interval(secs => $2), absolute_expires_at)
               WHERE id = $1"#,
            r.id,
            IDLE_SECS as f64
        )
        .execute(&st.pool)
        .await?;
    }
    Ok(Some((
        CurrentSession {
            session_id: r.id,
            user_id: r.user_id,
            email: r.email,
            display_name: r.display_name,
            is_admin: r.is_admin,
            created_at: r.created_at,
            mfa_verified_at: r.mfa_verified_at,
            mfa_factor: r.mfa_factor,
        },
        r.stale,
    )))
}

/// Resolves the session cookie; on a sliding-expiry bump re-issues the cookie with a fresh Max-Age.
pub async fn session_layer(State(st): State<AppState>, mut req: Request, next: Next) -> Response {
    let mut reissue = None;
    if let Some(token) = cookie_value(req.headers(), SESSION_COOKIE) {
        match load_session(&st, &token).await {
            Ok(Some((sess, bumped))) => {
                if bumped {
                    reissue = Some(token);
                }
                req.extensions_mut().insert(sess);
            }
            Ok(None) => {}
            Err(e) => return e.into_response(),
        }
    }
    let mut res = next.run(req).await;
    if let Some(token) = reissue {
        if !res.headers().contains_key(SET_COOKIE) {
            if let Ok(v) = HeaderValue::from_str(&session_cookie(&token, st.cfg.cookie_secure)) {
                res.headers_mut().append(SET_COOKIE, v);
            }
        }
    }
    res
}

/// CSRF: unsafe methods need an allowed `Origin`, and a body must be JSON.
pub async fn csrf_layer(State(st): State<AppState>, req: Request, next: Next) -> Response {
    let m = req.method();
    if m != Method::GET && m != Method::HEAD && m != Method::OPTIONS {
        let origin = req.headers().get(ORIGIN).and_then(|v| v.to_str().ok()).map(|o| o.trim_end_matches('/').to_ascii_lowercase());
        let allowed = match origin.as_deref() {
            Some(o) => o == st.cfg.public_origin || st.cfg.dev_origin.as_deref() == Some(o),
            None => false,
        };
        if !allowed {
            return AppError::Csrf.into_response();
        }
        let has_body = req.headers().contains_key(TRANSFER_ENCODING)
            || req
                .headers()
                .get(CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok())
                .is_some_and(|n| n > 0);
        let is_json = req
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.split(';').next().is_some_and(|t| t.trim().eq_ignore_ascii_case("application/json")));
        if has_body && !is_json {
            return AppError::UnsupportedMediaType.into_response();
        }
    }
    next.run(req).await
}

/// Any signed-in user.
pub struct AuthUser(pub CurrentSession);

impl<S: Send + Sync> FromRequestParts<S> for AuthUser {
    type Rejection = AppError;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, AppError> {
        parts
            .extensions
            .get::<CurrentSession>()
            .cloned()
            .map(AuthUser)
            .ok_or(AppError::Unauthenticated("Your session has expired."))
    }
}

/// A signed-in admin (`users.is_admin` read on every request).
pub struct AdminUser(pub CurrentSession);

impl<S: Send + Sync> FromRequestParts<S> for AdminUser {
    type Rejection = AppError;
    async fn from_request_parts(parts: &mut Parts, s: &S) -> Result<Self, AppError> {
        let AuthUser(sess) = AuthUser::from_request_parts(parts, s).await?;
        if !sess.is_admin {
            return Err(AppError::NotAdmin);
        }
        Ok(AdminUser(sess))
    }
}

/// Client IP: the socket peer, or the X-Forwarded-For entry added by the outermost of
/// `LINTEL_TRUSTED_PROXY_HOPS` trusted proxies. `None` if neither is available.
pub fn client_ip(headers: &HeaderMap, peer: Option<IpAddr>, hops: usize) -> Option<IpAddr> {
    if hops == 0 {
        return peer;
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
        return peer;
    }
    entries[entries.len() - hops].parse().ok().or(peer)
}

/// Extractor for the resolved client IP.
pub struct ClientIp(pub Option<IpAddr>);

impl FromRequestParts<AppState> for ClientIp {
    type Rejection = AppError;
    async fn from_request_parts(parts: &mut Parts, st: &AppState) -> Result<Self, AppError> {
        let peer = parts.extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip());
        Ok(ClientIp(client_ip(&parts.headers, peer, st.cfg.trusted_proxy_hops)))
    }
}

const IP_WINDOW: Duration = Duration::from_secs(60);
const IP_LIMIT: usize = 20;
const EMAIL_WINDOW: Duration = Duration::from_secs(15 * 60);
const EMAIL_LIMIT: usize = 5;
const MAX_KEYS: usize = 100_000;

#[derive(Default)]
struct LimState {
    ip: HashMap<IpAddr, VecDeque<Instant>>,
    email: HashMap<String, VecDeque<Instant>>,
}

fn prune(q: &mut VecDeque<Instant>, window: Duration, now: Instant) {
    while q.front().is_some_and(|t| now.duration_since(*t) >= window) {
        q.pop_front();
    }
}

fn retry_after(q: &VecDeque<Instant>, window: Duration, now: Instant) -> u64 {
    q.front().map(|t| window.saturating_sub(now.duration_since(*t)).as_secs().max(1)).unwrap_or(1)
}

/// In-process login limiter (single api replica): 20 attempts/min per IP, 5 failures/15 min per email.
/// Fails closed: unknown client IP, a poisoned lock or a full table all refuse the attempt.
#[derive(Default)]
pub struct RateLimiter {
    inner: Mutex<LimState>,
}

impl RateLimiter {
    pub fn check_attempt(&self, ip: Option<IpAddr>, email: &str) -> Result<(), u64> {
        let ip = ip.ok_or(60u64)?;
        let mut st = self.inner.lock().map_err(|_| 60u64)?;
        let now = Instant::now();
        if st.ip.len() + st.email.len() > MAX_KEYS {
            st.ip.retain(|_, q| {
                prune(q, IP_WINDOW, now);
                !q.is_empty()
            });
            st.email.retain(|_, q| {
                prune(q, EMAIL_WINDOW, now);
                !q.is_empty()
            });
            if st.ip.len() + st.email.len() > MAX_KEYS {
                return Err(60);
            }
        }
        if let Some(q) = st.email.get_mut(email) {
            prune(q, EMAIL_WINDOW, now);
            if q.len() >= EMAIL_LIMIT {
                return Err(retry_after(q, EMAIL_WINDOW, now));
            }
        }
        let q = st.ip.entry(ip).or_default();
        prune(q, IP_WINDOW, now);
        if q.len() >= IP_LIMIT {
            return Err(retry_after(q, IP_WINDOW, now));
        }
        q.push_back(now);
        Ok(())
    }

    pub fn record_failure(&self, email: &str) {
        if let Ok(mut st) = self.inner.lock() {
            st.email.entry(email.to_string()).or_default().push_back(Instant::now());
        }
    }

    pub fn clear_failures(&self, email: &str) {
        if let Ok(mut st) = self.inner.lock() {
            st.email.remove(email);
        }
    }

    /// Drops expired entries (called periodically).
    pub fn sweep(&self) {
        if let Ok(mut st) = self.inner.lock() {
            let now = Instant::now();
            st.ip.retain(|_, q| {
                prune(q, IP_WINDOW, now);
                !q.is_empty()
            });
            st.email.retain(|_, q| {
                prune(q, EMAIL_WINDOW, now);
                !q.is_empty()
            });
        }
    }
}

pub fn validate_password(field: &str, pw: &str) -> Result<(), AppError> {
    let n = pw.chars().count();
    if n < MIN_PASSWORD_LEN {
        return Err(AppError::field(field, format!("Use at least {MIN_PASSWORD_LEN} characters.")));
    }
    if pw.len() > MAX_PASSWORD_LEN {
        return Err(AppError::field(field, format!("Use at most {MAX_PASSWORD_LEN} characters.")));
    }
    Ok(())
}

pub async fn hash_password_blocking(pw: String) -> Result<String, AppError> {
    tokio::task::spawn_blocking(move || crate::crypto::hash_password(&pw)).await?.map_err(AppError::Internal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xff_hops() {
        let mut h = HeaderMap::new();
        h.insert("x-forwarded-for", HeaderValue::from_static("6.6.6.6, 1.2.3.4, 10.0.0.1"));
        let peer: Option<IpAddr> = "10.0.0.2".parse().ok();
        assert_eq!(client_ip(&h, peer, 0), peer);
        assert_eq!(client_ip(&h, peer, 1), "10.0.0.1".parse().ok());
        assert_eq!(client_ip(&h, peer, 2), "1.2.3.4".parse().ok());
        assert_eq!(client_ip(&h, peer, 5), peer);
    }

    #[test]
    fn limiter_fails_closed_and_limits() {
        let l = RateLimiter::default();
        assert!(l.check_attempt(None, "a@b.c").is_err());
        let ip: Option<IpAddr> = "1.1.1.1".parse().ok();
        for _ in 0..IP_LIMIT {
            assert!(l.check_attempt(ip, "x@y.z").is_ok());
        }
        assert!(l.check_attempt(ip, "x@y.z").is_err());
        let ip2: Option<IpAddr> = "2.2.2.2".parse().ok();
        for _ in 0..EMAIL_LIMIT {
            l.record_failure("v@w.x");
        }
        assert!(l.check_attempt(ip2, "v@w.x").is_err());
        l.clear_failures("v@w.x");
        assert!(l.check_attempt(ip2, "v@w.x").is_ok());
    }

    #[test]
    fn cookie_parsing() {
        let mut h = HeaderMap::new();
        h.insert(COOKIE, HeaderValue::from_static("a=1; lintel_session=abc; b=2"));
        assert_eq!(cookie_value(&h, SESSION_COOKIE).as_deref(), Some("abc"));
        assert!(session_cookie("t", true).contains("; Secure"));
        assert!(session_cookie("t", false).contains("HttpOnly; SameSite=Lax"));
    }
}
