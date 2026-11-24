//! Process configuration from environment variables (see `.env.example`).

use chrono::{DateTime, Utc};
use std::net::SocketAddr;

/// Minimum password length, enforced on every path that sets a password (incl. the seed).
pub const MIN_PASSWORD_LEN: usize = 12;
/// Maximum accepted password length (bounds hashing cost).
pub const MAX_PASSWORD_LEN: usize = 256;

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub bind: SocketAddr,
    /// Allowed `Origin` values for unsafe methods (CSRF) and CORS. First one is canonical.
    pub app_origins: Vec<String>,
    pub cookie_secure: bool,
    /// Number of trusted reverse-proxy hops in front of the API (0 = use the socket peer IP).
    pub trusted_proxy_hops: usize,
    pub seed_demo: bool,
    pub sim_seed: i64,
    pub sim_start: DateTime<Utc>,
    pub demo_admin_email: Option<String>,
    pub demo_admin_password: Option<String>,
    pub demo_admin_name: String,
    pub log_json: bool,
    pub db_max_connections: u32,
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("missing required environment variable {0}")]
    Missing(&'static str),
    #[error("invalid value for {0}: {1}")]
    Invalid(&'static str, String),
}

fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn flag(name: &'static str, default: bool) -> Result<bool, ConfigError> {
    match var(name).as_deref() {
        None => Ok(default),
        Some("1" | "true" | "TRUE" | "yes") => Ok(true),
        Some("0" | "false" | "FALSE" | "no") => Ok(false),
        Some(v) => Err(ConfigError::Invalid(name, v.to_string())),
    }
}

/// Default sim start: a fixed instant so the demo is fully deterministic.
pub const DEFAULT_SIM_START: &str = "2026-11-23T06:00:00Z";

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        let database_url = var("DATABASE_URL").ok_or(ConfigError::Missing("DATABASE_URL"))?;
        let bind = var("ULLAGE_BIND")
            .unwrap_or_else(|| "0.0.0.0:8080".into())
            .parse()
            .map_err(|e| ConfigError::Invalid("ULLAGE_BIND", format!("{e}")))?;
        let app_origins: Vec<String> = var("APP_ORIGIN")
            .unwrap_or_else(|| "http://localhost:8080".into())
            .split(',')
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if app_origins.iter().any(|o| !(o.starts_with("http://") || o.starts_with("https://"))) {
            return Err(ConfigError::Invalid("APP_ORIGIN", "must be http(s)://host[:port]".into()));
        }
        let trusted_proxy_hops = match var("ULLAGE_TRUSTED_PROXY_HOPS") {
            None => 0,
            Some(v) => v.parse().map_err(|_| ConfigError::Invalid("ULLAGE_TRUSTED_PROXY_HOPS", v))?,
        };
        let sim_seed = match var("SIM_SEED") {
            None => 42,
            Some(v) => v.parse().map_err(|_| ConfigError::Invalid("SIM_SEED", v))?,
        };
        let start_s = var("SIM_START").unwrap_or_else(|| DEFAULT_SIM_START.into());
        let sim_start = DateTime::parse_from_rfc3339(&start_s)
            .map_err(|_| ConfigError::Invalid("SIM_START", start_s.clone()))?
            .with_timezone(&Utc);
        if sim_start.timestamp() % 3600 != 0 {
            return Err(ConfigError::Invalid("SIM_START", "must be on a whole hour".into()));
        }
        let demo_admin_password = var("DEMO_ADMIN_PASSWORD");
        if let Some(p) = &demo_admin_password {
            if p.chars().count() < MIN_PASSWORD_LEN || p.len() > MAX_PASSWORD_LEN {
                return Err(ConfigError::Invalid(
                    "DEMO_ADMIN_PASSWORD",
                    format!("must be {MIN_PASSWORD_LEN}..{MAX_PASSWORD_LEN} characters"),
                ));
            }
        }
        let db_max_connections = match var("DB_MAX_CONNECTIONS") {
            None => 10,
            Some(v) => v.parse().map_err(|_| ConfigError::Invalid("DB_MAX_CONNECTIONS", v))?,
        };
        Ok(Config {
            database_url,
            bind,
            app_origins,
            cookie_secure: flag("COOKIE_SECURE", true)?,
            trusted_proxy_hops,
            seed_demo: flag("SEED_DEMO", false)?,
            sim_seed,
            sim_start,
            demo_admin_email: var("DEMO_ADMIN_EMAIL").map(|e| e.to_lowercase()),
            demo_admin_password,
            demo_admin_name: var("DEMO_ADMIN_NAME").unwrap_or_else(|| "Demo Admin".into()),
            log_json: var("LOG_FORMAT").as_deref() == Some("json"),
            db_max_connections,
        })
    }

    /// Config for tests: everything explicit, no environment.
    pub fn for_tests(database_url: &str) -> Self {
        Config {
            database_url: database_url.into(),
            bind: SocketAddr::from(([127, 0, 0, 1], 0)),
            app_origins: vec!["http://localhost:8080".into()],
            cookie_secure: false,
            trusted_proxy_hops: 0,
            seed_demo: true,
            sim_seed: 42,
            sim_start: DateTime::parse_from_rfc3339(DEFAULT_SIM_START)
                .map(|d| d.with_timezone(&Utc))
                .unwrap_or_default(),
            demo_admin_email: Some("admin@ullage.dev".into()),
            demo_admin_password: Some("ullage-demo-2026".into()),
            demo_admin_name: "Demo Admin".into(),
            log_json: false,
            db_max_connections: 5,
        }
    }
}
