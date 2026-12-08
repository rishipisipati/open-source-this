//! Passwords (argon2id), server-side sessions, the login throttle, the CSRF guard,
//! the server secret and the GSI token.

use crate::error::{ApiError, ApiResult};
use crate::state::{lock, AppState};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method};
use axum::middleware::Next;
use axum::response::Response;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;

pub const COOKIE: &str = "fogline_session";
pub const SESSION_DAYS: i64 = 30;
/// Sliding sessions are bumped (and the cookie re-issued) at most once per hour.
pub const SESSION_BUMP_S: i64 = 3600;
pub const MIN_PASSWORD_LEN: usize = 10;
pub const MAX_PASSWORD_LEN: usize = 1024;
pub const DEMO_EMAIL: &str = "demo@fogline.local";
pub const DEMO_PASSWORD: &str = "fogline-demo";

// ------------------------------------------------------------------ random + hashing

pub fn random_bytes<const N: usize>() -> ApiResult<[u8; N]> {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).map_err(|e| ApiError::Internal(format!("os rng: {e}")))?;
    Ok(b)
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

fn argon() -> ApiResult<Argon2<'static>> {
    let params = Params::new(19_456, 2, 1, None)
        .map_err(|e| ApiError::Internal(format!("argon2 params: {e}")))?;
    Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
}

pub fn hash_password(password: &str) -> ApiResult<String> {
    let salt_bytes: [u8; 16] = random_bytes()?;
    let salt = SaltString::encode_b64(&salt_bytes)
        .map_err(|e| ApiError::Internal(format!("salt: {e}")))?;
    argon()?
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| ApiError::Internal(format!("hash: {e}")))
}

pub fn verify_password(phc: &str, password: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(phc) else {
        return false;
    };
    argon()
        .map(|a| a.verify_password(password.as_bytes(), &parsed).is_ok())
        .unwrap_or(false)
}

/// A hash to verify against for unknown emails, so timing doesn't reveal which emails exist.
fn dummy_hash() -> &'static str {
    static DUMMY: OnceLock<String> = OnceLock::new();
    DUMMY.get_or_init(|| {
        let pw: [u8; 16] = random_bytes().unwrap_or([7u8; 16]);
        hash_password(&URL_SAFE_NO_PAD.encode(pw)).unwrap_or_default()
    })
}

pub fn validate_password(password: &str) -> Result<(), ApiError> {
    let n = password.chars().count();
    if n < MIN_PASSWORD_LEN {
        return Err(ApiError::field(
            "password",
            format!("Use at least {MIN_PASSWORD_LEN} characters."),
        ));
    }
    if password.len() > MAX_PASSWORD_LEN {
        return Err(ApiError::field(
            "password",
            format!("Use at most {MAX_PASSWORD_LEN} characters."),
        ));
    }
    Ok(())
}

pub fn validate_email(email: &str) -> Result<(), ApiError> {
    let ok = email.len() <= 254
        && email
            .split_once('@')
            .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty());
    if ok {
        Ok(())
    } else {
        Err(ApiError::field("email", "Enter an email address."))
    }
}

/// Creates the user or replaces its password. Every path that sets a password goes
/// through here, so the minimum length is enforced everywhere.
pub async fn set_password(db: &PgPool, email: &str, password: &str) -> ApiResult<i64> {
    validate_email(email)?;
    validate_password(password)?;
    let hash = hash_password(password)?;
    let existing =
        sqlx::query_scalar!("SELECT id FROM users WHERE lower(email) = lower($1)", email)
            .fetch_optional(db)
            .await?;
    match existing {
        Some(id) => {
            sqlx::query!(
                "UPDATE users SET password_hash = $2 WHERE id = $1",
                id,
                hash
            )
            .execute(db)
            .await?;
            sqlx::query!("DELETE FROM sessions WHERE user_id = $1", id)
                .execute(db)
                .await?;
            Ok(id)
        }
        None => Ok(sqlx::query_scalar!(
            "INSERT INTO users (email, password_hash) VALUES ($1, $2) RETURNING id",
            email,
            hash
        )
        .fetch_one(db)
        .await?),
    }
}

/// Returns the user id when email and password match. Unknown emails still pay for one verify.
pub async fn check_credentials(
    db: &PgPool,
    email: &str,
    password: &str,
) -> ApiResult<Option<(i64, String)>> {
    let row = sqlx::query!(
        "SELECT id, email, password_hash FROM users WHERE lower(email) = lower($1)",
        email
    )
    .fetch_optional(db)
    .await?;
    let pw = password.to_string();
    match row {
        Some(r) => {
            let ok = tokio::task::spawn_blocking(move || verify_password(&r.password_hash, &pw))
                .await
                .unwrap_or(false);
            Ok(ok.then_some((r.id, r.email)))
        }
        None => {
            let _ = tokio::task::spawn_blocking(move || verify_password(dummy_hash(), &pw)).await;
            Ok(None)
        }
    }
}

// ------------------------------------------------------------------ sessions

pub async fn create_session(db: &PgPool, user_id: i64) -> ApiResult<String> {
    let token_bytes: [u8; 32] = random_bytes()?;
    let token = URL_SAFE_NO_PAD.encode(token_bytes);
    let id_hash = sha256(token.as_bytes()).to_vec();
    sqlx::query!(
        "INSERT INTO sessions (id_hash, user_id, expires_at) VALUES ($1, $2, now() + make_interval(days => $3))",
        id_hash,
        user_id,
        SESSION_DAYS as i32
    )
    .execute(db)
    .await?;
    sqlx::query!("DELETE FROM sessions WHERE expires_at < now()")
        .execute(db)
        .await?;
    Ok(token)
}

pub fn session_cookie(token: &str, secure: bool) -> String {
    format!(
        "{COOKIE}={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age={}{}",
        SESSION_DAYS * 86_400,
        if secure { "; Secure" } else { "" }
    )
}

pub fn clear_cookie(secure: bool) -> String {
    format!(
        "{COOKIE}=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0{}",
        if secure { "; Secure" } else { "" }
    )
}

pub fn cookie_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|kv| kv.trim().split_once('='))
        .find(|(k, _)| *k == COOKIE)
        .map(|(_, v)| v.to_string())
        .filter(|v| !v.is_empty() && v.len() <= 128)
}

#[derive(Debug, Clone)]
pub struct CurrentUser {
    pub id: i64,
    pub email: String,
    pub session_hash: Vec<u8>,
}

/// Session check for every cookie route. Bumps `expires_at` (sliding 30 days) at most
/// once an hour and re-issues the cookie when it does.
pub async fn require_session(
    State(state): State<AppState>,
    mut req: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let token = cookie_token(req.headers()).ok_or(ApiError::Unauthorized)?;
    let id_hash = sha256(token.as_bytes()).to_vec();
    let row = sqlx::query!(
        r#"SELECT s.user_id, u.email, (s.last_seen_at < now() - make_interval(secs => $2)) AS "stale!"
           FROM sessions s JOIN users u ON u.id = s.user_id
           WHERE s.id_hash = $1 AND s.expires_at > now()"#,
        id_hash,
        SESSION_BUMP_S as f64
    )
    .fetch_optional(&state.db)
    .await?
    .ok_or(ApiError::Unauthorized)?;
    if row.stale {
        sqlx::query!(
            "UPDATE sessions SET last_seen_at = now(), expires_at = now() + make_interval(days => $2) WHERE id_hash = $1",
            id_hash,
            SESSION_DAYS as i32
        )
        .execute(&state.db)
        .await?;
    }
    req.extensions_mut().insert(CurrentUser {
        id: row.user_id,
        email: row.email,
        session_hash: id_hash,
    });
    let mut res = next.run(req).await;
    if row.stale && !res.headers().contains_key(header::SET_COOKIE) {
        if let Ok(v) = HeaderValue::from_str(&session_cookie(&token, state.cfg.secure_cookie)) {
            res.headers_mut().append(header::SET_COOKIE, v);
        }
    }
    Ok(res)
}

// ------------------------------------------------------------------ CSRF

/// Mutating cookie routes need `Content-Type: application/json`, and an `Origin`, when
/// present, must match `Host` or an allowed origin. `/api/gsi` is not behind this.
pub async fn csrf_guard(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let m = req.method();
    if m != Method::GET && m != Method::HEAD && m != Method::OPTIONS {
        let ct_ok = req
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(|v| {
                v.split(';')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .eq_ignore_ascii_case("application/json")
            })
            .unwrap_or(false);
        if !ct_ok {
            return Err(ApiError::Forbidden(
                "Mutating requests must send Content-Type: application/json.",
            ));
        }
        if let Some(origin) = req.headers().get(header::ORIGIN) {
            let origin = origin.to_str().unwrap_or("null").trim_end_matches('/');
            if !origin_allowed(origin, req.headers(), &state.cfg.allowed_origins) {
                return Err(ApiError::Forbidden("Origin does not match this server."));
            }
        }
    }
    Ok(next.run(req).await)
}

pub fn origin_allowed(origin: &str, headers: &HeaderMap, allowed: &[String]) -> bool {
    if allowed.iter().any(|a| a == origin) {
        return true;
    }
    let Some(origin_host) = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
    else {
        return false;
    };
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    !host.is_empty() && origin_host.eq_ignore_ascii_case(host)
}

// ------------------------------------------------------------------ login throttle

pub const LOGIN_MAX_FAILURES: usize = 5;
pub const LOGIN_WINDOW: Duration = Duration::from_secs(30);
/// Distinct client IPs tracked at once; beyond this the limiter refuses (fails closed).
pub const LOGIN_MAX_TRACKED: usize = 10_000;

#[derive(Default)]
pub struct LoginLimiter {
    failures: HashMap<IpAddr, VecDeque<Instant>>,
}

impl LoginLimiter {
    fn prune(&mut self, now: Instant) {
        self.failures.retain(|_, q| {
            while q
                .front()
                .is_some_and(|t| now.duration_since(*t) >= LOGIN_WINDOW)
            {
                q.pop_front();
            }
            !q.is_empty()
        });
    }

    /// `Err(retry_after_s)` when this IP must wait.
    pub fn check(&mut self, ip: IpAddr, now: Instant) -> Result<(), u64> {
        self.prune(now);
        if self.failures.len() >= LOGIN_MAX_TRACKED && !self.failures.contains_key(&ip) {
            return Err(LOGIN_WINDOW.as_secs());
        }
        match self.failures.get(&ip) {
            Some(q) if q.len() >= LOGIN_MAX_FAILURES => {
                let oldest = q.front().copied().unwrap_or(now);
                let wait = LOGIN_WINDOW
                    .saturating_sub(now.duration_since(oldest))
                    .as_secs()
                    .max(1);
                Err(wait)
            }
            _ => Ok(()),
        }
    }

    pub fn fail(&mut self, ip: IpAddr, now: Instant) {
        self.failures.entry(ip).or_default().push_back(now);
    }
}

/// Throttle gate. A poisoned lock refuses the attempt (fails closed).
pub fn login_gate(state: &AppState, ip: IpAddr) -> Result<(), ApiError> {
    match state.limiter.lock() {
        Ok(mut l) => l.check(ip, Instant::now()).map_err(ApiError::RateLimited),
        Err(_) => Err(ApiError::RateLimited(LOGIN_WINDOW.as_secs())),
    }
}

pub fn login_failed(state: &AppState, ip: IpAddr) {
    lock(&state.limiter).fail(ip, Instant::now());
}

/// Client IP: the socket peer, unless FOGLINE_TRUSTED_PROXY_HOPS says N proxies append
/// to X-Forwarded-For, in which case the entry N from the right is the client.
pub fn client_ip(
    peer: Option<ConnectInfo<SocketAddr>>,
    headers: &HeaderMap,
    hops: usize,
) -> Option<IpAddr> {
    let socket_ip = peer.map(|c| c.0.ip());
    if hops == 0 {
        return socket_ip;
    }
    let chain: Vec<IpAddr> = headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .filter_map(|s| s.trim().parse::<IpAddr>().ok())
        .collect();
    if chain.len() >= hops {
        Some(chain[chain.len() - hops])
    } else {
        socket_ip
    }
}

// ------------------------------------------------------------------ server secret + GSI token

/// 32-byte server secret: FOGLINE_SECRET (64 hex chars) or `<data dir>/secret.key`,
/// created with mode 0600 on first boot.
pub fn load_secret(hex: Option<&str>, data_dir: &Path) -> Result<[u8; 32], String> {
    if let Some(h) = hex {
        return decode_hex32(h)
            .ok_or_else(|| "FOGLINE_SECRET must be 64 hex characters".to_string());
    }
    let path = data_dir.join("secret.key");
    if let Ok(existing) = std::fs::read(&path) {
        return existing
            .get(..32)
            .and_then(|s| s.try_into().ok())
            .ok_or_else(|| format!("{} is shorter than 32 bytes", path.display()));
    }
    std::fs::create_dir_all(data_dir).map_err(|e| format!("create {}: {e}", data_dir.display()))?;
    let secret: [u8; 32] = random_bytes().map_err(|e| e.to_string())?;
    write_private(&path, &secret).map_err(|e| format!("write {}: {e}", path.display()))?;
    Ok(secret)
}

#[cfg(unix)]
fn write_private(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    f.write_all(data)
}

#[cfg(not(unix))]
fn write_private(path: &Path, data: &[u8]) -> std::io::Result<()> {
    std::fs::write(path, data)
}

fn decode_hex32(h: &str) -> Option<[u8; 32]> {
    let h = h.trim();
    if h.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(h.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

/// token = base64url(HMAC-SHA256(server_secret, nonce))[..32]
pub fn derive_gsi_token(secret: &[u8; 32], nonce: &[u8]) -> ApiResult<String> {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(secret)
        .map_err(|e| ApiError::Internal(format!("hmac: {e}")))?;
    mac.update(nonce);
    let full = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());
    Ok(full.chars().take(32).collect())
}

pub fn token_matches(token: &str, expected_hash: &[u8; 32]) -> bool {
    let h = sha256(token.as_bytes());
    bool::from(h.ct_eq(expected_hash))
}

#[cfg(test)]
#[allow(clippy::needless_range_loop)]
mod tests {
    use super::*;

    #[test]
    fn limiter_blocks_after_five_and_recovers() {
        let mut l = LoginLimiter::default();
        let ip: IpAddr = [10, 0, 0, 1].into();
        let t0 = Instant::now();
        for _ in 0..5 {
            assert!(l.check(ip, t0).is_ok());
            l.fail(ip, t0);
        }
        assert!(l.check(ip, t0).is_err());
        assert!(l.check([10, 0, 0, 2].into(), t0).is_ok());
        assert!(l.check(ip, t0 + LOGIN_WINDOW).is_ok());
    }

    #[test]
    fn client_ip_honours_hops() {
        let peer = Some(ConnectInfo(SocketAddr::from(([172, 18, 0, 5], 5555))));
        let mut h = HeaderMap::new();
        h.insert(
            "x-forwarded-for",
            HeaderValue::from_static("1.1.1.1, 2.2.2.2, 3.3.3.3"),
        );
        assert_eq!(client_ip(peer, &h, 0), Some([172, 18, 0, 5].into()));
        assert_eq!(client_ip(peer, &h, 1), Some([3, 3, 3, 3].into()));
        assert_eq!(client_ip(peer, &h, 2), Some([2, 2, 2, 2].into()));
        assert_eq!(client_ip(peer, &h, 9), Some([172, 18, 0, 5].into()));
    }

    #[test]
    fn origin_check() {
        let mut h = HeaderMap::new();
        h.insert(header::HOST, HeaderValue::from_static("127.0.0.1:3000"));
        assert!(origin_allowed("http://127.0.0.1:3000", &h, &[]));
        assert!(!origin_allowed("http://evil.example", &h, &[]));
        assert!(!origin_allowed("null", &h, &[]));
        assert!(origin_allowed(
            "http://evil.example",
            &h,
            &["http://evil.example".into()]
        ));
    }

    #[test]
    fn token_derivation_and_check() {
        let secret = [1u8; 32];
        let a = derive_gsi_token(&secret, &[2u8; 16]).unwrap_or_default();
        let b = derive_gsi_token(&secret, &[3u8; 16]).unwrap_or_default();
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
        assert!(token_matches(&a, &sha256(a.as_bytes())));
        assert!(!token_matches(&b, &sha256(a.as_bytes())));
    }

    #[test]
    fn password_rules_and_hash() {
        assert!(validate_password("short").is_err());
        assert!(validate_password(DEMO_PASSWORD).is_ok());
        let h = hash_password(DEMO_PASSWORD).unwrap_or_default();
        assert!(h.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"));
        assert!(verify_password(&h, DEMO_PASSWORD));
        assert!(!verify_password(&h, "fogline-demx"));
        assert_eq!(decode_hex32(&"ab".repeat(32)), Some([0xab; 32]));
    }
}
