//! Configuration from the environment.

use std::net::SocketAddr;

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub bind: SocketAddr,
    pub seed: bool,
    /// Exact origins (scheme://host[:port]) allowed for unsafe methods and CORS.
    pub allowed_origins: Vec<String>,
    pub cookie_secure: bool,
    /// Number of trusted reverse proxies in front of the API (X-Forwarded-For hops).
    pub trusted_proxy_hops: usize,
}

pub fn normalize_origin(s: &str) -> String {
    s.trim().trim_end_matches('/').to_ascii_lowercase()
}

fn truthy(v: &str) -> bool {
    matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on")
}

impl Config {
    pub fn from_env() -> Result<Config, String> {
        let get = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
        let database_url = get("DATABASE_URL").ok_or("DATABASE_URL is required")?;
        let bind = get("CAIRN_BIND")
            .unwrap_or_else(|| "0.0.0.0:8080".into())
            .parse()
            .map_err(|e| format!("CAIRN_BIND: {e}"))?;
        let seed = get("CAIRN_SEED").map(|v| truthy(&v)).unwrap_or(false);
        let mut allowed_origins: Vec<String> = get("CAIRN_ALLOWED_ORIGINS")
            .unwrap_or_else(|| "http://localhost:8080,http://localhost:5173".into())
            .split(',')
            .map(normalize_origin)
            .filter(|s| !s.is_empty())
            .collect();
        // ADR name, accepted as an alias.
        if let Some(o) = get("CAIRN_PUBLIC_ORIGIN") {
            allowed_origins.push(normalize_origin(&o));
        }
        let mut cookie_secure = get("CAIRN_COOKIE_SECURE").map(|v| truthy(&v)).unwrap_or(true);
        if get("CAIRN_INSECURE_COOKIES").map(|v| truthy(&v)).unwrap_or(false) {
            cookie_secure = false;
        }
        let trusted_proxy_hops = match get("CAIRN_TRUSTED_PROXY_HOPS") {
            Some(v) => v.trim().parse().map_err(|e| format!("CAIRN_TRUSTED_PROXY_HOPS: {e}"))?,
            None => 0,
        };
        Ok(Config { database_url, bind, seed, allowed_origins, cookie_secure, trusted_proxy_hops })
    }

    /// Config for tests.
    pub fn test() -> Config {
        Config {
            database_url: String::new(),
            bind: SocketAddr::from(([127, 0, 0, 1], 0)),
            seed: false,
            allowed_origins: vec!["http://localhost:8080".into()],
            cookie_secure: true,
            trusted_proxy_hops: 0,
        }
    }
}
