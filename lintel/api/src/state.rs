//! Shared application state.

use crate::auth::RateLimiter;
use crate::config::Config;
use crate::crypto::Keys;
use sqlx::PgPool;
use std::ops::Deref;
use std::sync::Arc;
use tokio::sync::Semaphore;

pub struct Inner {
    pub pool: PgPool,
    pub cfg: Config,
    pub keys: Keys,
    pub limiter: RateLimiter,
    /// Bounds concurrent impact computations (2 CPUs) so they cannot starve request I/O.
    pub impact_sem: Semaphore,
    /// argon2id hash verified for unknown emails so timing does not reveal account existence.
    pub dummy_hash: String,
}

#[derive(Clone)]
pub struct AppState(pub Arc<Inner>);

impl Deref for AppState {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

impl AppState {
    /// Loads (or creates at first boot) the signing key and builds the state.
    pub async fn new(pool: PgPool, cfg: Config) -> Result<AppState, String> {
        let keys = crate::routes::oidc::load_or_create_keys(&pool, &cfg.secret_key).await?;
        let dummy_hash = tokio::task::spawn_blocking(|| crate::crypto::hash_password("lintel-dummy-password-for-timing"))
            .await
            .map_err(|e| e.to_string())??;
        Ok(AppState(Arc::new(Inner {
            pool,
            cfg,
            keys,
            limiter: RateLimiter::default(),
            impact_sem: Semaphore::new(2),
            dummy_hash,
        })))
    }
}
