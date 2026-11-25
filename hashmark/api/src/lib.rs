//! Hashmark API library: HTTP layer, persistence, seed.
//!
//! Add domain rules in `src/domain/` (pure, unit-tested), queries in `src/store/`, routes in
//! `src/http/`, DTOs in `src/model.rs`. The contract is handoff/arch/openapi.yaml; integration tests
//! validate every response body against it (tests/common `expect`).
pub mod config;
pub mod domain;
pub mod error;
pub mod http;
pub mod model;
pub mod seed;
pub mod store;

pub use config::Config;

/// Embedded migrations (api/migrations).
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// Connect, migrate, optionally seed, and build the app state.
pub async fn bootstrap(cfg: Config) -> Result<http::AppState, error::AppError> {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(cfg.db_max_connections)
        .acquire_timeout(std::time::Duration::from_secs(10))
        .connect(&cfg.database_url)
        .await?;
    MIGRATOR.run(&pool).await.map_err(error::AppError::internal)?;
    tokio::fs::create_dir_all(&cfg.media_dir).await.map_err(|e| {
        error::AppError::internal(format!("cannot create media dir {}: {e}", cfg.media_dir.display()))
    })?;
    if cfg.seed_demo {
        seed::ensure_seeded(&pool, &cfg).await?;
    }
    http::AppState::new(pool, cfg)
}
