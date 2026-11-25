//! Test harness (reuse it for every integration test file: `mod common;`):
//! - a migrated + seeded TEMPLATE database built once per test binary, then cloned per test
//!   (`CREATE DATABASE .. TEMPLATE ..`, ~50 ms) so tests are isolated and parallel;
//! - an in-process router (`TestApp`) with cookie handling and the CSRF Origin set on non-GET;
//! - `assert_contract`: a small JSON-schema validator driven by `handoff/arch/openapi.yaml`, so
//!   every response body checked in a test also matches the frozen contract.
//!
//! Needs Postgres: TEST_DATABASE_URL (default postgres://postgres@localhost:5433/postgres).
#![allow(dead_code)]

use axum::body::Body;
use axum::extract::connect_info::MockConnectInfo;
use axum::http::{header, HeaderMap, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use serde_json::Value;
use sqlx::postgres::PgPoolOptions;
use sqlx::{Connection, PgConnection, PgPool};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use tower::ServiceExt;

use hashmark_api::{http, seed, Config, MIGRATOR};

pub const ORIGIN: &str = "http://localhost:8080";
pub const EMAIL: &str = "admin@hashmark.dev";
pub const PASSWORD: &str = "hashmark-demo-2026";
/// Databases created by this harness (prefix is per project so projects can share one server).
const TPL_DB: &str = "hashmark_tpl";
const DB_PREFIX: &str = "hashmark_ut_";

fn admin_url() -> String {
    std::env::var("TEST_DATABASE_URL").unwrap_or_else(|_| "postgres://postgres@localhost:5433/postgres".into())
}

fn db_url(name: &str) -> String {
    let base = admin_url();
    match base.rfind('/') {
        Some(i) => format!("{}/{name}", &base[..i]),
        None => base,
    }
}

static TEMPLATE: OnceLock<Result<(), String>> = OnceLock::new();
static CREATE_LOCK: Mutex<()> = Mutex::new(());
static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn block_on<F: std::future::Future<Output = Result<T, String>> + Send + 'static, T: Send + 'static>(f: F) -> Result<T, String> {
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
        rt.block_on(f)
    })
    .join()
    .map_err(|_| "thread panicked".to_string())?
}

async fn build_template() -> Result<(), String> {
    let mut admin = PgConnection::connect(&admin_url()).await.map_err(|e| e.to_string())?;
    let pattern = format!("{}%", DB_PREFIX.replace('_', "\\_"));
    let stale: Vec<String> = sqlx::query_scalar("SELECT datname FROM pg_database WHERE datname LIKE $1")
        .bind(pattern)
        .fetch_all(&mut admin)
        .await
        .map_err(|e| e.to_string())?;
    for d in stale.iter().map(String::as_str).chain(std::iter::once(TPL_DB)) {
        sqlx::query(&format!("DROP DATABASE IF EXISTS \"{d}\" WITH (FORCE)"))
            .execute(&mut admin)
            .await
            .map_err(|e| e.to_string())?;
    }
    sqlx::query(&format!("CREATE DATABASE \"{TPL_DB}\""))
        .execute(&mut admin)
        .await
        .map_err(|e| e.to_string())?;
    let pool = PgPool::connect(&db_url(TPL_DB)).await.map_err(|e| e.to_string())?;
    MIGRATOR.run(&pool).await.map_err(|e| e.to_string())?;
    seed::ensure_seeded(&pool, &Config::for_tests(&db_url(TPL_DB)))
        .await
        .map_err(|e| e.to_string())?;
    pool.close().await;
    Ok(())
}

fn fresh_db() -> String {
    let t = TEMPLATE.get_or_init(|| block_on(build_template()));
    if let Err(e) = t {
        panic!("template database setup failed (is Postgres on :5433 running?): {e}");
    }
    let _g = CREATE_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let name = format!("{DB_PREFIX}{}_{}", std::process::id(), COUNTER.fetch_add(1, Ordering::SeqCst));
    let n2 = name.clone();
    block_on(async move {
        let mut admin = PgConnection::connect(&admin_url()).await.map_err(|e| e.to_string())?;
        sqlx::query(&format!("CREATE DATABASE \"{n2}\" TEMPLATE \"{TPL_DB}\""))
            .execute(&mut admin)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    })
    .unwrap_or_else(|e| panic!("create test db: {e}"));
    name
}

pub struct TestApp {
    pub router: Router,
    pub pool: PgPool,
    pub cookie: Option<String>,
    pub peer: SocketAddr,
}

pub struct Res {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Value,
}

impl TestApp {
    pub async fn new() -> TestApp {
        Self::with_config(|_| {}).await
    }

    pub async fn with_config(f: impl FnOnce(&mut Config)) -> TestApp {
        let name = fresh_db();
        let url = db_url(&name);
        let mut cfg = Config::for_tests(&url);
        f(&mut cfg);
        let pool = PgPoolOptions::new().max_connections(5).connect(&url).await.expect("connect test db");
        let peer: SocketAddr = "127.0.0.1:40000".parse().expect("addr");
        let state = http::AppState::new(pool.clone(), cfg).expect("state");
        let router = http::router(state).layer(MockConnectInfo(peer));
        TestApp { router, pool, cookie: None, peer }
    }

    pub async fn send(&self, req: Request<Body>) -> Res {
        let res = self.router.clone().oneshot(req).await.expect("infallible");
        let status = res.status();
        let headers = res.headers().clone();
        let bytes = res.into_body().collect().await.expect("body").to_bytes();
        let body = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into()))
        };
        Res { status, headers, body }
    }

    pub fn request(&self, method: Method, uri: &str, body: Option<Value>) -> Request<Body> {
        let mut b = Request::builder().method(method.clone()).uri(uri);
        if method != Method::GET {
            b = b.header(header::ORIGIN, ORIGIN);
        }
        if let Some(c) = &self.cookie {
            b = b.header(header::COOKIE, c);
        }
        match body {
            Some(v) => b
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(v.to_string()))
                .expect("request"),
            None => b.body(Body::empty()).expect("request"),
        }
    }

    pub async fn call(&self, method: Method, uri: &str, body: Option<Value>) -> Res {
        self.send(self.request(method, uri, body)).await
    }

    pub async fn get(&self, uri: &str) -> Res {
        self.call(Method::GET, uri, None).await
    }

    pub async fn post(&self, uri: &str, body: Value) -> Res {
        self.call(Method::POST, uri, Some(body)).await
    }

    pub async fn patch(&self, uri: &str, body: Value) -> Res {
        self.call(Method::PATCH, uri, Some(body)).await
    }

    pub async fn put(&self, uri: &str, body: Value) -> Res {
        self.call(Method::PUT, uri, Some(body)).await
    }

    pub async fn delete(&self, uri: &str) -> Res {
        self.call(Method::DELETE, uri, None).await
    }

    pub async fn login(&mut self) {
        let r = self.post("/api/auth/login", serde_json::json!({"email": EMAIL, "password": PASSWORD})).await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
        let set = r.headers.get(header::SET_COOKIE).and_then(|v| v.to_str().ok()).expect("cookie").to_string();
        self.cookie = set.split(';').next().map(str::to_string);
    }

    pub async fn authed() -> TestApp {
        let mut a = TestApp::new().await;
        a.login().await;
        a
    }
}

/// Assert the status, then validate headers + body against the contract operation.
pub fn expect(method: &str, path: &str, res: &Res, status: u16) {
    assert_eq!(res.status.as_u16(), status, "{method} {path}: {}", res.body);
    assert_contract(method, path, res);
}

// ------------------------------------------------------------------ contract validator

pub fn spec() -> &'static Value {
    static SPEC: OnceLock<Value> = OnceLock::new();
    SPEC.get_or_init(|| {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../handoff/arch/openapi.yaml");
        let text = std::fs::read_to_string(path).expect("read openapi.yaml");
        let y: serde_yaml::Value = serde_yaml::from_str(&text).expect("parse openapi.yaml");
        serde_json::to_value(y).expect("yaml -> json")
    })
}

fn resolve<'a>(spec: &'a Value, v: &'a Value) -> &'a Value {
    let mut cur = v;
    for _ in 0..10 {
        match cur.get("$ref").and_then(Value::as_str) {
            Some(r) => {
                let ptr = r.trim_start_matches('#');
                cur = spec.pointer(ptr).unwrap_or_else(|| panic!("bad $ref {r}"));
            }
            None => break,
        }
    }
    cur
}

/// Union of property names across $ref / allOf.
fn props(spec: &Value, schema: &Value, out: &mut Vec<String>) {
    let s = resolve(spec, schema);
    if let Some(p) = s.get("properties").and_then(Value::as_object) {
        out.extend(p.keys().cloned());
    }
    if let Some(all) = s.get("allOf").and_then(Value::as_array) {
        for part in all {
            props(spec, part, out);
        }
    }
}

fn type_ok(t: &str, v: &Value) -> bool {
    match t {
        "integer" => v.is_i64() || v.is_u64(),
        "number" => v.is_number(),
        "string" => v.is_string(),
        "boolean" => v.is_boolean(),
        "array" => v.is_array(),
        "object" => v.is_object(),
        "null" => v.is_null(),
        _ => true,
    }
}

pub fn validate(schema: &Value, v: &Value, path: &str, errs: &mut Vec<String>) {
    validate_inner(spec(), schema, v, path, errs, true);
}

fn validate_inner(spec: &Value, schema: &Value, v: &Value, path: &str, errs: &mut Vec<String>, check_extra: bool) {
    let s = resolve(spec, schema);
    if let Some(one) = s.get("oneOf").or_else(|| s.get("anyOf")).and_then(Value::as_array) {
        let ok = one.iter().any(|alt| {
            let mut e = Vec::new();
            validate_inner(spec, alt, v, path, &mut e, true);
            e.is_empty()
        });
        if !ok {
            errs.push(format!("{path}: matches no oneOf alternative: {v}"));
        }
        return;
    }
    if let Some(all) = s.get("allOf").and_then(Value::as_array) {
        for part in all {
            validate_inner(spec, part, v, path, errs, false);
        }
    }
    match s.get("type") {
        Some(Value::String(t)) if !type_ok(t, v) => {
            errs.push(format!("{path}: expected {t}, got {v}"));
            return;
        }
        Some(Value::Array(ts)) if !ts.iter().filter_map(Value::as_str).any(|t| type_ok(t, v)) => {
            errs.push(format!("{path}: expected one of {ts:?}, got {v}"));
            return;
        }
        _ => {}
    }
    if let Some(en) = s.get("enum").and_then(Value::as_array) {
        if !en.contains(v) {
            errs.push(format!("{path}: {v} not in enum {en:?}"));
        }
    }
    if let (Some(min), Some(n)) = (s.get("minimum").and_then(Value::as_i64), v.as_i64()) {
        if n < min {
            errs.push(format!("{path}: {n} < minimum {min}"));
        }
    }
    if let (Some(max), Some(n)) = (s.get("maximum").and_then(Value::as_i64), v.as_i64()) {
        if n > max {
            errs.push(format!("{path}: {n} > maximum {max}"));
        }
    }
    if let Some(obj) = v.as_object() {
        if let Some(req) = s.get("required").and_then(Value::as_array) {
            for r in req.iter().filter_map(Value::as_str) {
                if !obj.contains_key(r) {
                    errs.push(format!("{path}: missing required '{r}'"));
                }
            }
        }
        if let Some(p) = s.get("properties").and_then(Value::as_object) {
            for (k, sub) in p {
                if let Some(val) = obj.get(k) {
                    validate_inner(spec, sub, val, &format!("{path}.{k}"), errs, true);
                }
            }
        }
        if check_extra && (s.get("properties").is_some() || s.get("allOf").is_some()) && s.get("additionalProperties").is_none() {
            let mut known = Vec::new();
            props(spec, schema, &mut known);
            for k in obj.keys() {
                if !known.contains(k) {
                    errs.push(format!("{path}: unexpected property '{k}'"));
                }
            }
        }
        if let Some(ap) = s.get("additionalProperties").filter(|a| a.is_object()) {
            for (k, val) in obj {
                validate_inner(spec, ap, val, &format!("{path}.{k}"), errs, true);
            }
        }
    }
    if let (Some(items), Some(arr)) = (s.get("items"), v.as_array()) {
        for (i, it) in arr.iter().enumerate() {
            validate_inner(spec, items, it, &format!("{path}[{i}]"), errs, true);
        }
    }
}

/// Assert a response matches the contract for (method, path template, status), including the
/// content type (problem+json for errors).
pub fn assert_contract(method: &str, path: &str, res: &Res) {
    let s = spec();
    let op = s
        .pointer(&format!("/paths/{}/{}", path.replace('~', "~0").replace('/', "~1"), method.to_lowercase()))
        .unwrap_or_else(|| panic!("no operation {method} {path} in contract"));
    let code = res.status.as_u16().to_string();
    let resp = op
        .get("responses")
        .and_then(|r| r.get(&code))
        .unwrap_or_else(|| panic!("{method} {path}: status {code} not in contract; body {}", res.body));
    let resp = resolve(s, resp);
    let Some(content) = resp.get("content").and_then(Value::as_object) else {
        assert!(res.body.is_null(), "{method} {path} {code}: expected empty body, got {}", res.body);
        return;
    };
    let (ctype, media) = content.iter().next().expect("media type");
    let got = res.headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("");
    assert!(got.starts_with(ctype.as_str()), "{method} {path} {code}: content-type {got}, want {ctype}");
    let mut errs = Vec::new();
    validate(media.get("schema").expect("schema"), &res.body, "$", &mut errs);
    assert!(errs.is_empty(), "{method} {path} {code} violates contract:\n{}\nbody: {}", errs.join("\n"), res.body);
}

// ------------------------------------------------------------------ domain helpers (Hashmark)

/// Id of a seeded match (session) by name.
pub async fn match_id(app: &TestApp, name: &str) -> i64 {
    let r = app.get("/api/matches").await;
    r.body["items"]
        .as_array()
        .and_then(|a| a.iter().find(|m| m["name"] == name))
        .and_then(|m| m["id"].as_i64())
        .unwrap_or_else(|| panic!("no seeded match {name}"))
}

/// The seeded Football code window document.
pub async fn football(app: &TestApp) -> Value {
    let list = app.get("/api/code-windows").await;
    let id = list.body.as_array().and_then(|a| a.iter().find(|w| w["name"] == "Football")).and_then(|w| w["id"].as_i64()).expect("window");
    app.get(&format!("/api/code-windows/{id}")).await.body
}

pub fn button_id(win: &Value, name: &str) -> i64 {
    win["buttons"].as_array().and_then(|a| a.iter().find(|b| b["name"] == name)).and_then(|b| b["id"].as_i64()).expect("button")
}

pub fn label_id(win: &Value, name: &str) -> i64 {
    win["label_groups"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|g| g["labels"].as_array().into_iter().flatten())
        .find(|l| l["name"] == name)
        .and_then(|l| l["id"].as_i64())
        .expect("label")
}

/// multipart/form-data request with one `file` part (Origin + cookie set like `request`).
pub fn multipart(app: &TestApp, uri: &str, filename: &str, content_type: &str, bytes: &[u8]) -> Request<Body> {
    let boundary = "hashmarkTestBoundary7MA4YWxk";
    let mut body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let mut b = Request::builder()
        .method(Method::PUT)
        .uri(uri)
        .header(header::ORIGIN, ORIGIN)
        .header(header::CONTENT_TYPE, format!("multipart/form-data; boundary={boundary}"));
    if let Some(c) = &app.cookie {
        b = b.header(header::COOKIE, c);
    }
    b.body(Body::from(body)).expect("request")
}
