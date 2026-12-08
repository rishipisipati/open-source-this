//! Configuration from environment variables (see .env.example at the repo root).

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Config {
    /// FOGLINE_BIND (`127.0.0.1` or `127.0.0.1:7340`) + FOGLINE_PORT.
    pub bind: SocketAddr,
    pub database_url: String,
    pub data_dir: PathBuf,
    /// FOGLINE_SECRET: 64 hex chars; else `$FOGLINE_DATA_DIR/secret.key`.
    pub secret_hex: Option<String>,
    pub match_timeout_s: i64,
    pub raw_keep_matches: i64,
    /// FOGLINE_SEED=1 (or FOGLINE_DEMO=1): demo user + 30 simulated matches on an empty DB.
    pub seed: bool,
    pub secure_cookie: bool,
    /// Number of trusted reverse proxies in front of the API (X-Forwarded-For hops).
    pub trusted_proxy_hops: usize,
    /// Base URL the game should POST to, e.g. `https://fogline.example.com` (cfg `uri`).
    pub public_url: Option<String>,
    /// Host written into the cfg `uri` when no public URL is set.
    pub public_host: Option<String>,
    /// Extra origins allowed for cookie requests (CORS and the CSRF Origin check).
    pub allowed_origins: Vec<String>,
    /// Bootstrap a real user on start (password minimum applies).
    pub user_email: Option<String>,
    pub user_password: Option<String>,
    /// Simulator wall time between packets at 1x (Dota sends every 0.5 s). Tests lower it.
    pub sim_packet_interval_ms: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("{0} is not valid: {1}")]
    Invalid(&'static str, String),
    #[error("DATABASE_URL is not set")]
    MissingDatabaseUrl,
}

fn var(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn flag(name: &str) -> bool {
    matches!(var(name).as_deref(), Some("1" | "true" | "yes"))
}

fn num<T: std::str::FromStr>(name: &'static str, default: T) -> Result<T, ConfigError> {
    match var(name) {
        None => Ok(default),
        Some(v) => v.parse().map_err(|_| ConfigError::Invalid(name, v)),
    }
}

impl Config {
    pub fn from_env() -> Result<Config, ConfigError> {
        let port: u16 = num("FOGLINE_PORT", 7340)?;
        let bind = match var("FOGLINE_BIND") {
            None => SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port),
            Some(v) => match v.parse::<SocketAddr>() {
                Ok(sa) => sa,
                Err(_) => SocketAddr::new(
                    v.parse::<IpAddr>()
                        .map_err(|_| ConfigError::Invalid("FOGLINE_BIND", v.clone()))?,
                    port,
                ),
            },
        };
        Ok(Config {
            bind,
            database_url: var("DATABASE_URL").ok_or(ConfigError::MissingDatabaseUrl)?,
            data_dir: PathBuf::from(var("FOGLINE_DATA_DIR").unwrap_or_else(|| "./data".into())),
            secret_hex: var("FOGLINE_SECRET"),
            match_timeout_s: num("FOGLINE_MATCH_TIMEOUT_S", 300)?,
            raw_keep_matches: num("FOGLINE_RAW_KEEP_MATCHES", 5)?,
            seed: flag("FOGLINE_SEED") || flag("FOGLINE_DEMO"),
            secure_cookie: flag("FOGLINE_SECURE_COOKIE"),
            trusted_proxy_hops: num("FOGLINE_TRUSTED_PROXY_HOPS", 0)?,
            public_url: var("FOGLINE_PUBLIC_URL").map(|u| u.trim_end_matches('/').to_string()),
            public_host: var("FOGLINE_PUBLIC_HOST"),
            allowed_origins: var("FOGLINE_ALLOWED_ORIGINS")
                .map(|v| {
                    v.split(',')
                        .map(|s| s.trim().trim_end_matches('/').to_string())
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default(),
            user_email: var("FOGLINE_USER_EMAIL"),
            user_password: std::env::var("FOGLINE_USER_PASSWORD")
                .ok()
                .filter(|p| !p.is_empty()),
            sim_packet_interval_ms: num("FOGLINE_SIM_PACKET_MS", 500)?,
        })
    }

    /// Defaults for tests (no environment).
    pub fn for_tests(database_url: &str) -> Config {
        Config {
            bind: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 7340),
            database_url: database_url.to_string(),
            data_dir: PathBuf::from("./data"),
            secret_hex: Some("00".repeat(32)),
            match_timeout_s: 300,
            raw_keep_matches: 5,
            seed: false,
            secure_cookie: false,
            trusted_proxy_hops: 0,
            public_url: None,
            public_host: None,
            allowed_origins: Vec::new(),
            user_email: None,
            user_password: None,
            sim_packet_interval_ms: 1,
        }
    }

    /// The URL the Dota client posts to (cfg `uri`) and its port.
    pub fn gsi_uri(&self) -> (String, u16) {
        if let Some(base) = &self.public_url {
            let port = base
                .rsplit_once(':')
                .and_then(|(_, p)| p.split('/').next().and_then(|p| p.parse::<u16>().ok()))
                .unwrap_or(if base.starts_with("https://") {
                    443
                } else {
                    80
                });
            return (format!("{base}/api/gsi"), port);
        }
        let host = self.public_host.clone().unwrap_or_else(|| {
            if self.bind.ip().is_unspecified() {
                "127.0.0.1".to_string()
            } else {
                self.bind.ip().to_string()
            }
        });
        (
            format!("http://{host}:{}/api/gsi", self.bind.port()),
            self.bind.port(),
        )
    }
}
