//! Runtime configuration from environment variables (see `.env.example`).

use std::net::SocketAddr;
use std::path::PathBuf;

/// Minimum length for any password Heisen stores (seeded admin, `heisen user add`).
pub const MIN_PASSWORD_LEN: usize = 10;
/// Longest password accepted anywhere (bounds argon2 work per request).
pub const MAX_PASSWORD_LEN: usize = 256;

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub bind: SocketAddr,
    /// Drop the `Secure` cookie attribute (plain-http localhost only).
    pub insecure_cookies: bool,
    /// Extra origins allowed for cookie-authenticated mutations (CSRF check) and CORS,
    /// e.g. a Vite dev server. Same-host requests are always allowed.
    pub allowed_origins: Vec<String>,
    /// Number of reverse proxies in front of the API whose `X-Forwarded-For` entries are
    /// trusted. 0 = use the socket peer address.
    pub trusted_proxy_hops: usize,
    /// Seed the demo project on start when the database has no projects.
    pub seed: bool,
    pub admin_email: String,
    pub admin_password: Option<String>,
    /// Optional fixed ingest token for the seeded project (demo curl snippets).
    pub seed_ingest_token: Option<String>,
    /// Directory with the built SPA to serve for non-API paths.
    pub static_dir: Option<PathBuf>,
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("{0} is required")]
    Missing(&'static str),
    #[error("{name} is invalid: {reason}")]
    Invalid { name: &'static str, reason: String },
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

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        let database_url = var("DATABASE_URL").ok_or(ConfigError::Missing("DATABASE_URL"))?;
        let bind = var("HEISEN_BIND")
            .unwrap_or_else(|| "0.0.0.0:8080".to_string())
            .parse()
            .map_err(|e: std::net::AddrParseError| ConfigError::Invalid {
                name: "HEISEN_BIND",
                reason: e.to_string(),
            })?;
        let trusted_proxy_hops = match var("TRUSTED_PROXY_HOPS") {
            None => 0,
            Some(v) => v.parse().map_err(|_| ConfigError::Invalid {
                name: "TRUSTED_PROXY_HOPS",
                reason: "expected a small non-negative integer".to_string(),
            })?,
        };
        let seed = flag("HEISEN_SEED");
        let admin_password =
            var("HEISEN_ADMIN_PASSWORD").or_else(|| seed.then(|| "heisen-demo".to_string()));
        if let Some(pw) = &admin_password {
            validate_password(pw).map_err(|reason| ConfigError::Invalid {
                name: "HEISEN_ADMIN_PASSWORD",
                reason,
            })?;
        }
        let seed_ingest_token = var("HEISEN_SEED_INGEST_TOKEN");
        if let Some(t) = &seed_ingest_token {
            if !crate::auth::is_ingest_token(t) {
                return Err(ConfigError::Invalid {
                    name: "HEISEN_SEED_INGEST_TOKEN",
                    reason: "expected hsn_ followed by 32 base62 characters".to_string(),
                });
            }
        }
        Ok(Self {
            database_url,
            bind,
            insecure_cookies: flag("HEISEN_INSECURE_COOKIES"),
            allowed_origins: var("HEISEN_ALLOWED_ORIGINS")
                .map(|v| {
                    v.split(',')
                        .map(|o| o.trim().trim_end_matches('/').to_string())
                        .filter(|o| !o.is_empty())
                        .collect()
                })
                .unwrap_or_default(),
            trusted_proxy_hops,
            seed,
            admin_email: var("HEISEN_ADMIN_EMAIL")
                .unwrap_or_else(|| "admin@heisen.local".to_string()),
            admin_password,
            seed_ingest_token,
            static_dir: var("HEISEN_STATIC_DIR").map(PathBuf::from),
        })
    }

    /// Config for tests: no seed, insecure cookies, socket IPs.
    pub fn for_tests(database_url: &str) -> Self {
        Self {
            database_url: database_url.to_string(),
            bind: SocketAddr::from(([127, 0, 0, 1], 0)),
            insecure_cookies: true,
            allowed_origins: vec!["http://localhost:5173".to_string()],
            trusted_proxy_hops: 0,
            seed: false,
            admin_email: "admin@heisen.local".to_string(),
            admin_password: None,
            seed_ingest_token: None,
            static_dir: None,
        }
    }
}

/// The one password rule, applied on every path that stores a password.
pub fn validate_password(password: &str) -> Result<(), String> {
    let chars = password.chars().count();
    if chars < MIN_PASSWORD_LEN {
        return Err(format!(
            "password must be at least {MIN_PASSWORD_LEN} characters"
        ));
    }
    if password.len() > MAX_PASSWORD_LEN {
        return Err(format!("password must be at most {MAX_PASSWORD_LEN} bytes"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_rule() {
        assert!(validate_password("heisen-demo").is_ok());
        assert!(validate_password("short").is_err());
        assert!(validate_password(&"x".repeat(MAX_PASSWORD_LEN + 1)).is_err());
    }
}
