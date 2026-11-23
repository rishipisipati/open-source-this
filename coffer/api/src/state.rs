//! Shared application state.

use std::collections::HashMap;
use std::ops::Deref;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

use sqlx::PgPool;
use tokio::sync::Semaphore;
use uuid::Uuid;

use crate::config::Config;
use crate::error::{ApiError, ApiResult};
use crate::storage::Storage;

pub struct Inner {
    pub db: PgPool,
    pub cfg: Config,
    /// Storage backend per configured source id.
    pub storages: RwLock<HashMap<Uuid, Arc<dyn Storage>>>,
    /// Bounds concurrent argon2 verifications (19 MiB each).
    pub argon: Semaphore,
    /// Agent API token buckets: agent id -> (tokens, last refill). One API instance, so in-process is valid.
    pub agent_buckets: Mutex<HashMap<Uuid, (f64, Instant)>>,
    /// Demo sign-in hint for GET /meta (only when seeded).
    pub demo_email: RwLock<Option<String>>,
}

#[derive(Clone)]
pub struct AppState(pub Arc<Inner>);

impl Deref for AppState {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

pub const AGENT_RATE_PER_MIN: f64 = 60.0;

impl AppState {
    pub fn new(db: PgPool, cfg: Config) -> AppState {
        AppState(Arc::new(Inner {
            db,
            cfg,
            storages: RwLock::new(HashMap::new()),
            argon: Semaphore::new(2),
            agent_buckets: Mutex::new(HashMap::new()),
            demo_email: RwLock::new(None),
        }))
    }

    pub fn storage(&self, source_id: Uuid) -> ApiResult<Arc<dyn Storage>> {
        self.storages
            .read()
            .map_err(|_| ApiError::Internal("storage lock poisoned".into()))?
            .get(&source_id)
            .cloned()
            .ok_or_else(|| ApiError::Forbidden("This source is not connected to this Coffer instance (check COFFER_SOURCES).".into()))
    }

    pub fn set_storage(&self, source_id: Uuid, st: Arc<dyn Storage>) {
        if let Ok(mut m) = self.storages.write() {
            m.insert(source_id, st);
        }
    }

    pub fn demo_email(&self) -> Option<String> {
        self.demo_email.read().ok().and_then(|g| g.clone())
    }

    /// Token bucket: 60 requests per minute per agent token. Returns Err(seconds to wait) when empty.
    pub fn take_agent_token(&self, agent: Uuid) -> Result<(), u64> {
        let mut m = match self.agent_buckets.lock() {
            Ok(m) => m,
            Err(_) => return Err(60), // fail closed
        };
        let now = Instant::now();
        let e = m.entry(agent).or_insert((AGENT_RATE_PER_MIN, now));
        let refill = now.duration_since(e.1).as_secs_f64() * AGENT_RATE_PER_MIN / 60.0;
        e.0 = (e.0 + refill).min(AGENT_RATE_PER_MIN);
        e.1 = now;
        if e.0 >= 1.0 {
            e.0 -= 1.0;
            Ok(())
        } else {
            Err(((1.0 - e.0) * 60.0 / AGENT_RATE_PER_MIN).ceil().max(1.0) as u64)
        }
    }
}
