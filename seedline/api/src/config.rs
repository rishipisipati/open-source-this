//! Runtime configuration from environment variables (see `.env.example`).

use std::env;

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub bind_addr: String,
    /// Origin the browser app is served from, e.g. `http://localhost:8080`.
    pub public_origin: String,
    /// Origins accepted by the CSRF check and CORS (defaults to `public_origin`).
    pub allowed_origins: Vec<String>,
    pub cookie_secure: bool,
    /// 0 = use the socket peer address; N > 0 = trust N reverse proxies' X-Forwarded-For entries.
    pub trusted_proxy_hops: usize,
    /// Optional pepper mixed into the SHA-256 session-token hash.
    pub session_secret: Option<String>,
    pub seed_demo: bool,
    pub seed_scale: u32,
    pub sim_seed: i64,
    pub admin_email: Option<String>,
    pub admin_password: Option<String>,
    pub admin_display_name: String,
}

pub const MIN_PASSWORD_LEN: usize = 12;
pub const DEMO_EMAIL: &str = "demo@seedline.dev";
pub const DEMO_PASSWORD: &str = "seedline-demo";

fn var(name: &str) -> Option<String> {
    env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn flag(name: &str) -> bool {
    var(name).is_some_and(|v| matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"))
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let database_url = var("DATABASE_URL").ok_or("DATABASE_URL is required")?;
        let public_origin = var("PUBLIC_ORIGIN").unwrap_or_else(|| "http://localhost:8080".into());
        let allowed_origins = var("SEEDLINE_ALLOWED_ORIGINS")
            .map(|v| v.split(',').map(|s| s.trim().trim_end_matches('/').to_string()).filter(|s| !s.is_empty()).collect())
            .unwrap_or_else(|| vec![public_origin.trim_end_matches('/').to_string()]);
        let cookie_secure = match var("SEEDLINE_COOKIE_SECURE") {
            Some(_) => flag("SEEDLINE_COOKIE_SECURE"),
            None => public_origin.starts_with("https://"),
        };
        let trusted_proxy_hops = match var("SEEDLINE_TRUSTED_PROXY_HOPS") {
            Some(v) => v.parse::<usize>().map_err(|_| "SEEDLINE_TRUSTED_PROXY_HOPS must be a non-negative integer")?,
            None => 0,
        };
        let seed_scale = match var("SEED_SCALE") {
            Some(v) => v.parse::<u32>().ok().filter(|n| (1..=20).contains(n)).ok_or("SEED_SCALE must be 1..=20")?,
            None => 1,
        };
        let sim_seed = match var("SEEDLINE_SIM_SEED") {
            Some(v) => v.parse::<i64>().map_err(|_| "SEEDLINE_SIM_SEED must be an integer")?,
            None => 20_261_201,
        };
        let seed_demo = flag("SEED_DEMO");
        let mut admin_email = var("SEED_ADMIN_EMAIL").map(|e| e.to_lowercase());
        let mut admin_password = var("SEED_ADMIN_PASSWORD");
        if seed_demo && admin_email.is_none() && admin_password.is_none() {
            admin_email = Some(DEMO_EMAIL.into());
            admin_password = Some(DEMO_PASSWORD.into());
        }
        if let Some(p) = &admin_password {
            if p.chars().count() < MIN_PASSWORD_LEN {
                return Err(format!("SEED_ADMIN_PASSWORD must be at least {MIN_PASSWORD_LEN} characters"));
            }
        }
        Ok(Self {
            database_url,
            bind_addr: var("BIND_ADDR").unwrap_or_else(|| "0.0.0.0:8080".into()),
            public_origin,
            allowed_origins,
            cookie_secure,
            trusted_proxy_hops,
            session_secret: var("SESSION_SECRET"),
            seed_demo,
            seed_scale,
            sim_seed,
            admin_email,
            admin_password,
            admin_display_name: var("SEED_ADMIN_NAME").unwrap_or_else(|| "Demo Admin".into()),
        })
    }

    /// Config for tests: same-origin `http://localhost:8080`, no seeding.
    pub fn for_tests(database_url: &str) -> Self {
        Self {
            database_url: database_url.into(),
            bind_addr: "127.0.0.1:0".into(),
            public_origin: "http://localhost:8080".into(),
            allowed_origins: vec!["http://localhost:8080".into()],
            cookie_secure: false,
            trusted_proxy_hops: 0,
            session_secret: None,
            seed_demo: false,
            seed_scale: 1,
            sim_seed: 7,
            admin_email: None,
            admin_password: None,
            admin_display_name: "Demo Admin".into(),
        }
    }
}
