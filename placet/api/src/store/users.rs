//! Users table.

use sqlx::PgExecutor;

use crate::domain::types::{Role, UserRef};
use crate::error::AppResult;

/// Row needed to verify a login.
#[derive(Debug, Clone)]
pub struct Credentials {
    pub id: i64,
    pub email: String,
    pub name: String,
    pub role: Role,
    pub password_hash: String,
}

pub async fn credentials_by_email(db: impl PgExecutor<'_>, email: &str) -> AppResult<Option<Credentials>> {
    let row = sqlx::query_as!(
        Credentials,
        r#"SELECT id, email, name, role AS "role: Role", password_hash FROM users WHERE email = $1"#,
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

/// Staff directory (audit "User" filter), ordered by name.
pub async fn list(db: impl PgExecutor<'_>) -> AppResult<Vec<UserRef>> {
    Ok(sqlx::query_as!(UserRef, r#"SELECT id, name, role AS "role: Role" FROM users ORDER BY name, id"#)
        .fetch_all(db)
        .await?)
}

pub async fn set_role(db: impl PgExecutor<'_>, id: i64, role: Role) -> AppResult<()> {
    sqlx::query!("UPDATE users SET role = $2 WHERE id = $1", id, role as Role).execute(db).await?;
    Ok(())
}
