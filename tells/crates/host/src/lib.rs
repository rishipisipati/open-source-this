//! Static host for Tells (owner: analysis). GET/HEAD only, every response carries the
//! headers in `security-headers.json`, and there is no endpoint that accepts data.
//! Logs nothing per request (no access log, so no visitor IPs).

use std::sync::Arc;

use axum::Router;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use tower_http::services::ServeDir;

/// The single source of truth for response headers (also read by Vite preview, the
/// Playwright header test and docs/DEPLOY.md).
pub const HEADERS_JSON: &str = include_str!("../security-headers.json");

type Headers = Vec<(HeaderName, HeaderValue)>;

pub struct Policy {
    pub all: Headers,
    pub html: Headers,
    pub assets: Headers,
}

fn section(v: &serde_json::Value, name: &str) -> Result<Headers, String> {
    let obj = v[name].as_object().ok_or_else(|| format!("security-headers.json: missing \"{name}\""))?;
    obj.iter()
        .map(|(k, val)| {
            let name = HeaderName::from_bytes(k.as_bytes()).map_err(|e| format!("header {k}: {e}"))?;
            let s = val.as_str().ok_or_else(|| format!("header {k}: not a string"))?;
            let value = HeaderValue::from_str(s).map_err(|e| format!("header {k}: {e}"))?;
            Ok((name, value))
        })
        .collect()
}

/// Parse the embedded header policy. Fails (and the host refuses to start) without a CSP.
pub fn policy() -> Result<Policy, String> {
    let v: serde_json::Value = serde_json::from_str(HEADERS_JSON).map_err(|e| e.to_string())?;
    let p = Policy { all: section(&v, "all")?, html: section(&v, "html")?, assets: section(&v, "assets")? };
    if !p.all.iter().any(|(k, _)| k == header::CONTENT_SECURITY_POLICY) {
        return Err("security-headers.json must set a Content-Security-Policy".into());
    }
    Ok(p)
}

fn apply(h: &Headers, to: &mut HeaderMap) {
    for (k, v) in h {
        to.insert(k.clone(), v.clone());
    }
}

async fn secure(State(p): State<Arc<Policy>>, req: Request, next: Next) -> Response {
    if req.method() != Method::GET && req.method() != Method::HEAD {
        let mut res = StatusCode::METHOD_NOT_ALLOWED.into_response();
        res.headers_mut().insert(header::ALLOW, HeaderValue::from_static("GET, HEAD"));
        apply(&p.all, res.headers_mut());
        apply(&p.html, res.headers_mut());
        return res;
    }
    // Vite puts content-hashed files (JS, CSS, fonts, the worker) under /assets/.
    // Everything else, including index.html, is no-store.
    let hashed = req.uri().path().starts_with("/assets/");
    let mut res = next.run(req).await;
    apply(&p.all, res.headers_mut());
    apply(if hashed && res.status().is_success() { &p.assets } else { &p.html }, res.headers_mut());
    res
}

/// The whole app: static files from `dir`, wrapped in the header/method policy.
pub fn app(dir: &str, policy: Policy) -> Router {
    Router::new().fallback_service(ServeDir::new(dir)).layer(middleware::from_fn_with_state(Arc::new(policy), secure))
}
