//! Passwords (argon2id), server-side sessions (sliding cookie) and ingest bearer tokens.

use std::sync::OnceLock;

use argon2::password_hash::{
    rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString,
};
use argon2::Argon2;
use axum::extract::{FromRequestParts, Request, State};
use axum::http::request::Parts;
use axum::http::{header, HeaderMap, HeaderValue};
use axum::middleware::Next;
use axum::response::Response;
use base64::Engine as _;
use chrono::{DateTime, Duration, Utc};
use sqlx::PgPool;

use crate::config::validate_password;
use crate::error::ApiError;
use crate::state::AppState;
use crate::util::{random_base62, random_bytes, sha256};

pub const SESSION_COOKIE: &str = "heisen_session";
/// Sliding lifetime of a session.
pub const SESSION_IDLE_DAYS: i64 = 14;
/// Hard cap from creation.
pub const SESSION_MAX_DAYS: i64 = 30;
/// `last_seen_at` (and the re-issued cookie) is refreshed at most this often.
pub const SESSION_TOUCH_SECS: i64 = 60;
pub const INGEST_TOKEN_PREFIX: &str = "hsn_";

// ---------- passwords ----------

#[derive(Debug, thiserror::Error)]
pub enum PasswordError {
    #[error("{0}")]
    Weak(String),
    #[error("hashing failed: {0}")]
    Hash(String),
}

/// argon2id (crate defaults: m=19 MiB, t=2, p=1) PHC string. Enforces the password rule.
pub fn hash_password(password: &str) -> Result<String, PasswordError> {
    validate_password(password).map_err(PasswordError::Weak)?;
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| PasswordError::Hash(e.to_string()))
}

fn verify_password_blocking(hash: &str, password: &str) -> bool {
    PasswordHash::new(hash)
        .map(|parsed| {
            Argon2::default()
                .verify_password(password.as_bytes(), &parsed)
                .is_ok()
        })
        .unwrap_or(false)
}

/// A real hash of a random password, verified against for unknown emails so both paths
/// cost the same.
fn dummy_hash() -> &'static str {
    static DUMMY: OnceLock<String> = OnceLock::new();
    DUMMY.get_or_init(|| {
        let salt = SaltString::generate(&mut OsRng);
        Argon2::default()
            .hash_password(random_base62(24).as_bytes(), &salt)
            .map(|h| h.to_string())
            .unwrap_or_default()
    })
}

/// Verify on the blocking pool. `None` hash = unknown user (dummy verify, always false).
pub async fn verify_password(hash: Option<String>, password: String) -> bool {
    tokio::task::spawn_blocking(move || match hash {
        Some(h) => verify_password_blocking(&h, &password),
        None => {
            let _ = verify_password_blocking(dummy_hash(), &password);
            false
        }
    })
    .await
    .unwrap_or(false)
}

// ---------- sessions ----------

/// The signed-in user, inserted by [`require_session`].
#[derive(Debug, Clone)]
pub struct CurrentUser {
    pub id: i64,
    pub email: String,
    pub display_name: String,
    pub session_hash: Vec<u8>,
}

impl<S: Send + Sync> FromRequestParts<S> for CurrentUser {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<CurrentUser>()
            .cloned()
            .ok_or_else(|| ApiError::unauthorized("Sign in to continue."))
    }
}

/// Create a session row and return the cookie value and its expiry.
pub async fn create_session(
    pool: &PgPool,
    user_id: i64,
) -> Result<(String, DateTime<Utc>), ApiError> {
    let token = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(random_bytes(32));
    let expires_at = Utc::now() + Duration::days(SESSION_IDLE_DAYS);
    sqlx::query!(
        "INSERT INTO sessions (token_hash, user_id, expires_at) VALUES ($1, $2, $3)",
        sha256(token.as_bytes()),
        user_id,
        expires_at
    )
    .execute(pool)
    .await?;
    Ok((token, expires_at))
}

pub fn session_cookie(
    value: &str,
    expires_at: DateTime<Utc>,
    insecure: bool,
) -> Option<HeaderValue> {
    let max_age = (expires_at - Utc::now()).num_seconds().max(0);
    let secure = if insecure { "" } else { "; Secure" };
    HeaderValue::from_str(&format!(
        "{SESSION_COOKIE}={value}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}{secure}"
    ))
    .ok()
}

pub fn clear_cookie(insecure: bool) -> HeaderValue {
    if insecure {
        HeaderValue::from_static("heisen_session=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0")
    } else {
        HeaderValue::from_static(
            "heisen_session=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0; Secure",
        )
    }
}

/// The `heisen_session` cookie value, if any.
pub fn session_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, _)| *name == SESSION_COOKIE)
        .map(|(_, value)| value.to_string())
        .filter(|v| !v.is_empty() && v.len() <= 128)
}

/// Resolve the session cookie. Returns the user and, when the session was slid forward,
/// the new cookie to send.
pub async fn authenticate_session(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<(CurrentUser, Option<HeaderValue>), ApiError> {
    let expired = || ApiError::unauthorized("Your session expired. Sign in again.");
    let token =
        session_token(headers).ok_or_else(|| ApiError::unauthorized("Sign in to continue."))?;
    let hash = sha256(token.as_bytes());
    let row = sqlx::query!(
        r#"SELECT s.user_id, s.created_at, s.last_seen_at, s.expires_at,
                  u.email::text AS "email!", u.display_name
           FROM sessions s JOIN users u ON u.id = s.user_id
           WHERE s.token_hash = $1"#,
        hash
    )
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(expired)?;

    let now = Utc::now();
    if row.expires_at <= now {
        sqlx::query!("DELETE FROM sessions WHERE token_hash = $1", hash)
            .execute(&state.pool)
            .await?;
        return Err(expired());
    }
    let mut reissue = None;
    if (now - row.last_seen_at).num_seconds() >= SESSION_TOUCH_SECS {
        let expires_at = (now + Duration::days(SESSION_IDLE_DAYS))
            .min(row.created_at + Duration::days(SESSION_MAX_DAYS));
        sqlx::query!(
            "UPDATE sessions SET last_seen_at = $2, expires_at = $3 WHERE token_hash = $1",
            hash,
            now,
            expires_at
        )
        .execute(&state.pool)
        .await?;
        reissue = session_cookie(&token, expires_at, state.config.insecure_cookies);
    }
    Ok((
        CurrentUser {
            id: row.user_id,
            email: row.email,
            display_name: row.display_name,
            session_hash: hash,
        },
        reissue,
    ))
}

/// Middleware for cookie-authenticated routes: 401 without a valid session, sliding
/// expiry with a re-issued cookie.
pub async fn require_session(
    State(state): State<AppState>,
    mut req: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let (user, reissue) = authenticate_session(&state, req.headers()).await?;
    req.extensions_mut().insert(user);
    let mut res = next.run(req).await;
    if let Some(cookie) = reissue {
        res.headers_mut().append(header::SET_COOKIE, cookie);
    }
    Ok(res)
}

/// Delete expired sessions (run hourly).
pub async fn purge_expired_sessions(pool: &PgPool) -> Result<u64, sqlx::Error> {
    let res = sqlx::query!("DELETE FROM sessions WHERE expires_at <= now()")
        .execute(pool)
        .await?;
    Ok(res.rows_affected())
}

// ---------- ingest tokens ----------

/// `hsn_` + 32 base62 characters.
pub fn is_ingest_token(s: &str) -> bool {
    s.strip_prefix(INGEST_TOKEN_PREFIX)
        .is_some_and(|rest| rest.len() == 32 && rest.bytes().all(|b| b.is_ascii_alphanumeric()))
}

pub fn new_ingest_token() -> String {
    format!("{INGEST_TOKEN_PREFIX}{}", random_base62(32))
}

/// The UI-visible prefix of a token (`hsn_` + 4 chars).
pub fn token_prefix(token: &str) -> String {
    token.chars().take(INGEST_TOKEN_PREFIX.len() + 4).collect()
}

pub fn bearer(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = value.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then(|| token.trim())
}

/// A project authenticated by its ingest token.
#[derive(Debug, Clone)]
pub struct TokenProject {
    pub project_id: i32,
    pub slug: String,
}

/// Resolve a bearer ingest token for project `slug`. Unknown token = 401; a valid token
/// for another project = 404 (do not reveal which projects exist).
pub async fn authenticate_ingest(
    pool: &PgPool,
    headers: &HeaderMap,
    slug: &str,
) -> Result<TokenProject, ApiError> {
    let invalid =
        || ApiError::unauthorized("Send a valid ingest token: Authorization: Bearer hsn_...");
    let token = bearer(headers)
        .filter(|t| is_ingest_token(t))
        .ok_or_else(invalid)?;
    let row = sqlx::query!(
        r#"SELECT t.id, t.project_id, p.slug, t.last_used_at
           FROM ingest_tokens t JOIN projects p ON p.id = t.project_id
           WHERE t.token_hash = $1 AND t.revoked_at IS NULL"#,
        sha256(token.as_bytes())
    )
    .fetch_optional(pool)
    .await?
    .ok_or_else(invalid)?;
    if row.slug != slug {
        return Err(ApiError::not_found(format!(
            "No project with slug \"{slug}\"."
        )));
    }
    let stale = row
        .last_used_at
        .is_none_or(|t| (Utc::now() - t).num_seconds() >= SESSION_TOUCH_SECS);
    if stale {
        sqlx::query!(
            "UPDATE ingest_tokens SET last_used_at = now() WHERE id = $1",
            row.id
        )
        .execute(pool)
        .await?;
    }
    Ok(TokenProject {
        project_id: row.project_id,
        slug: row.slug,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_then_verify() {
        let h = hash_password("correct horse battery").unwrap();
        assert!(h.starts_with("$argon2id$"));
        assert!(verify_password_blocking(&h, "correct horse battery"));
        assert!(!verify_password_blocking(&h, "wrong horse battery"));
        assert!(!verify_password_blocking("not a phc string", "x"));
    }

    #[test]
    fn hashing_enforces_minimum_length() {
        assert!(matches!(
            hash_password("short"),
            Err(PasswordError::Weak(_))
        ));
    }

    #[test]
    fn token_shapes() {
        let t = new_ingest_token();
        assert!(is_ingest_token(&t));
        assert_eq!(token_prefix(&t).len(), 8);
        assert!(!is_ingest_token("hsn_short"));
        assert!(!is_ingest_token("xyz_0123456789abcdef0123456789abcdef"));
    }

    #[test]
    fn parses_cookie_and_bearer() {
        let mut h = HeaderMap::new();
        h.insert(
            header::COOKIE,
            HeaderValue::from_static("a=1; heisen_session=abc; b=2"),
        );
        h.insert(
            header::AUTHORIZATION,
            HeaderValue::from_static("Bearer hsn_x"),
        );
        assert_eq!(session_token(&h).as_deref(), Some("abc"));
        assert_eq!(bearer(&h), Some("hsn_x"));
    }
}
