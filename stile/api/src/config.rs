//! Process configuration from environment variables (see `.env.example`).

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
    pub demo_admin_email: Option<String>,
    pub demo_admin_password: Option<String>,
    pub demo_admin_name: String,
    /// School days of simulated history the demo seed generates (1..=30).
    pub seed_history_days: u32,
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

fn parsed<T: std::str::FromStr>(name: &'static str, default: T) -> Result<T, ConfigError> {
    match var(name) {
        None => Ok(default),
        Some(v) => v.parse().map_err(|_| ConfigError::Invalid(name, v)),
    }
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        let database_url = var("DATABASE_URL").ok_or(ConfigError::Missing("DATABASE_URL"))?;
        let bind = parsed("STILE_BIND", SocketAddr::from(([0, 0, 0, 0], 8080)))?;
        let app_origins: Vec<String> = var("APP_ORIGIN")
            .unwrap_or_else(|| "http://localhost:8080".into())
            .split(',')
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if app_origins.iter().any(|o| !(o.starts_with("http://") || o.starts_with("https://"))) {
            return Err(ConfigError::Invalid("APP_ORIGIN", "must be http(s)://host[:port]".into()));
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
        Ok(Config {
            database_url,
            bind,
            app_origins,
            cookie_secure: flag("COOKIE_SECURE", true)?,
            trusted_proxy_hops: parsed("STILE_TRUSTED_PROXY_HOPS", 0)?,
            seed_demo: flag("SEED_DEMO", false)?,
            demo_admin_email: var("DEMO_ADMIN_EMAIL").map(|e| e.to_lowercase()),
            demo_admin_password,
            demo_admin_name: var("DEMO_ADMIN_NAME").unwrap_or_else(|| "Ms. Okafor".into()),
            seed_history_days: parsed::<u32>("SEED_HISTORY_DAYS", 10)?.clamp(1, 30),
            log_json: var("LOG_FORMAT").as_deref() == Some("json"),
            db_max_connections: parsed("DB_MAX_CONNECTIONS", 10)?,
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
            demo_admin_email: Some("admin@stile.dev".into()),
            demo_admin_password: Some("stile-demo-2026".into()),
            demo_admin_name: "Ms. Okafor".into(),
            seed_history_days: 3,
            log_json: false,
            db_max_connections: 5,
        }
    }
}
