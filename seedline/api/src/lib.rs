//! Seedline API: self-hosted affiliate-ops console backend.
//!
//! Layers: `domain` (pure logic, unit-tested) <- `app` (use-cases, transactions) <- `http` (Axum handlers),
//! with `store` (sqlx repositories) and `adapter` (ShopAdapter boundary; the simulator is the only impl).

pub mod adapter;
pub mod app;
pub mod config;
pub mod domain;
pub mod error;
pub mod http;
pub mod store;

use sqlx::PgPool;

use crate::config::Config;
use crate::error::AppResult;

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// Migrations, seeding and simulator bootstrap. Idempotent.
pub async fn bootstrap(pool: &PgPool, cfg: &Config) -> AppResult<()> {
    MIGRATOR.run(pool).await.map_err(error::AppError::internal)?;
    if cfg.seed_demo {
        app::seed::seed_demo(pool, cfg).await?;
    } else {
        app::seed::ensure_admin(pool, cfg).await?;
    }
    let mut conn = pool.acquire().await?;
    if store::sim::state(&mut conn).await?.is_none() {
        let today = chrono::Utc::now();
        let epoch = chrono::DurationRound::duration_trunc(today, chrono::Duration::days(1)).map_err(error::AppError::internal)?;
        store::sim::insert_state(&mut conn, cfg.sim_seed, epoch, app::seed::SHOP_NAME).await?;
    }
    Ok(())
}
