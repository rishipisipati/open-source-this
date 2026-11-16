//! Runtime configuration, read once from the environment at start-up.

use std::net::SocketAddr;

/// Minimum length for any password Muster sets (seeded admin, future user flows).
pub const MIN_PASSWORD_LEN: usize = 12;

#[derive(Clone)]
pub struct Config {
    pub database_url: String,
    pub bind: SocketAddr,
    /// Exact `Origin` value accepted on state-changing cookie requests, e.g. `https://muster.example.com`.
    pub public_origin: String,
    pub cookie_secure: bool,
    /// Number of reverse proxies in front of the API that append to `X-Forwarded-For`.
    /// 0 (default) = use the TCP peer address and ignore the header entirely.
    pub trusted_proxy_hops: usize,
    pub simulator: bool,
    pub tick_seconds: u64,
    pub checkin_seconds: u64,
    pub seed: bool,
    pub seed_backfill_hours: u32,
    pub admin_email: String,
    pub admin_password: Option<String>,
    /// Optional fixed agent token for the first seeded device, so the agent protocol can be
    /// exercised with curl. Stored hashed like every other token.
    pub demo_agent_token: Option<String>,
}

fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn flag(name: &str, default: bool) -> Result<bool, String> {
    match var(name).as_deref().map(str::to_ascii_lowercase).as_deref() {
        None => Ok(default),
        Some("1" | "true" | "on" | "yes") => Ok(true),
        Some("0" | "false" | "off" | "no") => Ok(false),
        Some(other) => Err(format!("{name}: expected on/off/true/false, got {other:?}")),
    }
}

fn num<T: std::str::FromStr>(name: &str, default: T) -> Result<T, String> {
    match var(name) {
        None => Ok(default),
        Some(v) => v.parse().map_err(|_| format!("{name}: not a valid number: {v:?}")),
    }
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let database_url = var("DATABASE_URL").ok_or("DATABASE_URL is required")?;
        let bind = var("MUSTER_BIND")
            .unwrap_or_else(|| "0.0.0.0:8080".into())
            .parse()
            .map_err(|_| "MUSTER_BIND must be host:port".to_string())?;
        let public_origin = var("MUSTER_PUBLIC_ORIGIN")
            .unwrap_or_else(|| "http://localhost:8080".into())
            .trim_end_matches('/')
            .to_string();
        let tick_seconds = num("MUSTER_TICK_SECONDS", 2u64)?.clamp(1, 60);
        let checkin_seconds = num("MUSTER_CHECKIN_SECONDS", 30u64)?.clamp(5, 600);
        let admin_password = var("MUSTER_ADMIN_PASSWORD");
        let seed = flag("MUSTER_SEED", false)?;
        if let Some(pw) = &admin_password {
            if pw.chars().count() < MIN_PASSWORD_LEN {
                return Err(format!("MUSTER_ADMIN_PASSWORD must be at least {MIN_PASSWORD_LEN} characters"));
            }
        }
        Ok(Self {
            database_url,
            bind,
            public_origin,
            cookie_secure: flag("MUSTER_COOKIE_SECURE", true)?,
            trusted_proxy_hops: num("MUSTER_TRUSTED_PROXY_HOPS", 0usize)?.min(10),
            simulator: flag("MUSTER_SIMULATOR", false)?,
            tick_seconds,
            checkin_seconds,
            seed,
            seed_backfill_hours: num("MUSTER_SEED_BACKFILL_HOURS", 24u32)?.min(24),
            admin_email: var("MUSTER_ADMIN_EMAIL").unwrap_or_else(|| "admin@muster.local".into()),
            admin_password,
            demo_agent_token: var("MUSTER_DEMO_AGENT_TOKEN"),
        })
    }

    /// Configuration used by integration tests (no simulator, short backfill).
    pub fn for_tests(database_url: &str) -> Self {
        Self {
            database_url: database_url.to_string(),
            bind: SocketAddr::from(([127, 0, 0, 1], 0)),
            public_origin: "http://localhost:5173".into(),
            cookie_secure: false,
            trusted_proxy_hops: 0,
            simulator: false,
            tick_seconds: 2,
            checkin_seconds: 30,
            seed: true,
            seed_backfill_hours: 1,
            admin_email: "admin@muster.local".into(),
            admin_password: Some("Muster-Demo-2026!".into()),
            demo_agent_token: Some("test-agent-token-0123456789abcdef".into()),
        }
    }

    /// Offline after this many seconds without a check-in (3 missed intervals).
    pub fn offline_after_seconds(&self) -> i64 {
        (self.checkin_seconds * 3) as i64
    }
}
