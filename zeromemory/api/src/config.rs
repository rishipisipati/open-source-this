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
    pub log_json: bool,
    pub db_max_connections: u32,
    /// Engine mode at boot (`ZEROMEMORY_ENGINE_MODE`, default sim); switchable at runtime (RAM only).
    pub engine_mode: EngineMode,
    pub ollama_url: String,
    pub voice_engine_url: String,
    /// Send Ollama `keep_alive: 0` at wipe so the KV cache is freed (default true).
    pub wipe_unloads_model: bool,
    /// Voice cloning (POST /api/voices). Off by default: the default voice engine (Pocket TTS)
    /// runs the catalog voices only (`ZEROMEMORY_VOICE_CLONING=true` re-enables the endpoint).
    pub voice_cloning: bool,
    /// Global cap on concurrent calls (503 at-capacity).
    pub max_calls: usize,
    /// Context window cap in tokens (also Ollama `num_ctx`).
    pub context_tokens: usize,
    pub idle_ms: u64,
    pub max_call_ms: u64,
    /// Wait for the client's `start` message (close 1008 after).
    pub start_timeout_ms: u64,
    /// Re-check the session of an open call this often.
    pub session_check_ms: u64,
    pub stt_partials: bool,
    /// Realistic sim latencies (false in tests).
    pub sim_delays: bool,
    /// Model written into the seeded demo personas.
    pub default_model: String,
}

/// Engine family used for new calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EngineMode {
    Local,
    Sim,
}

impl EngineMode {
    pub fn as_str(self) -> &'static str {
        match self {
            EngineMode::Local => "local",
            EngineMode::Sim => "sim",
        }
    }
}

impl std::str::FromStr for EngineMode {
    type Err = ();
    fn from_str(s: &str) -> Result<Self, ()> {
        match s {
            "local" => Ok(EngineMode::Local),
            "sim" => Ok(EngineMode::Sim),
            _ => Err(()),
        }
    }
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

fn url_var(name: &'static str, default: &str) -> Result<String, ConfigError> {
    let v = var(name).unwrap_or_else(|| default.to_string());
    if !(v.starts_with("http://") || v.starts_with("https://")) {
        return Err(ConfigError::Invalid(name, "must be http(s)://host[:port]".into()));
    }
    Ok(v.trim_end_matches('/').to_string())
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        let database_url = var("DATABASE_URL").ok_or(ConfigError::Missing("DATABASE_URL"))?;
        let bind = parsed("ZEROMEMORY_BIND", SocketAddr::from(([0, 0, 0, 0], 8080)))?;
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
        let seed_demo = match var("ZEROMEMORY_SEED_DEMO") {
            Some(_) => flag("ZEROMEMORY_SEED_DEMO", false)?,
            None => flag("SEED_DEMO", false)?,
        };
        let max_calls: usize = parsed("ZEROMEMORY_MAX_CALLS", 2)?;
        if max_calls == 0 {
            return Err(ConfigError::Invalid("ZEROMEMORY_MAX_CALLS", "must be >= 1".into()));
        }
        let context_tokens: usize = parsed("ZEROMEMORY_CONTEXT_TOKENS", 4096)?;
        if !(512..=131_072).contains(&context_tokens) {
            return Err(ConfigError::Invalid("ZEROMEMORY_CONTEXT_TOKENS", "must be 512..131072".into()));
        }
        Ok(Config {
            database_url,
            bind,
            app_origins,
            cookie_secure: flag("COOKIE_SECURE", true)?,
            trusted_proxy_hops: parsed("ZEROMEMORY_TRUSTED_PROXY_HOPS", 0)?,
            seed_demo,
            demo_admin_email: var("DEMO_ADMIN_EMAIL").map(|e| e.to_lowercase()),
            demo_admin_password,
            demo_admin_name: var("DEMO_ADMIN_NAME").unwrap_or_else(|| "Demo Admin".into()),
            log_json: var("LOG_FORMAT").as_deref() == Some("json"),
            db_max_connections: parsed("DB_MAX_CONNECTIONS", 10)?,
            engine_mode: parsed("ZEROMEMORY_ENGINE_MODE", EngineMode::Sim)?,
            ollama_url: url_var("ZEROMEMORY_OLLAMA_URL", "http://localhost:11434")?,
            voice_engine_url: url_var("ZEROMEMORY_VOICE_ENGINE_URL", "http://localhost:8000")?,
            wipe_unloads_model: flag("ZEROMEMORY_WIPE_UNLOADS_MODEL", true)?,
            voice_cloning: flag("ZEROMEMORY_VOICE_CLONING", false)?,
            max_calls,
            context_tokens,
            idle_ms: parsed("ZEROMEMORY_IDLE_MS", 300_000)?,
            max_call_ms: parsed("ZEROMEMORY_MAX_CALL_MS", 3_600_000)?,
            start_timeout_ms: 10_000,
            session_check_ms: 60_000,
            stt_partials: flag("ZEROMEMORY_STT_PARTIALS", false)?,
            sim_delays: flag("ZEROMEMORY_SIM_DELAYS", true)?,
            default_model: var("ZEROMEMORY_DEFAULT_MODEL").unwrap_or_else(|| "llama3.2:3b".into()),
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
            demo_admin_email: Some("admin@zeromemory.dev".into()),
            demo_admin_password: Some("zeromemory-demo-2026".into()),
            demo_admin_name: "Demo Admin".into(),
            log_json: false,
            db_max_connections: 5,
            engine_mode: EngineMode::Sim,
            // Port 9 (discard) on loopback: connection refused at once, so probes fail fast.
            ollama_url: "http://127.0.0.1:9".into(),
            voice_engine_url: "http://127.0.0.1:9".into(),
            wipe_unloads_model: true,
            voice_cloning: true,
            max_calls: 2,
            context_tokens: 4096,
            idle_ms: 300_000,
            max_call_ms: 3_600_000,
            start_timeout_ms: 10_000,
            session_check_ms: 60_000,
            stt_partials: false,
            sim_delays: false,
            default_model: "llama3.2:3b".into(),
        }
    }
}
