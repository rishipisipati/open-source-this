//! Shared application state handed to every handler, the ticker and the simulator.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use sqlx::PgPool;
use uuid::Uuid;

use crate::auth::LoginLimiter;
use crate::config::Config;
use crate::events::Events;
use crate::monitors::MonitorCache;

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub config: Arc<Config>,
    pub events: Arc<Events>,
    pub monitors: Arc<MonitorCache>,
    pub limiter: Arc<LoginLimiter>,
    /// Devices the simulator should check in on its next tick (new jobs were queued for them).
    pub nudge: Arc<Mutex<HashSet<Uuid>>>,
    /// Argon2 hash verified for unknown emails so both login paths cost the same.
    pub dummy_hash: Arc<String>,
}

impl AppState {
    pub async fn new(db: PgPool, config: Config) -> Result<Self, String> {
        let monitors = MonitorCache::default();
        monitors.reload(&db).await.map_err(|e| format!("loading monitors: {e:?}"))?;
        let dummy_hash = crate::auth::hash_password_unchecked("muster-dummy-password-for-timing")
            .map_err(|e| format!("hashing dummy password: {e:?}"))?;
        Ok(Self {
            db,
            config: Arc::new(config),
            events: Arc::new(Events::new()),
            monitors: Arc::new(monitors),
            limiter: Arc::new(LoginLimiter::default()),
            nudge: Arc::new(Mutex::new(HashSet::new())),
            dummy_hash: Arc::new(dummy_hash),
        })
    }

    pub fn nudge_devices(&self, ids: &[Uuid]) {
        let mut set = self.nudge.lock().unwrap_or_else(|p| p.into_inner());
        set.extend(ids.iter().copied());
    }

    pub fn take_nudges(&self) -> HashSet<Uuid> {
        let mut set = self.nudge.lock().unwrap_or_else(|p| p.into_inner());
        std::mem::take(&mut *set)
    }
}
