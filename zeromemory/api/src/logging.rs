//! Log policy (G6): event names and counts only. Targets that could print payloads at verbose
//! levels (HTTP stacks, WebSocket, DB, the engine client) are clamped to `info` whatever RUST_LOG
//! says, and HTTP spans carry method + matched route only (no URI, query string or headers).

use std::sync::OnceLock;

use axum::extract::MatchedPath;
use axum::http::Request;

/// Targets clamped to at most `info`.
pub const CLAMPED_TARGETS: &[&str] =
    &["hyper", "hyper_util", "h2", "reqwest", "tungstenite", "tokio_tungstenite", "tower_http", "sqlx", "axum"];

static LEVEL: OnceLock<String> = OnceLock::new();

const STRICTER: &[&str] = &["warn", "error", "off"];

fn target_of(directive: &str) -> Option<&str> {
    directive.split_once('=').map(|(t, _)| t.split('[').next().unwrap_or(t).trim())
}

fn is_clamped(target: &str) -> bool {
    CLAMPED_TARGETS.iter().any(|c| target == *c || target.starts_with(&format!("{c}::")))
}

/// RUST_LOG with every clamped target forced to `info` (or the user's stricter level).
/// Returns (directives, effective max level of the clamped targets).
pub fn clamp_directives(rust_log: Option<&str>) -> (String, &'static str) {
    let raw = rust_log.unwrap_or("info");
    let mut keep: Vec<String> = Vec::new();
    let mut stricter: Vec<(&str, &str)> = Vec::new();
    for d in raw.split(',').map(str::trim).filter(|d| !d.is_empty()) {
        match target_of(d) {
            Some(t) if is_clamped(t) => {
                let lvl = d.rsplit('=').next().unwrap_or("").trim().to_ascii_lowercase();
                if let Some(s) = STRICTER.iter().find(|s| **s == lvl) {
                    if let Some(c) = CLAMPED_TARGETS.iter().find(|c| t == **c) {
                        stricter.push((c, s));
                    }
                }
            }
            _ => keep.push(d.to_string()),
        }
    }
    for t in CLAMPED_TARGETS {
        let lvl = stricter.iter().find(|(c, _)| c == t).map_or("info", |(_, l)| l);
        keep.push(format!("{t}={lvl}"));
    }
    let effective = if stricter.len() == CLAMPED_TARGETS.len() { "warn" } else { "info" };
    (keep.join(","), effective)
}

pub fn set_effective_level(level: &str) {
    let _ = LEVEL.set(level.to_string());
}

pub fn effective_level() -> String {
    LEVEL.get().cloned().unwrap_or_else(|| "info".into())
}

/// TraceLayer span: method + matched route template; never the URI (tickets live in a query).
pub fn http_span<B>(req: &Request<B>) -> tracing::Span {
    let route = req.extensions().get::<MatchedPath>().map_or("unmatched", MatchedPath::as_str);
    tracing::info_span!("http", method = %req.method(), route)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verbose_targets_are_clamped() {
        let (d, lvl) = clamp_directives(Some("trace,tungstenite=trace,hyper::proto=debug,sqlx=warn,zeromemory_api=debug"));
        assert!(d.starts_with("trace,zeromemory_api=debug"), "{d}");
        assert!(d.contains("tungstenite=info") && d.contains("hyper=info") && d.contains("sqlx=warn"), "{d}");
        assert!(!d.contains("hyper::proto=debug"));
        assert_eq!(lvl, "info");
        let (d, _) = clamp_directives(None);
        assert!(d.starts_with("info,hyper=info"));
        assert!(tracing_subscriber::EnvFilter::try_new(&d).is_ok());
    }
}
