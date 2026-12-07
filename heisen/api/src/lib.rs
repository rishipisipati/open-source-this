//! Heisen API: Axum handlers over Postgres, with all domain rules delegated to `engine`.

pub mod auth;
pub mod config;
pub mod csrf;
pub mod error;
pub mod extract;
pub mod ingest;
pub mod junit;
pub mod rate_limit;
pub mod recompute;
pub mod request_id;
pub mod router;
pub mod routes;
pub mod seed;
pub mod state;
pub mod util;

pub use router::{app, route_table};
pub use state::AppState;

/// Embedded migrations (`api/migrations`).
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// Create the admin user if it does not exist yet (never overwrites an existing password).
pub async fn ensure_admin(
    pool: &sqlx::PgPool,
    email: &str,
    password: &str,
) -> Result<bool, Box<dyn std::error::Error + Send + Sync>> {
    let hash = auth::hash_password(password)?;
    let inserted = sqlx::query!(
        r#"INSERT INTO users (email, display_name, password_hash) VALUES ($1::text::citext, 'Admin', $2)
           ON CONFLICT (email) DO NOTHING"#,
        email,
        hash
    )
    .execute(pool)
    .await?
    .rows_affected();
    Ok(inserted > 0)
}
