//! Server-side sessions keyed by sha256(token). Absolute lifetime 7 days; idle expiry slides.

use sqlx::PgExecutor;

use crate::domain::types::Role;
use crate::error::AppResult;

/// Sliding idle lifetime of a session.
pub const SESSION_HOURS: i64 = 12;
/// Refresh `last_seen_at` / re-issue the cookie at most this often.
pub const REFRESH_AFTER_SECS: i64 = 5 * 60;

#[derive(Debug, Clone)]
pub struct Active {
    pub user_id: i64,
    pub email: String,
    pub name: String,
    pub role: Role,
    /// Older than REFRESH_AFTER_SECS since last refresh: extend and re-issue the cookie.
    pub stale: bool,
}

pub async fn create(db: impl PgExecutor<'_>, token_hash: &[u8], user_id: i64, user_agent: Option<&str>) -> AppResult<()> {
    sqlx::query!(
        "INSERT INTO sessions (token_hash, user_id, expires_at, user_agent)
         VALUES ($1, $2, now() + make_interval(hours => $3), $4)",
        token_hash,
        user_id,
        SESSION_HOURS as i32,
        user_agent
    )
    .execute(db)
    .await?;
    Ok(())
}

/// The live session for a token hash, with its user.
pub async fn active(db: impl PgExecutor<'_>, token_hash: &[u8]) -> AppResult<Option<Active>> {
    Ok(sqlx::query_as!(
        Active,
        r#"SELECT s.user_id, u.email, u.name, u.role AS "role: Role",
                  (s.last_seen_at < now() - make_interval(secs => $2)) AS "stale!"
           FROM sessions s JOIN users u ON u.id = s.user_id
           WHERE s.token_hash = $1 AND s.expires_at > now()
             AND s.created_at > now() - interval '7 days'"#,
        token_hash,
        REFRESH_AFTER_SECS as f64
    )
    .fetch_optional(db)
    .await?)
}

/// Slide the expiry (capped at created_at + 7 days). Returns the seconds left, for Max-Age.
pub async fn refresh(db: impl PgExecutor<'_>, token_hash: &[u8]) -> AppResult<Option<i64>> {
    Ok(sqlx::query_scalar!(
        r#"UPDATE sessions
           SET last_seen_at = now(),
               expires_at = LEAST(now() + make_interval(hours => $2), created_at + interval '7 days')
           WHERE token_hash = $1
           RETURNING EXTRACT(EPOCH FROM (expires_at - now()))::int8 AS "secs!""#,
        token_hash,
        SESSION_HOURS as i32
    )
    .fetch_optional(db)
    .await?)
}

pub async fn delete(db: impl PgExecutor<'_>, token_hash: &[u8]) -> AppResult<()> {
    sqlx::query!("DELETE FROM sessions WHERE token_hash = $1", token_hash)
        .execute(db)
        .await?;
    Ok(())
}

/// Delete expired sessions (runs hourly in-process, see main.rs).
pub async fn purge_expired(db: impl PgExecutor<'_>) -> Result<u64, sqlx::Error> {
    let r = sqlx::query!("DELETE FROM sessions WHERE expires_at <= now() OR created_at <= now() - interval '7 days'")
        .execute(db)
        .await?;
    Ok(r.rows_affected())
}
