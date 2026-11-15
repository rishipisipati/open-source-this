//! Configuration from the environment (see `.env.example`).

use std::env;

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub bind: String,
    /// Public origin of the web app, e.g. `https://cap.example.com`. Drives the CSRF Origin check
    /// and the cookie `Secure` flag.
    pub public_url: String,
    /// Extra origins accepted by the CSRF check (dev: the Vite server).
    pub extra_origins: Vec<String>,
    /// Origins allowed by CORS (empty = same-origin only, the default).
    pub cors_origins: Vec<String>,
    pub admin_username: Option<String>,
    pub admin_password_hash: Option<String>,
    pub admin_display_name: Option<String>,
    /// Load the demo companies at startup when the workspace has none.
    pub seed_demo: bool,
    pub login_per_minute: u32,
    pub status_per_minute: u32,
    pub log_json: bool,
    pub db_max_connections: u32,
    /// Number of reverse proxies in front of the API that append to `X-Forwarded-For`
    /// (`TRANCHE_TRUSTED_PROXY_HOPS`). 0 = ignore the header and use the socket peer address;
    /// N = use the N-th address from the right of `X-Forwarded-For` (compose/nginx: 1,
    /// CloudFront + ALB: 2).
    pub trusted_proxy_hops: usize,
}

fn list(v: &str) -> Vec<String> {
    v.split(',').map(|s| s.trim().trim_end_matches('/').to_string()).filter(|s| !s.is_empty()).collect()
}

fn flag(name: &str) -> bool {
    matches!(env::var(name).map(|v| v.to_ascii_lowercase()), Ok(v) if v == "1" || v == "true" || v == "yes")
}

fn non_empty(name: &str) -> Option<String> {
    env::var(name).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let database_url = non_empty("DATABASE_URL").ok_or("DATABASE_URL is not set")?;
        Ok(Config {
            database_url,
            bind: non_empty("TRANCHE_BIND").unwrap_or_else(|| "0.0.0.0:8080".into()),
            public_url: non_empty("TRANCHE_PUBLIC_URL").unwrap_or_else(|| "http://localhost:8080".into()).trim_end_matches('/').to_string(),
            extra_origins: non_empty("TRANCHE_EXTRA_ORIGINS").map(|v| list(&v)).unwrap_or_default(),
            cors_origins: non_empty("TRANCHE_CORS_ORIGINS").map(|v| list(&v)).unwrap_or_default(),
            admin_username: non_empty("TRANCHE_ADMIN_USERNAME"),
            admin_password_hash: non_empty("TRANCHE_ADMIN_PASSWORD_HASH"),
            admin_display_name: non_empty("TRANCHE_ADMIN_DISPLAY_NAME"),
            seed_demo: flag("TRANCHE_SEED_DEMO"),
            login_per_minute: non_empty("TRANCHE_LOGIN_PER_MINUTE").and_then(|v| v.parse().ok()).unwrap_or(5),
            status_per_minute: non_empty("TRANCHE_STATUS_PER_MINUTE").and_then(|v| v.parse().ok()).unwrap_or(120),
            log_json: non_empty("TRANCHE_LOG_FORMAT").map(|v| v == "json").unwrap_or(false),
            db_max_connections: non_empty("TRANCHE_DB_MAX_CONNECTIONS").and_then(|v| v.parse().ok()).unwrap_or(20),
            trusted_proxy_hops: match non_empty("TRANCHE_TRUSTED_PROXY_HOPS") {
                None => 0,
                Some(v) => v.parse::<usize>().ok().filter(|n| *n <= 10).ok_or("TRANCHE_TRUSTED_PROXY_HOPS must be a whole number from 0 to 10")?,
            },
        })
    }

    /// A config for tests.
    pub fn for_tests(database_url: &str) -> Self {
        Config {
            database_url: database_url.into(),
            bind: "127.0.0.1:0".into(),
            public_url: "http://localhost:8080".into(),
            extra_origins: vec![],
            cors_origins: vec![],
            admin_username: None,
            admin_password_hash: None,
            admin_display_name: None,
            seed_demo: false,
            login_per_minute: 5,
            status_per_minute: 120,
            log_json: false,
            db_max_connections: 5,
            trusted_proxy_hops: 0,
        }
    }

    pub fn origin_allowed(&self, origin: &str) -> bool {
        let o = origin.trim_end_matches('/');
        o == self.public_url || self.extra_origins.iter().any(|x| x == o)
    }

    pub fn secure_cookie(&self) -> bool {
        self.public_url.starts_with("https://")
    }

    pub fn instance_host(&self) -> String {
        let s = self.public_url.split("://").nth(1).unwrap_or(&self.public_url);
        s.split('/').next().unwrap_or(s).to_string()
    }
}
