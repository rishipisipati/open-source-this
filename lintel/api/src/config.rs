//! Environment configuration.

use std::env;

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    /// e.g. `http://localhost:8080` (no trailing slash). Issuer = `{public_url}/oidc`.
    pub public_url: String,
    /// Origin (scheme://host[:port]) derived from `public_url`; required on unsafe /api/v1 requests.
    pub public_origin: String,
    /// Extra allowed origin for local frontend development (also gets CORS).
    pub dev_origin: Option<String>,
    pub secret_key: String,
    pub bind: String,
    pub cookie_secure: bool,
    /// Number of reverse proxies in front of the api that append to X-Forwarded-For. 0 = use the socket peer.
    pub trusted_proxy_hops: usize,
    pub country_header: Option<String>,
    pub risk_header: Option<String>,
    pub seed: bool,
    pub seed_admin_password: String,
}

pub const DEFAULT_SEED_ADMIN_PASSWORD: &str = "lintel-demo-admin";

fn flag(name: &str, default: bool) -> bool {
    match env::var(name) {
        Ok(v) => matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"),
        Err(_) => default,
    }
}

fn opt(name: &str) -> Option<String> {
    env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// `scheme://host[:port]` of a URL, lower-cased.
pub fn origin_of(url: &str) -> String {
    let url = url.trim().trim_end_matches('/');
    match url.find("://") {
        Some(i) => {
            let rest = &url[i + 3..];
            let host_end = rest.find('/').unwrap_or(rest.len());
            format!("{}://{}", &url[..i], &rest[..host_end]).to_ascii_lowercase()
        }
        None => url.to_ascii_lowercase(),
    }
}

impl Config {
    pub fn from_env() -> Result<Config, String> {
        let database_url = opt("DATABASE_URL").ok_or("DATABASE_URL is required")?;
        let secret_key = opt("LINTEL_SECRET_KEY").ok_or("LINTEL_SECRET_KEY is required (32+ random characters)")?;
        if secret_key.len() < 32 {
            return Err("LINTEL_SECRET_KEY must be at least 32 characters".into());
        }
        let public_url = opt("LINTEL_PUBLIC_URL").unwrap_or_else(|| "http://localhost:8080".into());
        let public_url = public_url.trim_end_matches('/').to_string();
        let trusted_proxy_hops = match opt("LINTEL_TRUSTED_PROXY_HOPS") {
            Some(v) => v.parse::<usize>().map_err(|_| "LINTEL_TRUSTED_PROXY_HOPS must be a non-negative integer")?,
            None => 0,
        };
        let seed_admin_password = opt("LINTEL_SEED_ADMIN_PASSWORD").unwrap_or_else(|| DEFAULT_SEED_ADMIN_PASSWORD.into());
        if seed_admin_password.chars().count() < crate::auth::MIN_PASSWORD_LEN {
            return Err(format!("LINTEL_SEED_ADMIN_PASSWORD must be at least {} characters", crate::auth::MIN_PASSWORD_LEN));
        }
        Ok(Config {
            database_url,
            public_origin: origin_of(&public_url),
            public_url,
            dev_origin: opt("LINTEL_DEV_ORIGIN").map(|o| origin_of(&o)),
            secret_key,
            bind: opt("LINTEL_BIND").unwrap_or_else(|| "0.0.0.0:8080".into()),
            cookie_secure: flag("LINTEL_COOKIE_SECURE", true),
            trusted_proxy_hops,
            country_header: opt("LINTEL_COUNTRY_HEADER").map(|h| h.to_ascii_lowercase()),
            risk_header: opt("LINTEL_RISK_HEADER").map(|h| h.to_ascii_lowercase()),
            seed: flag("LINTEL_SEED", false),
            seed_admin_password,
        })
    }

    /// Configuration for tests.
    pub fn for_tests(database_url: &str) -> Config {
        Config {
            database_url: database_url.into(),
            public_url: "http://localhost:8080".into(),
            public_origin: "http://localhost:8080".into(),
            dev_origin: None,
            secret_key: "test-secret-key-0123456789abcdef-0123456789".into(),
            bind: "127.0.0.1:0".into(),
            cookie_secure: false,
            trusted_proxy_hops: 0,
            country_header: Some("x-test-country".into()),
            risk_header: Some("x-test-risk".into()),
            seed: false,
            seed_admin_password: DEFAULT_SEED_ADMIN_PASSWORD.into(),
        }
    }

    pub fn issuer(&self) -> String {
        format!("{}/oidc", self.public_url)
    }
}
