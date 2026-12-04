//! Runtime configuration from environment variables (see .env.example).

use std::env;

/// Minimum length for every password the API sets (env bootstrap and seed included).
pub const MIN_PASSWORD_LEN: usize = 12;
pub const MAX_PASSWORD_LEN: usize = 256;

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub bind: String,
    /// Origins accepted on unsafe methods (CSRF) and by CORS. The public origin comes first.
    pub allowed_origins: Vec<String>,
    pub cookie_secure: bool,
    /// 0 = use the socket peer address; N > 0 = the client is the N-th address from the right in X-Forwarded-For.
    pub trusted_proxy_hops: usize,
    pub seed_demo: bool,
    pub admin_email: String,
    pub admin_password: Option<String>,
    pub program_name: String,
    pub db_max_connections: u32,
}

fn var(name: &str) -> Option<String> {
    env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn flag(name: &str, default: bool) -> Result<bool, String> {
    match var(name).as_deref() {
        None => Ok(default),
        Some("1" | "true" | "TRUE" | "yes") => Ok(true),
        Some("0" | "false" | "FALSE" | "no") => Ok(false),
        Some(other) => Err(format!("{name}: expected true/false, got {other:?}")),
    }
}

pub fn check_password_policy(pw: &str) -> Result<(), String> {
    let n = pw.chars().count();
    if n < MIN_PASSWORD_LEN {
        return Err(format!("password must be at least {MIN_PASSWORD_LEN} characters"));
    }
    if n > MAX_PASSWORD_LEN {
        return Err(format!("password must be at most {MAX_PASSWORD_LEN} characters"));
    }
    Ok(())
}

impl Config {
    pub fn from_env() -> Result<Config, String> {
        let database_url = var("DATABASE_URL").ok_or("DATABASE_URL is required")?;
        let public_origin = var("PLUMBLINE_PUBLIC_ORIGIN").unwrap_or_else(|| "http://localhost:8080".to_string());
        let mut allowed_origins = vec![public_origin.trim_end_matches('/').to_string()];
        if let Some(extra) = var("PLUMBLINE_ALLOWED_ORIGINS") {
            for o in extra.split(',').map(|s| s.trim().trim_end_matches('/')).filter(|s| !s.is_empty()) {
                if !allowed_origins.iter().any(|x| x == o) {
                    allowed_origins.push(o.to_string());
                }
            }
        }
        let trusted_proxy_hops = match var("PLUMBLINE_TRUSTED_PROXY_HOPS") {
            None => 0,
            Some(v) => v.parse::<usize>().map_err(|_| format!("PLUMBLINE_TRUSTED_PROXY_HOPS: not a number: {v:?}"))?,
        };
        let db_max_connections = match var("PLUMBLINE_DB_MAX_CONNECTIONS") {
            None => 20,
            Some(v) => v.parse::<u32>().map_err(|_| format!("PLUMBLINE_DB_MAX_CONNECTIONS: not a number: {v:?}"))?,
        };
        let admin_password = var("PLUMBLINE_ADMIN_PASSWORD");
        if let Some(pw) = &admin_password {
            check_password_policy(pw).map_err(|e| format!("PLUMBLINE_ADMIN_PASSWORD: {e}"))?;
        }
        let seed_demo = flag("SEED_DEMO", false)?;
        if seed_demo && admin_password.is_none() {
            return Err("SEED_DEMO=true requires PLUMBLINE_ADMIN_PASSWORD".to_string());
        }
        Ok(Config {
            database_url,
            bind: var("PLUMBLINE_BIND").unwrap_or_else(|| "0.0.0.0:8080".to_string()),
            allowed_origins,
            cookie_secure: flag("PLUMBLINE_COOKIE_SECURE", true)?,
            trusted_proxy_hops,
            seed_demo,
            admin_email: var("PLUMBLINE_ADMIN_EMAIL").unwrap_or_else(|| "admin@plumbline.dev".to_string()),
            admin_password,
            program_name: var("PLUMBLINE_PROGRAM_NAME").unwrap_or_else(|| "Certified Cloud Operations Associate".to_string()),
            db_max_connections,
        })
    }

    /// Configuration used by the integration tests.
    pub fn for_tests() -> Config {
        Config {
            database_url: String::new(),
            bind: "127.0.0.1:0".to_string(),
            allowed_origins: vec!["http://localhost:8080".to_string()],
            cookie_secure: false,
            trusted_proxy_hops: 0,
            seed_demo: true,
            admin_email: "admin@plumbline.dev".to_string(),
            admin_password: Some("plumbline-demo-2026".to_string()),
            program_name: "Certified Cloud Operations Associate".to_string(),
            db_max_connections: 5,
        }
    }

    pub fn public_origin(&self) -> &str {
        self.allowed_origins.first().map_or("", String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_policy() {
        assert!(check_password_policy("short").is_err());
        assert!(check_password_policy("long-enough-pass").is_ok());
        assert!(check_password_policy(&"x".repeat(300)).is_err());
    }
}
