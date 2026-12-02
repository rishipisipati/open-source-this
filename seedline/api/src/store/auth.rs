//! users + sessions.

use chrono::{DateTime, Utc};
use sqlx::PgConnection;

pub struct UserRow {
    pub id: i64,
    pub email: String,
    pub password_hash: String,
    pub display_name: String,
}

pub async fn user_by_email(conn: &mut PgConnection, email: &str) -> sqlx::Result<Option<UserRow>> {
    sqlx::query_as!(UserRow, "SELECT id, email, password_hash, display_name FROM users WHERE email = $1", email)
        .fetch_optional(conn)
        .await
}

pub async fn first_user(conn: &mut PgConnection) -> sqlx::Result<Option<UserRow>> {
    sqlx::query_as!(UserRow, "SELECT id, email, password_hash, display_name FROM users ORDER BY id LIMIT 1")
        .fetch_optional(conn)
        .await
}

pub async fn insert_user(conn: &mut PgConnection, email: &str, password_hash: &str, display_name: &str) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        "INSERT INTO users (email, password_hash, display_name) VALUES ($1, $2, $3)
         ON CONFLICT (email) DO UPDATE SET email = EXCLUDED.email RETURNING id",
        email,
        password_hash,
        display_name
    )
    .fetch_one(conn)
    .await
}

pub async fn insert_session(
    conn: &mut PgConnection,
    token_hash: &[u8],
    user_id: i64,
    now: DateTime<Utc>,
    expires_at: DateTime<Utc>,
    absolute_expires_at: DateTime<Utc>,
    user_agent: Option<&str>,
) -> sqlx::Result<()> {
    sqlx::query!(
        "INSERT INTO sessions (token_hash, user_id, created_at, last_seen_at, expires_at, absolute_expires_at, user_agent)
         VALUES ($1, $2, $3, $3, $4, $5, $6)",
        token_hash,
        user_id,
        now,
        expires_at,
        absolute_expires_at,
        user_agent
    )
    .execute(conn)
    .await?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct SessionUser {
    pub session_id: i64,
    pub user_id: i64,
    pub email: String,
    pub display_name: String,
    pub last_seen_at: DateTime<Utc>,
    pub absolute_expires_at: DateTime<Utc>,
}

pub async fn session_by_hash(
    conn: &mut PgConnection,
    token_hash: &[u8],
    now: DateTime<Utc>,
) -> sqlx::Result<Option<SessionUser>> {
    sqlx::query_as!(
        SessionUser,
        "SELECT s.id AS session_id, u.id AS user_id, u.email, u.display_name, s.last_seen_at, s.absolute_expires_at
         FROM sessions s JOIN users u ON u.id = s.user_id
         WHERE s.token_hash = $1 AND s.expires_at > $2 AND s.absolute_expires_at > $2",
        token_hash,
        now
    )
    .fetch_optional(conn)
    .await
}

pub async fn bump_session(conn: &mut PgConnection, id: i64, now: DateTime<Utc>, expires_at: DateTime<Utc>) -> sqlx::Result<()> {
    sqlx::query!("UPDATE sessions SET last_seen_at = $2, expires_at = $3 WHERE id = $1", id, now, expires_at)
        .execute(conn)
        .await?;
    Ok(())
}

pub async fn delete_session(conn: &mut PgConnection, id: i64) -> sqlx::Result<()> {
    sqlx::query!("DELETE FROM sessions WHERE id = $1", id).execute(conn).await?;
    Ok(())
}

pub async fn purge_sessions(conn: &mut PgConnection, now: DateTime<Utc>) -> sqlx::Result<u64> {
    let r = sqlx::query!("DELETE FROM sessions WHERE expires_at <= $1 OR absolute_expires_at <= $1", now).execute(conn).await?;
    Ok(r.rows_affected())
}
