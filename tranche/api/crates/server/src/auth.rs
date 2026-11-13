//! Auth (ADR D2): users with argon2id hashes, server-side sessions in an HttpOnly cookie,
//! a login throttle, the `CurrentUser` extractor and the `tranche user` CLI.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Instant;

use argon2::password_hash::rand_core::{OsRng, RngCore};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use axum::extract::{FromRequestParts, State};
use axum::http::request::Parts;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use base64::Engine;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::config::Config;
use crate::dto::{AuthStatus, LoginRequest, Problem, User};
use crate::error::{ApiError, ApiResult};
use crate::http::{ApiJson, ClientIp, Fields};
use crate::AppState;

pub const COOKIE: &str = "tranche_session";
const SESSION_DAYS: i64 = 7;
const SESSION_MAX_DAYS: i64 = 30;

// ------------------------------------------------------------------ passwords

fn argon() -> Argon2<'static> {
    // m = 19 MiB, t = 2, p = 1 (ADR D2).
    let params = Params::new(19 * 1024, 2, 1, None).unwrap_or_default();
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
}

/// Hashes a password to an argon2id PHC string.
pub fn hash_password(plain: &str) -> Result<String, String> {
    let salt = SaltString::generate(&mut OsRng);
    argon().hash_password(plain.as_bytes(), &salt).map(|h| h.to_string()).map_err(|e| e.to_string())
}

/// Verifies a password against a PHC string (any argon2 variant/params encoded in it).
pub fn verify_password(phc: &str, plain: &str) -> bool {
    match PasswordHash::new(phc) {
        Ok(h) => Argon2::default().verify_password(plain.as_bytes(), &h).is_ok(),
        Err(_) => false,
    }
}

async fn verify_blocking(phc: String, plain: String) -> bool {
    tokio::task::spawn_blocking(move || verify_password(&phc, &plain)).await.unwrap_or(false)
}

fn sha256(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

fn new_token() -> String {
    let mut b = [0u8; 32];
    OsRng.fill_bytes(&mut b);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

// ------------------------------------------------------------------ throttle

/// In-process token bucket keyed by an arbitrary string (ADR D2: 5/min, burst 5 per (ip, user)).
#[derive(Default)]
pub struct Throttle {
    buckets: Mutex<HashMap<String, (f64, Instant)>>,
}

impl Throttle {
    /// Takes one token; `Err(seconds)` when empty.
    pub fn take(&self, key: &str, per_minute: u32) -> Result<(), u64> {
        let per_min = per_minute.max(1) as f64;
        let rate = per_min / 60.0;
        let now = Instant::now();
        let Ok(mut map) = self.buckets.lock() else { return Ok(()) };
        if map.len() > 10_000 {
            map.retain(|_, (_, t)| now.duration_since(*t).as_secs() < 120);
        }
        let e = map.entry(key.to_string()).or_insert((per_min, now));
        e.0 = (e.0 + now.duration_since(e.1).as_secs_f64() * rate).min(per_min);
        e.1 = now;
        if e.0 >= 1.0 {
            e.0 -= 1.0;
            Ok(())
        } else {
            Err(((1.0 - e.0) / rate).ceil().max(1.0) as u64)
        }
    }
}

// ------------------------------------------------------------------ current user

/// The signed-in user (401 `unauthenticated` otherwise).
#[derive(Debug, Clone)]
pub struct CurrentUser {
    pub id: Uuid,
    pub username: String,
    pub display_name: String,
    pub role: String,
    pub token_hash: Vec<u8>,
}

impl CurrentUser {
    pub fn require_admin(&self) -> ApiResult<()> {
        if self.role == "admin" {
            Ok(())
        } else {
            Err(ApiError::forbidden().detail("Only an admin can do this."))
        }
    }
    pub fn to_dto(&self) -> User {
        User { id: self.id, username: self.username.clone(), display_name: self.display_name.clone(), role: self.role.clone() }
    }
}

fn cookie_token(headers: &HeaderMap) -> Option<String> {
    headers.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).find_map(|kv| {
        let (k, v) = kv.trim().split_once('=')?;
        (k == COOKIE && !v.is_empty()).then(|| v.to_string())
    })
}

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let token = cookie_token(&parts.headers).ok_or_else(ApiError::unauthenticated)?;
        let hash = sha256(&token);
        let row = sqlx::query!(
            r#"SELECT u.id, u.username::text AS "username!", u.display_name, u.role::text AS "role!",
                      (s.last_seen_at < now() - interval '5 minutes') AS "touch!"
               FROM sessions s JOIN users u ON u.id = s.user_id
               WHERE s.id_hash = $1 AND s.expires_at > now() AND u.disabled_at IS NULL"#,
            hash
        )
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(ApiError::unauthenticated)?;
        if row.touch {
            sqlx::query!(
                "UPDATE sessions SET last_seen_at = now(),
                     expires_at = least(now() + make_interval(days => $2), created_at + make_interval(days => $3))
                 WHERE id_hash = $1",
                hash,
                SESSION_DAYS as i32,
                SESSION_MAX_DAYS as i32
            )
            .execute(&state.pool)
            .await?;
        }
        Ok(CurrentUser { id: row.id, username: row.username, display_name: row.display_name, role: row.role, token_hash: hash })
    }
}

// ------------------------------------------------------------------ bootstrap

async fn users_empty(pool: &PgPool) -> ApiResult<bool> {
    Ok(sqlx::query_scalar!(r#"SELECT NOT EXISTS (SELECT 1 FROM users) AS "e!""#).fetch_one(pool).await?)
}

/// Seeds the first admin from `TRANCHE_ADMIN_USERNAME` / `TRANCHE_ADMIN_PASSWORD_HASH` when the
/// users table is empty.
pub async fn bootstrap_admin(pool: &PgPool, cfg: &Config) -> Result<(), sqlx::Error> {
    let (Some(user), Some(hash)) = (&cfg.admin_username, &cfg.admin_password_hash) else { return Ok(()) };
    if PasswordHash::new(hash).is_err() {
        tracing::error!("TRANCHE_ADMIN_PASSWORD_HASH is not a valid argon2 PHC string; admin not created");
        return Ok(());
    }
    let display = cfg.admin_display_name.clone().unwrap_or_else(|| user.clone());
    let res = sqlx::query!(
        "INSERT INTO users (id, username, display_name, password_hash, role)
         SELECT $1, $2::text, $3, $4, 'admin' WHERE NOT EXISTS (SELECT 1 FROM users)",
        Uuid::now_v7(),
        user,
        display,
        hash
    )
    .execute(pool)
    .await?;
    if res.rows_affected() > 0 {
        tracing::info!(username = %user, "created first admin from environment");
    }
    Ok(())
}

// ------------------------------------------------------------------ handlers

#[utoipa::path(get, path = "/auth/status", tag = "Auth", operation_id = "getAuthStatus", security(()),
    responses((status = 200, body = AuthStatus), (status = 429, body = Problem)))]
pub async fn status(State(st): State<AppState>, ClientIp(ip): ClientIp) -> ApiResult<axum::Json<AuthStatus>> {
    st.throttle.take(&format!("status:{ip}"), st.cfg.status_per_minute).map_err(ApiError::rate_limited)?;
    let configured = st.cfg.admin_username.is_some() && st.cfg.admin_password_hash.is_some();
    let setup_required = users_empty(&st.pool).await? && !configured;
    Ok(axum::Json(AuthStatus { setup_required, instance_host: st.cfg.instance_host(), version: env!("CARGO_PKG_VERSION").into() }))
}

const DUMMY_HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$c29tZXNhbHRzb21lc2FsdA$7VBp0Yb9h0XcXqk6m0qkTt6Qk2ArvPpS2bJm4M2+1jE";

#[utoipa::path(post, path = "/auth/login", tag = "Auth", operation_id = "login", security(()), request_body = LoginRequest,
    responses((status = 200, body = User), (status = 401, body = Problem), (status = 422, body = Problem), (status = 429, body = Problem), (status = 503, body = Problem)))]
pub async fn login(State(st): State<AppState>, headers: HeaderMap, ClientIp(ip): ClientIp, ApiJson(body): ApiJson<Value>) -> ApiResult<Response> {
    let mut f = Fields::new(&body, "");
    let username = f.str_req("username", 64, "Enter your username.", "Keep the username under 64 characters.");
    let password = match f.raw("password") {
        Some(Value::String(s)) if !s.is_empty() && s.len() <= 1024 => Some(s.clone()),
        Some(Value::String(s)) if s.len() > 1024 => {
            f.push("password", "too_long", "Keep the password under 1,024 characters.", json!({"max": 1024}));
            None
        }
        _ => {
            f.required("password", "Enter your password.");
            None
        }
    };
    if !f.errs.is_empty() {
        return Err(ApiError::validation(f.errs));
    }
    let (Some(username), Some(password)) = (username, password) else { return Err(ApiError::internal()) };
    st.throttle.take(&format!("login:{ip}:{}", username.to_lowercase()), st.cfg.login_per_minute).map_err(ApiError::rate_limited)?;
    if users_empty(&st.pool).await? {
        return Err(ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "auth_not_configured")
            .detail("No admin account is configured. Set TRANCHE_ADMIN_USERNAME and TRANCHE_ADMIN_PASSWORD_HASH and restart."));
    }
    let user = sqlx::query!(
        r#"SELECT id, username::text AS "username!", display_name, password_hash, role::text AS "role!"
           FROM users WHERE username = $1::text::citext AND disabled_at IS NULL"#,
        username
    )
    .fetch_optional(&st.pool)
    .await?;
    let phc = user.as_ref().map(|u| u.password_hash.clone()).unwrap_or_else(|| DUMMY_HASH.to_string());
    let ok = verify_blocking(phc, password).await;
    let Some(user) = user.filter(|_| ok) else {
        tracing::info!(%ip, "failed sign-in");
        return Err(ApiError::new(StatusCode::UNAUTHORIZED, "invalid_credentials").detail("That username and password don't match. Check both and try again."));
    };
    let token = new_token();
    let ua = headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).map(|s| s.chars().take(300).collect::<String>());
    let ip_db = ip.parse::<std::net::IpAddr>().ok().map(|i| i.to_string());
    sqlx::query!(
        "INSERT INTO sessions (id_hash, user_id, expires_at, user_agent, ip)
         VALUES ($1, $2, now() + make_interval(days => $3), $4, $5::text::inet)",
        sha256(&token),
        user.id,
        SESSION_DAYS as i32,
        ua,
        ip_db
    )
    .execute(&st.pool)
    .await?;
    tracing::info!(user = %user.username, "signed in");
    let cookie = format!(
        "{COOKIE}={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age={}{}",
        SESSION_DAYS * 86_400,
        if st.cfg.secure_cookie() { "; Secure" } else { "" }
    );
    let dto = User { id: user.id, username: user.username, display_name: user.display_name, role: user.role };
    Ok(([(header::SET_COOKIE, cookie)], axum::Json(dto)).into_response())
}

#[utoipa::path(post, path = "/auth/logout", tag = "Auth", operation_id = "logout",
    responses((status = 204, description = "Signed out; cookie cleared."), (status = 401, body = Problem)))]
pub async fn logout(State(st): State<AppState>, user: CurrentUser) -> ApiResult<Response> {
    sqlx::query!("DELETE FROM sessions WHERE id_hash = $1", user.token_hash).execute(&st.pool).await?;
    let cookie = format!("{COOKIE}=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0{}", if st.cfg.secure_cookie() { "; Secure" } else { "" });
    Ok((StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie)]).into_response())
}

#[utoipa::path(get, path = "/auth/me", tag = "Auth", operation_id = "getCurrentUser",
    responses((status = 200, body = User), (status = 401, body = Problem)))]
pub async fn me(user: CurrentUser) -> axum::Json<User> {
    axum::Json(user.to_dto())
}

/// Hourly purge of expired sessions and stale import uploads.
pub async fn purge(pool: &PgPool) -> Result<(), sqlx::Error> {
    let s = sqlx::query!("DELETE FROM sessions WHERE expires_at < now()").execute(pool).await?.rows_affected();
    let i = sqlx::query!("DELETE FROM imports WHERE committed_at IS NULL AND expires_at < now()").execute(pool).await?.rows_affected();
    if s + i > 0 {
        tracing::info!(sessions = s, imports = i, "purged expired rows");
    }
    Ok(())
}

// ------------------------------------------------------------------ CLI

fn read_password() -> Result<String, String> {
    if let Ok(p) = std::env::var("TRANCHE_PASSWORD") {
        if !p.is_empty() {
            return Ok(p);
        }
    }
    eprint!("Password: ");
    let mut s = String::new();
    std::io::stdin().read_line(&mut s).map_err(|e| e.to_string())?;
    let p = s.trim_end_matches(['\n', '\r']).to_string();
    if p.len() < 8 {
        return Err("password must be at least 8 characters".into());
    }
    Ok(p)
}

fn opt(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

/// `tranche user add|disable|enable|set-password|set-role|list …`
pub async fn cli(pool: &PgPool, args: &[String]) -> Result<(), String> {
    let usage = "usage: tranche user add <username> [--display-name NAME] [--role admin|member]\n       tranche user set-password <username>\n       tranche user set-role <username> admin|member\n       tranche user disable|enable <username>\n       tranche user list\n(password from TRANCHE_PASSWORD or stdin)";
    let sub = args.first().map(String::as_str).ok_or(usage)?;
    let db = |e: sqlx::Error| e.to_string();
    match sub {
        "list" => {
            let rows = sqlx::query!(r#"SELECT username::text AS "u!", display_name, role::text AS "r!", disabled_at IS NOT NULL AS "d!" FROM users ORDER BY username"#)
                .fetch_all(pool)
                .await
                .map_err(db)?;
            for r in rows {
                println!("{}\t{}\t{}{}", r.u, r.r, r.display_name, if r.d { "\t(disabled)" } else { "" });
            }
        }
        "add" => {
            let name = args.get(1).ok_or(usage)?;
            let role = opt(args, "--role").unwrap_or_else(|| "member".into());
            if role != "admin" && role != "member" {
                return Err("role must be admin or member".into());
            }
            let display = opt(args, "--display-name").unwrap_or_else(|| name.clone());
            let hash = hash_password(&read_password()?)?;
            sqlx::query!("INSERT INTO users (id, username, display_name, password_hash, role) VALUES ($1, $2::text, $3, $4, $5::text::user_role)", Uuid::now_v7(), name, display, hash, role)
                .execute(pool)
                .await
                .map_err(db)?;
            println!("added {name} ({role})");
        }
        "set-password" => {
            let name = args.get(1).ok_or(usage)?;
            let hash = hash_password(&read_password()?)?;
            let r = sqlx::query!("UPDATE users SET password_hash = $2 WHERE username = $1::text::citext RETURNING id", name, hash).fetch_optional(pool).await.map_err(db)?.ok_or("no such user")?;
            sqlx::query!("DELETE FROM sessions WHERE user_id = $1", r.id).execute(pool).await.map_err(db)?;
            println!("password changed for {name}; their sessions were signed out");
        }
        "set-role" => {
            let name = args.get(1).ok_or(usage)?;
            let role = args.get(2).ok_or(usage)?;
            if role != "admin" && role != "member" {
                return Err("role must be admin or member".into());
            }
            sqlx::query!("UPDATE users SET role = $2::text::user_role WHERE username = $1::text::citext RETURNING id", name, role).fetch_optional(pool).await.map_err(db)?.ok_or("no such user")?;
            println!("{name} is now {role}");
        }
        "disable" | "enable" => {
            let name = args.get(1).ok_or(usage)?;
            let disable = sub == "disable";
            let r = sqlx::query!("UPDATE users SET disabled_at = CASE WHEN $2 THEN now() ELSE NULL END WHERE username = $1::text::citext RETURNING id", name, disable)
                .fetch_optional(pool)
                .await
                .map_err(db)?
                .ok_or("no such user")?;
            if disable {
                sqlx::query!("DELETE FROM sessions WHERE user_id = $1", r.id).execute(pool).await.map_err(db)?;
            }
            println!("{name} {}", if disable { "disabled" } else { "enabled" });
        }
        _ => return Err(usage.into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn throttle_bucket() {
        let t = Throttle::default();
        for _ in 0..5 {
            assert!(t.take("k", 5).is_ok());
        }
        let wait = t.take("k", 5).unwrap_err();
        assert!((1..=12).contains(&wait));
        assert!(t.take("other", 5).is_ok());
    }

    #[test]
    fn hash_roundtrip_and_cookie() {
        let h = hash_password("tranche-demo").unwrap();
        assert!(h.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"));
        assert!(verify_password(&h, "tranche-demo"));
        assert!(!verify_password(&h, "nope"));
        assert!(!verify_password(DUMMY_HASH, "x"));
        let mut hm = HeaderMap::new();
        hm.insert(header::COOKIE, "a=1; tranche_session=abc; b=2".parse().unwrap());
        assert_eq!(cookie_token(&hm).as_deref(), Some("abc"));
    }
}
