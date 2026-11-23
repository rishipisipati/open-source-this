//! Passwords (argon2id), server-side sessions, CSRF origin check, view-as, request ids, client IPs.

use std::net::{IpAddr, SocketAddr};
use std::sync::OnceLock;

use argon2::password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use axum::extract::{ConnectInfo, FromRequestParts, Request, State};
use axum::http::request::Parts;
use axum::http::{header, HeaderMap, HeaderValue, Method};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use uuid::Uuid;

use crate::error::{ApiError, ApiResult, REQUEST_ID};
use crate::state::AppState;
use crate::util::{random_base62, random_bytes, sha256};

pub const COOKIE_NAME: &str = "coffer_session";
pub const MIN_PASSWORD_LEN: usize = 12;
pub const MAX_PASSWORD_LEN: usize = 1024;
pub const SESSION_IDLE_SECS: i64 = 24 * 3600;
pub const SESSION_ABSOLUTE_DAYS: i64 = 30;

fn argon() -> ApiResult<Argon2<'static>> {
    let params = Params::new(19 * 1024, 2, 1, None).map_err(|e| ApiError::Internal(format!("argon2 params: {e}")))?;
    Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
}

/// Hashes a password with argon2id after enforcing the length policy. Every code path that sets a
/// password (seed included) goes through here.
pub fn hash_password(pw: &str) -> ApiResult<String> {
    let n = pw.chars().count();
    if n < MIN_PASSWORD_LEN {
        return Err(ApiError::validation(format!("Passwords must be at least {MIN_PASSWORD_LEN} characters.")));
    }
    if pw.len() > MAX_PASSWORD_LEN {
        return Err(ApiError::validation("Password is too long."));
    }
    let salt = SaltString::generate(&mut OsRng);
    Ok(argon()?.hash_password(pw.as_bytes(), &salt).map_err(|e| ApiError::Internal(format!("argon2: {e}")))?.to_string())
}

fn dummy_hash() -> &'static str {
    static DUMMY: OnceLock<String> = OnceLock::new();
    DUMMY.get_or_init(|| hash_password(&random_base62(24)).unwrap_or_default())
}

/// Verifies on a blocking thread behind a semaphore of 2. `hash` None = unknown user or no password:
/// verified against a dummy hash so timing does not reveal which.
pub async fn verify_password(state: &AppState, pw: String, hash: Option<String>) -> ApiResult<bool> {
    let _permit = state.argon.acquire().await.map_err(|_| ApiError::Internal("argon semaphore closed".into()))?;
    let res = tokio::task::spawn_blocking(move || {
        let real = hash.is_some();
        let h = hash.unwrap_or_else(|| dummy_hash().to_string());
        let ok = match PasswordHash::new(&h) {
            Ok(parsed) => argon().map(|a| a.verify_password(pw.as_bytes(), &parsed).is_ok()).unwrap_or(false),
            Err(_) => false,
        };
        ok && real
    })
    .await
    .map_err(|e| ApiError::Internal(format!("verify task: {e}")))?;
    Ok(res)
}

#[derive(Debug, Clone)]
pub struct CurrentUser {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    pub is_admin: bool,
    pub is_external: bool,
    pub session_id: Uuid,
}

#[derive(Debug, Clone, Copy)]
pub struct ViewAs(pub Uuid);

/// Authenticated cookie request context. `view_as` is the admin's X-View-As principal (GET only).
#[derive(Debug, Clone)]
pub struct Ctx {
    pub user: CurrentUser,
    pub view_as: Option<Uuid>,
}

impl Ctx {
    /// The principal the request is authorized and computed as.
    pub fn subject_id(&self) -> Uuid {
        self.view_as.unwrap_or(self.user.id)
    }
    /// Admin powers apply only to the admin themself, never to a view-as subject.
    pub fn is_admin(&self) -> bool {
        self.user.is_admin && self.view_as.is_none()
    }
    pub fn require_admin(&self) -> ApiResult<()> {
        if self.is_admin() {
            Ok(())
        } else {
            Err(ApiError::Forbidden("Only admins can do this.".into()))
        }
    }
    pub fn require_write(&self) -> ApiResult<()> {
        if self.view_as.is_some() {
            Err(ApiError::ViewAsReadOnly)
        } else {
            Ok(())
        }
    }
}

impl FromRequestParts<AppState> for Ctx {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, _state: &AppState) -> Result<Self, Self::Rejection> {
        let user = parts.extensions.get::<CurrentUser>().cloned().ok_or(ApiError::Unauthenticated)?;
        let view_as = parts.extensions.get::<ViewAs>().map(|v| v.0);
        Ok(Ctx { user, view_as })
    }
}

/// Optional session (for endpoints that work with or without one, e.g. share links).
pub struct MaybeUser(pub Option<CurrentUser>);

impl FromRequestParts<AppState> for MaybeUser {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, _state: &AppState) -> Result<Self, Self::Rejection> {
        Ok(MaybeUser(parts.extensions.get::<CurrentUser>().cloned()))
    }
}

pub fn session_cookie(state: &AppState, value: &str, max_age: i64) -> HeaderValue {
    let secure = if state.cfg.cookie_secure { "; Secure" } else { "" };
    let s = format!("{COOKIE_NAME}={value}; HttpOnly; SameSite=Lax; Path=/; Max-Age={max_age}{secure}");
    HeaderValue::from_str(&s).unwrap_or_else(|_| HeaderValue::from_static("coffer_session=; Max-Age=0; Path=/"))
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
}

/// Creates a session row and returns the cookie value (32 random bytes, base64url). The DB stores sha256.
pub async fn create_session(state: &AppState, user_id: Uuid, ip: Option<IpAddr>, user_agent: Option<String>) -> ApiResult<String> {
    let raw = random_bytes::<32>();
    let value = URL_SAFE_NO_PAD.encode(raw);
    let hash = sha256(value.as_bytes());
    let ip = ip.map(|i| i.to_string());
    let ua = user_agent.map(|u| u.chars().take(400).collect::<String>());
    sqlx::query!(
        "INSERT INTO sessions (token_hash, user_id, expires_at, ip, user_agent)
         VALUES ($1, $2, now() + make_interval(days => $3), $4::text::inet, $5)",
        hash,
        user_id,
        SESSION_ABSOLUTE_DAYS as i32,
        ip,
        ua
    )
    .execute(&state.db)
    .await?;
    Ok(value)
}

/// Origin of the request from `Origin`, falling back to `Referer`.
fn request_origin(headers: &HeaderMap) -> Option<String> {
    if let Some(o) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        return Some(o.trim_end_matches('/').to_string());
    }
    let r = headers.get(header::REFERER).and_then(|v| v.to_str().ok())?;
    let (scheme, rest) = r.split_once("://")?;
    let host = rest.split('/').next()?;
    Some(format!("{scheme}://{host}"))
}

/// Client IP: the socket peer, unless COFFER_TRUSTED_PROXY_HOPS > 0, then the Nth X-Forwarded-For entry
/// from the right (falls back to the socket when the header is missing or malformed).
pub fn client_ip(hops: usize, headers: &HeaderMap, peer: Option<SocketAddr>) -> Option<IpAddr> {
    if hops > 0 {
        let xff: Vec<&str> = headers
            .get_all("x-forwarded-for")
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(','))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if xff.len() >= hops {
            if let Ok(ip) = xff[xff.len() - hops].parse::<IpAddr>() {
                return Some(ip);
            }
        }
    }
    peer.map(|p| p.ip())
}

fn is_safe_method(m: &Method) -> bool {
    matches!(*m, Method::GET | Method::HEAD | Method::OPTIONS)
}

/// Per-request middleware: request id, CSRF origin check, session resolution with sliding expiry
/// (re-issues the cookie), and X-View-As validation.
pub async fn session_layer(State(state): State<AppState>, mut req: Request, next: Next) -> Response {
    let rid = format!("req_{}", random_base62(10));
    REQUEST_ID.scope(rid.clone(), async move {
        let mut resp = match resolve(&state, &mut req).await {
            Ok(reissue) => {
                let mut resp = next.run(req).await;
                if let Some(v) = reissue {
                    resp.headers_mut().append(header::SET_COOKIE, session_cookie(&state, &v, SESSION_IDLE_SECS));
                }
                resp
            }
            Err(e) => e.into_response(),
        };
        if let Ok(v) = HeaderValue::from_str(&rid) {
            resp.headers_mut().insert("x-request-id", v);
        }
        resp
    })
    .await
}

async fn resolve(state: &AppState, req: &mut Request) -> ApiResult<Option<String>> {
    let path = req.uri().path().to_string();
    if path.starts_with("/api/agent-api/") {
        return Ok(None); // bearer-token API: ignores cookies, so CSRF does not apply
    }
    let method = req.method().clone();
    let cookie = read_cookie(req.headers());
    let is_login = path == "/api/auth/login";
    if !is_safe_method(&method) && (cookie.is_some() || is_login) {
        let origin = request_origin(req.headers());
        let ok = match origin {
            Some(o) => o == state.cfg.public_origin || state.cfg.dev_cors_origin.as_deref() == Some(o.as_str()),
            None => is_login && cookie.is_none(), // non-browser login (curl) carries no Origin
        };
        if !ok {
            return Err(ApiError::CsrfOriginMismatch);
        }
    }
    let mut reissue = None;
    if let Some(value) = cookie {
        let hash = sha256(value.as_bytes());
        let row = sqlx::query!(
            r#"SELECT s.id, s.user_id, (s.last_seen_at < now() - interval '60 seconds') AS "stale!",
                      p.name, u.email, u.is_admin, u.is_external
               FROM sessions s
               JOIN users u ON u.principal_id = s.user_id
               JOIN principals p ON p.id = s.user_id
               WHERE s.token_hash = $1 AND s.expires_at > now()
                 AND s.last_seen_at > now() - make_interval(secs => $2) AND u.disabled_at IS NULL"#,
            hash,
            SESSION_IDLE_SECS as f64
        )
        .fetch_optional(&state.db)
        .await?;
        if let Some(r) = row {
            if r.stale {
                sqlx::query!("UPDATE sessions SET last_seen_at = now() WHERE id = $1", r.id).execute(&state.db).await?;
                reissue = Some(value);
            }
            req.extensions_mut().insert(CurrentUser {
                id: r.user_id,
                name: r.name,
                email: r.email,
                is_admin: r.is_admin,
                is_external: r.is_external,
                session_id: r.id,
            });
        }
    }
    if let Some(v) = req.headers().get("x-view-as") {
        let id = v.to_str().ok().and_then(|s| Uuid::parse_str(s.trim()).ok()).ok_or_else(|| ApiError::validation("X-View-As must be a principal id."))?;
        let Some(user) = req.extensions().get::<CurrentUser>() else {
            return Err(ApiError::Unauthenticated);
        };
        if !user.is_admin {
            return Err(ApiError::Forbidden("Only admins can view as another principal.".into()));
        }
        if !is_safe_method(&method) {
            if path != "/api/auth/logout" {
                return Err(ApiError::ViewAsReadOnly);
            }
        } else {
            req.extensions_mut().insert(ViewAs(id));
        }
    }
    Ok(reissue)
}

pub fn peer(req_ext: &axum::http::Extensions) -> Option<SocketAddr> {
    req_ext.get::<ConnectInfo<SocketAddr>>().map(|c| c.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_policy() {
        assert!(hash_password("short").is_err());
        let h = hash_password("long enough password").unwrap();
        assert!(h.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"));
    }

    #[test]
    fn xff_hops() {
        let mut h = HeaderMap::new();
        h.insert("x-forwarded-for", HeaderValue::from_static("6.6.6.6, 10.0.0.1, 203.0.113.9"));
        let peer: SocketAddr = "10.1.1.1:5000".parse().unwrap();
        assert_eq!(client_ip(0, &h, Some(peer)).unwrap().to_string(), "10.1.1.1");
        assert_eq!(client_ip(1, &h, Some(peer)).unwrap().to_string(), "203.0.113.9");
        assert_eq!(client_ip(2, &h, Some(peer)).unwrap().to_string(), "10.0.0.1");
        assert_eq!(client_ip(5, &h, Some(peer)).unwrap().to_string(), "10.1.1.1");
    }
}
