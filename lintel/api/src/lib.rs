#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! Lintel API: Axum handlers over Postgres. Access decisions live in the `lintel-policy` crate.

pub mod auth;
pub mod config;
pub mod crypto;
pub mod dto;
pub mod error;
pub mod extract;
pub mod routes;
pub mod seed;
pub mod snapshot;
pub mod state;

pub use routes::{build_app, ApiDoc};
pub use state::AppState;

/// Embedded migrations (api/migrations).
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// Deletes expired sessions and OIDC authorizations; sweeps the rate limiter.
pub async fn cleanup(st: &AppState) -> Result<(), sqlx::Error> {
    sqlx::query!("DELETE FROM sessions WHERE expires_at < now() OR absolute_expires_at < now()").execute(&st.pool).await?;
    sqlx::query!("DELETE FROM oidc_authorizations WHERE expires_at < now() - interval '1 hour'").execute(&st.pool).await?;
    st.limiter.sweep();
    Ok(())
}
