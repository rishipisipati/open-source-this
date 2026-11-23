//! Process configuration from environment variables (documented in .env.example).

use std::net::SocketAddr;

use crate::types::SourceKind;

#[derive(Debug, Clone)]
pub struct SourceConfig {
    pub name: String,
    pub kind: SourceKind,
    /// Local directory path, or `s3://bucket/prefix`.
    pub root: String,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub bind: SocketAddr,
    /// Scheme + host (+ port) the browser uses, e.g. `http://localhost:8080`. CSRF compares `Origin` to it.
    pub public_origin: String,
    pub cookie_secure: bool,
    /// When > 0, the client IP for login rate limiting is the Nth address from the right of X-Forwarded-For.
    pub trusted_proxy_hops: usize,
    pub sources: Vec<SourceConfig>,
    pub seed: bool,
    pub seed_files: usize,
    /// Extra origin allowed by CORS (dev server only, e.g. http://localhost:5173). Unset = no CORS.
    pub dev_cors_origin: Option<String>,
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// Parses `COFFER_SOURCES`: `name=local:/path;Other=s3://bucket/prefix` (`;`-separated).
pub fn parse_sources(spec: &str) -> Result<Vec<SourceConfig>, String> {
    let mut out = Vec::new();
    for part in spec.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        let (name, target) = part
            .split_once('=')
            .ok_or_else(|| format!("COFFER_SOURCES entry `{part}` must look like name=local:/path or name=s3://bucket/prefix"))?;
        let name = name.trim();
        if name.is_empty() || name.len() > 120 || name.contains('/') {
            return Err(format!("COFFER_SOURCES: invalid source name `{name}`"));
        }
        let target = target.trim();
        let (kind, root) = if let Some(path) = target.strip_prefix("local:") {
            (SourceKind::Local, path.to_string())
        } else if target.starts_with("s3://") {
            (SourceKind::S3, target.to_string())
        } else {
            return Err(format!("COFFER_SOURCES: `{target}` must start with local: or s3://"));
        };
        if root.is_empty() {
            return Err(format!("COFFER_SOURCES: empty root for `{name}`"));
        }
        out.push(SourceConfig { name: name.to_string(), kind, root });
    }
    Ok(out)
}

impl Config {
    pub fn from_env() -> Result<Config, String> {
        let database_url = env("DATABASE_URL").ok_or("DATABASE_URL is required")?;
        let bind = env("COFFER_BIND")
            .unwrap_or_else(|| "0.0.0.0:8080".into())
            .parse()
            .map_err(|e| format!("COFFER_BIND: {e}"))?;
        let public_origin = env("COFFER_PUBLIC_ORIGIN")
            .or_else(|| env("PUBLIC_ORIGIN"))
            .unwrap_or_else(|| "http://localhost:8080".into())
            .trim_end_matches('/')
            .to_string();
        let cookie_secure = match env("COFFER_COOKIE_SECURE").as_deref() {
            Some("1") | Some("true") => true,
            Some("0") | Some("false") => false,
            _ => public_origin.starts_with("https://"),
        };
        let trusted_proxy_hops = env("COFFER_TRUSTED_PROXY_HOPS")
            .map(|v| v.parse::<usize>().map_err(|e| format!("COFFER_TRUSTED_PROXY_HOPS: {e}")))
            .transpose()?
            .unwrap_or(0);
        let sources = match env("COFFER_SOURCES") {
            Some(s) => parse_sources(&s)?,
            None => Vec::new(),
        };
        let seed = matches!(env("COFFER_SEED").as_deref(), Some("1") | Some("true") | Some("fernhill"));
        let seed_files = env("COFFER_SEED_FILES").and_then(|v| v.parse().ok()).unwrap_or(2400usize).clamp(50, 3000);
        Ok(Config {
            database_url,
            bind,
            public_origin,
            cookie_secure,
            trusted_proxy_hops,
            sources,
            seed,
            seed_files,
            dev_cors_origin: env("COFFER_DEV_CORS_ORIGIN"),
        })
    }

    /// Config for tests: no sources, no seed.
    pub fn for_tests(database_url: &str) -> Config {
        Config {
            database_url: database_url.into(),
            bind: SocketAddr::from(([127, 0, 0, 1], 0)),
            public_origin: "http://localhost:8080".into(),
            cookie_secure: false,
            trusted_proxy_hops: 0,
            sources: Vec::new(),
            seed: false,
            seed_files: 200,
            dev_cors_origin: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sources() {
        let s = parse_sources("Fernhill bucket=local:/data/bucket; Archive=s3://b/p").unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].kind, SourceKind::Local);
        assert_eq!(s[0].root, "/data/bucket");
        assert_eq!(s[1].kind, SourceKind::S3);
        assert!(parse_sources("nope").is_err());
        assert!(parse_sources("x=ftp://a").is_err());
    }
}
