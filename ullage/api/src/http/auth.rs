//! Authentication: argon2id passwords, server-side sessions with sliding expiry,
//! login throttling, CSRF origin check.

use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::{ApiJson, AppState};
use crate::config::{MAX_PASSWORD_LEN, MIN_PASSWORD_LEN};
use crate::error::{AppError, AppResult, FieldErrors};
use crate::model::{LoginRequest, User};

pub const COOKIE_NAME: &str = "ullage_session";
const SESSION_HOURS: i64 = 12;
const REFRESH_AFTER_SECS: i64 = 5 * 60;

// ------------------------------------------------------------------ passwords

fn argon2() -> AppResult<Argon2<'static>> {
    // OWASP: m = 19 MiB, t = 2, p = 1.
    let params = Params::new(19 * 1024, 2, 1, None).map_err(AppError::internal)?;
    Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
}

/// Validate a new password against the policy. Used by every path that sets a password.
pub fn check_password_policy(password: &str) -> Result<(), String> {
    let n = password.chars().count();
    if n < MIN_PASSWORD_LEN {
        return Err(format!("Use at least {MIN_PASSWORD_LEN} characters."));
    }
    if password.len() > MAX_PASSWORD_LEN {
        return Err(format!("Use at most {MAX_PASSWORD_LEN} bytes."));
    }
    Ok(())
}

/// Hash a NEW password (enforces the policy) with argon2id and a random salt.
pub fn hash_new_password(password: &str) -> AppResult<String> {
    check_password_policy(password).map_err(|m| AppError::field("password", m))?;
    let mut salt_bytes = [0u8; 16];
    getrandom::getrandom(&mut salt_bytes).map_err(AppError::internal)?;
    let salt = SaltString::encode_b64(&salt_bytes).map_err(AppError::internal)?;
    let hash = argon2()?
        .hash_password(password.as_bytes(), &salt)
        .map_err(AppError::internal)?;
    Ok(hash.to_string())
}

pub fn verify_password(password: &str, stored: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(stored) else { return false };
    let Ok(a) = argon2() else { return false };
    a.verify_password(password.as_bytes(), &parsed).is_ok()
}

// ------------------------------------------------------------------ tokens and cookies

pub fn new_token() -> AppResult<String> {
    let mut b = [0u8; 32];
    getrandom::getrandom(&mut b).map_err(AppError::internal)?;
    Ok(hex::encode(b))
}

pub fn token_hash(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

pub fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|kv| kv.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v.trim().to_string())
        .filter(|v| v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit()))
}

pub fn session_cookie(token: &str, max_age_secs: i64, secure: bool) -> String {
    let mut c = format!("{COOKIE_NAME}={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age={}", max_age_secs.max(0));
    if secure {
        c.push_str("; Secure");
    }
    c
}

fn clear_cookie(secure: bool) -> String {
    session_cookie("", 0, secure)
}

// ------------------------------------------------------------------ login throttle

/// In-memory fixed-window limiter keyed by IP and by (IP, email). Fails closed: a poisoned
/// lock or a full table rejects the attempt.
pub struct LoginLimiter {
    inner: Mutex<HashMap<String, (Instant, u32)>>,
    per_ip_email: u32,
    per_ip: u32,
    window: Duration,
    max_keys: usize,
}

impl LoginLimiter {
    pub fn new(per_ip_email: u32, per_ip: u32, window: Duration, max_keys: usize) -> Self {
        LoginLimiter { inner: Mutex::new(HashMap::new()), per_ip_email, per_ip, window, max_keys }
    }

    /// Ok if the attempt may proceed (and counts it); Err(retry_after_secs) otherwise.
    pub fn check(&self, ip: IpAddr, email: &str) -> Result<(), u64> {
        let full = self.window.as_secs().max(1);
        let Ok(mut map) = self.inner.lock() else { return Err(full) };
        let now = Instant::now();
        if map.len() + 2 > self.max_keys {
            map.retain(|_, (start, _)| now.duration_since(*start) < self.window);
            if map.len() + 2 > self.max_keys {
                return Err(full);
            }
        }
        let keys = [(format!("ip:{ip}"), self.per_ip), (format!("ip:{ip}|e:{email}"), self.per_ip_email)];
        let mut retry: Option<u64> = None;
        for (k, limit) in &keys {
            if let Some((start, count)) = map.get(k) {
                let age = now.duration_since(*start);
                if age < self.window && *count >= *limit {
                    let left = self.window.saturating_sub(age).as_secs().max(1);
                    retry = Some(retry.map_or(left, |r| r.max(left)));
                }
            }
        }
        if let Some(r) = retry {
            return Err(r);
        }
        for (k, _) in keys {
            let e = map.entry(k).or_insert((now, 0));
            if now.duration_since(e.0) >= self.window {
                *e = (now, 0);
            }
            e.1 = e.1.saturating_add(1);
        }
        Ok(())
    }
}

/// Client IP: the socket peer unless `trusted_hops` proxies are configured, in which case the
/// address `trusted_hops` entries from the right of X-Forwarded-For (each trusted proxy appends
/// the address it saw). Falls back to the peer when the header is missing, short or invalid.
pub fn client_ip(headers: &HeaderMap, peer: SocketAddr, trusted_hops: usize) -> IpAddr {
    if trusted_hops == 0 {
        return peer.ip();
    }
    let entries: Vec<&str> = headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if entries.len() < trusted_hops {
        return peer.ip();
    }
    entries[entries.len() - trusted_hops].parse().unwrap_or(peer.ip())
}

// ------------------------------------------------------------------ middleware

/// The signed-in user, inserted into request extensions by `require_session`.
#[derive(Debug, Clone)]
pub struct CurrentUser {
    pub user: User,
    pub session_hash: Vec<u8>,
}

pub async fn require_session(State(st): State<AppState>, mut req: Request, next: Next) -> Response {
    let Some(token) = cookie_value(req.headers(), COOKIE_NAME) else {
        return AppError::Unauthorized("Sign in to continue.".into()).into_response();
    };
    let hash = token_hash(&token);
    let row = match sqlx::query!(
        r#"SELECT s.user_id, u.email, u.name,
                  (s.last_seen_at < now() - make_interval(secs => $2)) AS "stale!"
           FROM sessions s JOIN users u ON u.id = s.user_id
           WHERE s.token_hash = $1 AND s.expires_at > now()
             AND s.created_at > now() - interval '7 days'"#,
        &hash,
        REFRESH_AFTER_SECS as f64
    )
    .fetch_optional(&st.pool)
    .await
    {
        Ok(r) => r,
        Err(e) => return AppError::from(e).into_response(),
    };
    let Some(row) = row else {
        let mut res = AppError::Unauthorized("Your session has expired. Sign in again.".into()).into_response();
        if let Ok(v) = HeaderValue::from_str(&clear_cookie(st.cfg.cookie_secure)) {
            res.headers_mut().append(header::SET_COOKIE, v);
        }
        return res;
    };
    // Sliding expiry: refresh at most once per 5 minutes and re-issue the cookie.
    let mut reissue: Option<String> = None;
    if row.stale {
        match sqlx::query_scalar!(
            r#"UPDATE sessions
               SET last_seen_at = now(),
                   expires_at = LEAST(now() + make_interval(hours => $2), created_at + interval '7 days')
               WHERE token_hash = $1
               RETURNING EXTRACT(EPOCH FROM (expires_at - now()))::int8 AS "secs!""#,
            &hash,
            SESSION_HOURS as i32
        )
        .fetch_optional(&st.pool)
        .await
        {
            Ok(Some(secs)) => reissue = Some(session_cookie(&token, secs, st.cfg.cookie_secure)),
            Ok(None) => {}
            Err(e) => return AppError::from(e).into_response(),
        }
    }
    req.extensions_mut().insert(CurrentUser {
        user: User { id: row.user_id, email: row.email, name: row.name },
        session_hash: hash,
    });
    let mut res = next.run(req).await;
    if let Some(c) = reissue {
        if let Ok(v) = HeaderValue::from_str(&c) {
            res.headers_mut().append(header::SET_COOKIE, v);
        }
    }
    res
}

/// CSRF: every unsafe method must carry an `Origin` equal to a configured app origin.
pub async fn check_origin(State(st): State<AppState>, req: Request, next: Next) -> Response {
    let safe = matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    if !safe {
        let ok = req
            .headers()
            .get(header::ORIGIN)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|o| st.cfg.app_origins.iter().any(|a| a == o));
        if !ok {
            return crate::error::problem_response(
                StatusCode::FORBIDDEN,
                "forbidden",
                "Forbidden",
                Some("Cross-origin request rejected (Origin header missing or not allowed).".into()),
            );
        }
    }
    next.run(req).await
}

// ------------------------------------------------------------------ handlers

#[utoipa::path(post, path = "/api/auth/login", tag = "auth", request_body = LoginRequest,
    responses((status = 200, body = User), (status = 401, body = crate::model::Problem),
              (status = 422, body = crate::model::Problem), (status = 429, body = crate::model::Problem)))]
pub async fn login(
    State(st): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    ApiJson(body): ApiJson<LoginRequest>,
) -> AppResult<Response> {
    let email = body.email.trim().to_lowercase();
    let mut fe = FieldErrors::new();
    if email.len() > 254 || email.len() < 3 || !email.contains('@') {
        fe.add("email", "Enter a valid email address.");
    }
    if body.password.is_empty() || body.password.len() > MAX_PASSWORD_LEN {
        fe.add("password", "Enter your password.");
    }
    fe.check()?;
    let ip = client_ip(&headers, peer, st.cfg.trusted_proxy_hops);
    st.limiter
        .check(ip, &email)
        .map_err(|retry_after_secs| AppError::RateLimited { retry_after_secs })?;

    let user = sqlx::query!("SELECT id, email, name, password_hash FROM users WHERE email = $1", email)
        .fetch_optional(&st.pool)
        .await?;
    // Always run one argon2 verification so timing does not reveal whether the email exists.
    let stored = user.as_ref().map_or_else(|| st.dummy_hash.to_string(), |u| u.password_hash.clone());
    let password = body.password;
    let ok = tokio::task::spawn_blocking(move || verify_password(&password, &stored))
        .await
        .map_err(AppError::internal)?;
    let user = match user {
        Some(u) if ok => u,
        _ => return Err(AppError::Unauthorized("Email or password is incorrect.".into())),
    };

    // Rotate: drop any session the browser already carries (session fixation).
    if let Some(old) = cookie_value(&headers, COOKIE_NAME) {
        sqlx::query!("DELETE FROM sessions WHERE token_hash = $1", token_hash(&old))
            .execute(&st.pool)
            .await?;
    }
    let token = new_token()?;
    let ua: Option<String> = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.chars().take(200).collect());
    sqlx::query!(
        "INSERT INTO sessions (token_hash, user_id, expires_at, user_agent)
         VALUES ($1, $2, now() + make_interval(hours => $3), $4)",
        token_hash(&token),
        user.id,
        SESSION_HOURS as i32,
        ua
    )
    .execute(&st.pool)
    .await?;
    tracing::info!(user_id = user.id, "signed in");
    let cookie = session_cookie(&token, SESSION_HOURS * 3600, st.cfg.cookie_secure);
    let mut res = axum::Json(User { id: user.id, email: user.email, name: user.name }).into_response();
    let v = HeaderValue::from_str(&cookie).map_err(AppError::internal)?;
    res.headers_mut().append(header::SET_COOKIE, v);
    Ok(res)
}

#[utoipa::path(post, path = "/api/auth/logout", tag = "auth",
    responses((status = 204), (status = 401, body = crate::model::Problem)))]
pub async fn logout(
    State(st): State<AppState>,
    axum::Extension(me): axum::Extension<CurrentUser>,
) -> AppResult<Response> {
    sqlx::query!("DELETE FROM sessions WHERE token_hash = $1", me.session_hash)
        .execute(&st.pool)
        .await?;
    let mut res = StatusCode::NO_CONTENT.into_response();
    let v = HeaderValue::from_str(&clear_cookie(st.cfg.cookie_secure)).map_err(AppError::internal)?;
    res.headers_mut().append(header::SET_COOKIE, v);
    Ok(res)
}

#[utoipa::path(get, path = "/api/auth/me", tag = "auth",
    responses((status = 200, body = User), (status = 401, body = crate::model::Problem)))]
pub async fn me(axum::Extension(me): axum::Extension<CurrentUser>) -> axum::Json<User> {
    axum::Json(me.user)
}

/// Delete expired sessions (runs hourly in-process).
pub async fn purge_expired(pool: &sqlx::PgPool) -> Result<u64, sqlx::Error> {
    let r = sqlx::query!(
        "DELETE FROM sessions WHERE expires_at <= now() OR created_at <= now() - interval '7 days'"
    )
    .execute(pool)
    .await?;
    Ok(r.rows_affected())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_policy_and_hashing() {
        assert!(check_password_policy("short").is_err());
        assert!(hash_new_password("short").is_err());
        let h = hash_new_password("correct-horse-battery").unwrap();
        assert!(h.starts_with("$argon2id$"));
        assert!(verify_password("correct-horse-battery", &h));
        assert!(!verify_password("wrong-password-123", &h));
        assert!(!verify_password("x", "not-a-hash"));
    }

    #[test]
    fn limiter_blocks_after_limit_and_fails_closed_when_full() {
        let l = LoginLimiter::new(3, 100, Duration::from_secs(60), 1000);
        let ip: IpAddr = "10.0.0.1".parse().unwrap();
        for _ in 0..3 {
            assert!(l.check(ip, "a@b.c").is_ok());
        }
        assert!(l.check(ip, "a@b.c").is_err());
        assert!(l.check(ip, "other@b.c").is_ok());
        let tiny = LoginLimiter::new(3, 100, Duration::from_secs(60), 3);
        assert!(tiny.check(ip, "a@b.c").is_ok());
        assert!(tiny.check("10.0.0.2".parse().unwrap(), "a@b.c").is_err());
    }

    #[test]
    fn client_ip_respects_trusted_hops() {
        let peer: SocketAddr = "10.1.1.1:5000".parse().unwrap();
        let mut h = HeaderMap::new();
        h.insert("x-forwarded-for", HeaderValue::from_static("1.2.3.4, 9.9.9.9, 172.16.0.5"));
        assert_eq!(client_ip(&h, peer, 0), peer.ip());
        assert_eq!(client_ip(&h, peer, 1).to_string(), "172.16.0.5");
        assert_eq!(client_ip(&h, peer, 2).to_string(), "9.9.9.9");
        assert_eq!(client_ip(&h, peer, 5), peer.ip());
        h.insert("x-forwarded-for", HeaderValue::from_static("garbage"));
        assert_eq!(client_ip(&h, peer, 1), peer.ip());
    }

    #[test]
    fn cookie_parsing() {
        let tok = "a".repeat(64);
        let mut h = HeaderMap::new();
        h.insert(header::COOKIE, HeaderValue::from_str(&format!("x=1; {COOKIE_NAME}={tok}")).unwrap());
        assert_eq!(cookie_value(&h, COOKIE_NAME), Some(tok));
        h.insert(header::COOKIE, HeaderValue::from_static("ullage_session=short"));
        assert_eq!(cookie_value(&h, COOKIE_NAME), None);
        assert!(session_cookie("t", 10, true).ends_with("; Secure"));
        assert!(!session_cookie("t", 10, false).contains("Secure"));
    }
}
