//! Host policy: every response carries the JSON's headers, HTML is no-store, hashed assets are
//! immutable, and anything but GET/HEAD is 405. Runs the real Router in-process.

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use tower::ServiceExt;

fn site() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("tells-host-test-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    std::fs::write(dir.join("index.html"), "<!doctype html><title>t</title>").unwrap();
    std::fs::write(dir.join("assets/worker-abc123.js"), "self.onmessage=()=>{}").unwrap();
    dir
}

fn expected() -> serde_json::Value {
    serde_json::from_str(tells_host::HEADERS_JSON).unwrap()
}

async fn call(method: Method, path: &str) -> axum::response::Response {
    let dir = site();
    let app = tells_host::app(dir.to_str().unwrap(), tells_host::policy().unwrap());
    app.oneshot(Request::builder().method(method).uri(path).body(Body::empty()).unwrap()).await.unwrap()
}

fn assert_section(res: &axum::response::Response, section: &str) {
    let want = expected();
    for (k, v) in want[section].as_object().unwrap() {
        let got = res.headers().get(k).unwrap_or_else(|| panic!("missing {k}"));
        assert_eq!(got.to_str().unwrap(), v.as_str().unwrap(), "header {k}");
    }
}

#[tokio::test]
async fn html_gets_all_headers_and_no_store() {
    for path in ["/", "/index.html"] {
        let res = call(Method::GET, path).await;
        assert_eq!(res.status(), StatusCode::OK, "{path}");
        assert_section(&res, "all");
        assert_section(&res, "html");
    }
}

#[tokio::test]
async fn worker_script_gets_csp_and_immutable_cache() {
    let res = call(Method::GET, "/assets/worker-abc123.js").await;
    assert_eq!(res.status(), StatusCode::OK);
    assert_section(&res, "all");
    assert_section(&res, "assets");
    let ct = res.headers()["content-type"].to_str().unwrap();
    assert!(ct.starts_with("text/javascript") || ct.starts_with("application/javascript"), "{ct}");
}

#[tokio::test]
async fn csp_matches_spec_exactly() {
    let res = call(Method::GET, "/").await;
    assert_eq!(
        res.headers()["content-security-policy"],
        "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; worker-src 'self'; \
         style-src 'self'; font-src 'self'; img-src 'self' data: blob:; connect-src 'none'; \
         form-action 'none'; base-uri 'none'; frame-ancestors 'none'"
    );
    assert_eq!(res.headers()["referrer-policy"], "no-referrer");
    assert_eq!(res.headers()["x-content-type-options"], "nosniff");
    assert_eq!(res.headers()["cache-control"], "no-store");
}

#[tokio::test]
async fn head_is_allowed() {
    let res = call(Method::HEAD, "/").await;
    assert_eq!(res.status(), StatusCode::OK);
    assert_section(&res, "all");
}

#[tokio::test]
async fn other_methods_are_rejected_with_headers() {
    for m in [Method::POST, Method::PUT, Method::DELETE, Method::PATCH, Method::OPTIONS, Method::TRACE] {
        let res = call(m.clone(), "/").await;
        assert_eq!(res.status(), StatusCode::METHOD_NOT_ALLOWED, "{m}");
        assert_eq!(res.headers()["allow"], "GET, HEAD");
        assert_section(&res, "all");
        assert_section(&res, "html");
    }
}

#[tokio::test]
async fn missing_files_are_404_and_not_cached() {
    let res = call(Method::GET, "/assets/nope.js").await;
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    assert_section(&res, "all");
    assert_section(&res, "html");
    let res = call(Method::GET, "/../Cargo.toml").await;
    assert!(res.status() == StatusCode::NOT_FOUND || res.status() == StatusCode::BAD_REQUEST);
}
