//! Users table.

use sqlx::PgExecutor;

use crate::error::AppResult;

/// Row needed to verify a login.
#[derive(Debug, Clone)]
pub struct Credentials {
    pub id: i64,
    pub email: String,
    pub name: String,
    pub password_hash: String,
}

pub async fn credentials_by_email(db: impl PgExecutor<'_>, email: &str) -> AppResult<Option<Credentials>> {
    let row = sqlx::query_as!(
        Credentials,
        "SELECT id, email, name, password_hash FROM users WHERE email = $1",
        email
    )
    .fetch_optional(db)
    .await?;
    Ok(row)
}

pub async fn id_by_email(db: impl PgExecutor<'_>, email: &str) -> AppResult<Option<i64>> {
    Ok(sqlx::query_scalar!("SELECT id FROM users WHERE email = $1", email)
        .fetch_optional(db)
        .await?)
}

/// Every user id (the boot-time prewarm renders each user's previews and greetings).
pub async fn all_ids(db: impl PgExecutor<'_>) -> AppResult<Vec<i64>> {
    Ok(sqlx::query_scalar!("SELECT id FROM users ORDER BY id").fetch_all(db).await?)
}

/// Insert a user with an already-hashed password (use `http::auth::hash_new_password`).
pub async fn insert(db: impl PgExecutor<'_>, email: &str, name: &str, password_hash: &str) -> AppResult<i64> {
    Ok(sqlx::query_scalar!(
        "INSERT INTO users (email, name, password_hash) VALUES ($1, $2, $3) RETURNING id",
        email,
        name,
        password_hash
    )
    .fetch_one(db)
    .await?)
}
