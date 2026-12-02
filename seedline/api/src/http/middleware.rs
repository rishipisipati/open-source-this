//! CSRF Origin check, session authentication with sliding expiry, client IP resolution.

use std::net::{IpAddr, SocketAddr};

use axum::extract::{ConnectInfo, FromRequestParts, Request, State};
use axum::http::request::Parts;
use axum::http::{header, HeaderMap, HeaderValue, Method};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use chrono::{Duration, Utc};

use super::AppState;
use crate::app::auth::token_hash;
use crate::error::AppError;
use crate::store;

pub const COOKIE_NAME: &str = "seedline_session";
pub const IDLE: Duration = Duration::days(7);
pub const ABSOLUTE: Duration = Duration::days(30);
pub const BUMP_AFTER: Duration = Duration::hours(24);

#[derive(Debug, Clone)]
pub struct CurrentUser {
    pub id: i64,
    pub email: String,
    pub display_name: String,
    pub session_id: i64,
}

fn is_unsafe(m: &Method) -> bool {
    matches!(*m, Method::POST | Method::PUT | Method::PATCH | Method::DELETE)
}

/// Unsafe methods need an `Origin` exactly equal to an allowed origin (missing counts as bad).
pub async fn check_origin(State(st): State<AppState>, req: Request, next: Next) -> Response {
    if is_unsafe(req.method()) {
        let ok = req
            .headers()
            .get(header::ORIGIN)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|o| st.cfg.allowed_origins.iter().any(|a| a == o));
        if !ok {
            return AppError::BadOrigin.into_response();
        }
    }
    next.run(req).await
}

pub fn session_cookie(token: &str, max_age_secs: i64, secure: bool) -> Option<HeaderValue> {
    let secure = if secure { "; Secure" } else { "" };
    HeaderValue::from_str(&format!("{COOKIE_NAME}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age_secs}{secure}")).ok()
}

pub fn clear_cookie(secure: bool) -> Option<HeaderValue> {
    session_cookie("", 0, secure)
}

pub fn read_cookie(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|kv| kv.trim().split_once('='))
        .find(|(k, _)| *k == COOKIE_NAME)
        .map(|(_, v)| v.to_string())
        .filter(|v| !v.is_empty() && v.len() <= 128)
}

/// Resolves the session cookie; refreshes the sliding expiry at most once a day and re-issues the cookie.
pub async fn require_session(State(st): State<AppState>, mut req: Request, next: Next) -> Response {
    let Some(token) = read_cookie(req.headers()) else {
        return AppError::Unauthorized("Sign in to continue.").into_response();
    };
    let hash = token_hash(&token, st.cfg.session_secret.as_deref());
    let now = Utc::now();
    let mut conn = match st.pool.acquire().await {
        Ok(c) => c,
        Err(e) => return AppError::from(e).into_response(),
    };
    let session = match store::auth::session_by_hash(&mut conn, &hash, now).await {
        Ok(Some(s)) => s,
        Ok(None) => return AppError::Unauthorized("Sign in to continue.").into_response(),
        Err(e) => return AppError::from(e).into_response(),
    };
    let mut refreshed: Option<i64> = None;
    if now - session.last_seen_at > BUMP_AFTER {
        let expires = (now + IDLE).min(session.absolute_expires_at);
        if let Err(e) = store::auth::bump_session(&mut conn, session.session_id, now, expires).await {
            return AppError::from(e).into_response();
        }
        refreshed = Some((expires - now).num_seconds().max(0));
    }
    drop(conn);
    req.extensions_mut().insert(CurrentUser {
        id: session.user_id,
        email: session.email,
        display_name: session.display_name,
        session_id: session.session_id,
    });
    let mut resp = next.run(req).await;
    if let Some(max_age) = refreshed {
        // logout clears the cookie itself; don't resurrect it
        if !resp.headers().contains_key(header::SET_COOKIE) {
            if let Some(v) = session_cookie(&token, max_age, st.cfg.cookie_secure) {
                resp.headers_mut().append(header::SET_COOKIE, v);
            }
        }
    }
    resp
}

impl<S: Send + Sync> FromRequestParts<S> for CurrentUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts.extensions.get::<CurrentUser>().cloned().ok_or(AppError::Unauthorized("Sign in to continue."))
    }
}

/// Client IP: the socket peer, unless `SEEDLINE_TRUSTED_PROXY_HOPS = N > 0`, in which case the entry
/// N hops from the right of X-Forwarded-For (what our nearest trusted proxy saw). If the header is
/// missing or shorter than N we fall back to the socket peer (never to a client-supplied value).
pub fn client_ip(hops: usize, peer: Option<IpAddr>, headers: &HeaderMap) -> Option<IpAddr> {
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
    if entries.len() >= hops {
        if let Some(ip) = entries.get(entries.len() - hops).and_then(|s| s.parse::<IpAddr>().ok()) {
            return Some(ip);
        }
    }
    peer
}

pub struct ClientIp(pub Option<IpAddr>);

impl FromRequestParts<AppState> for ClientIp {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, st: &AppState) -> Result<Self, Self::Rejection> {
        let peer = parts.extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip());
        Ok(Self(client_ip(st.cfg.trusted_proxy_hops, peer, &parts.headers)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xff_hops() {
        let mut h = HeaderMap::new();
        h.insert("x-forwarded-for", HeaderValue::from_static("6.6.6.6, 1.2.3.4, 10.0.0.2"));
        let peer: Option<IpAddr> = "10.0.0.9".parse().ok();
        assert_eq!(client_ip(0, peer, &h), peer);
        assert_eq!(client_ip(1, peer, &h), "10.0.0.2".parse().ok());
        assert_eq!(client_ip(2, peer, &h), "1.2.3.4".parse().ok());
        assert_eq!(client_ip(5, peer, &h), peer);
        assert_eq!(client_ip(1, peer, &HeaderMap::new()), peer);
    }

    #[test]
    fn cookie_parsing_and_flags() {
        let mut h = HeaderMap::new();
        h.insert(header::COOKIE, HeaderValue::from_static("a=1; seedline_session=abc; b=2"));
        assert_eq!(read_cookie(&h).as_deref(), Some("abc"));
        let c = session_cookie("tok", 60, true).and_then(|v| v.to_str().ok().map(String::from)).unwrap_or_default();
        assert!(c.contains("HttpOnly") && c.contains("SameSite=Lax") && c.ends_with("; Secure"));
    }
}
