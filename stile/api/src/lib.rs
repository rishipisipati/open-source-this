//! Stile API library: HTTP layer, persistence, seed.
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
pub mod service;
pub mod sim;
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
    check_skill_ids(&pool).await?;
    let reset = store::classes::reset_running(&pool).await?;
    if reset > 0 {
        tracing::info!(classes = reset, "reset simulators left running by a previous process");
    }
    if cfg.seed_demo {
        seed::ensure_seeded(&pool, &cfg).await?;
    }
    http::AppState::new(pool, cfg)
}

/// The engine maps skills by fixed id (0002 insert order); refuse to start if the table disagrees.
async fn check_skill_ids(pool: &sqlx::PgPool) -> Result<(), error::AppError> {
    for s in store::catalog::skills(pool).await? {
        if domain::skills::SkillCode::from_id(s.id).map(|c| c.code()) != Some(s.code.as_str()) {
            return Err(error::AppError::internal(format!("skill {} has unexpected id {}", s.code, s.id)));
        }
    }
    Ok(())
}
