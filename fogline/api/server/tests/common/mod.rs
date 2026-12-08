//! Test helpers: app construction, requests, login, seeding, and a small validator that
//! checks JSON responses against the schemas in handoff/arch/openapi.yaml.
#![allow(clippy::unwrap_used, clippy::expect_used, dead_code)]

use axum::body::Body;
use axum::extract::connect_info::MockConnectInfo;
use axum::http::{HeaderMap, Method, Request, StatusCode};
use axum::Router;
use fogline_server::config::Config;
use fogline_server::state::AppState;
use serde_json::{json, Value};
use sqlx::PgPool;
use std::net::SocketAddr;
use std::sync::OnceLock;
use tower::ServiceExt;

pub const SPEC_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../handoff/arch/openapi.yaml"
);

pub fn spec() -> &'static Value {
    static SPEC: OnceLock<Value> = OnceLock::new();
    SPEC.get_or_init(|| {
        let text = std::fs::read_to_string(SPEC_PATH).expect("read openapi.yaml");
        let y: serde_yaml::Value = serde_yaml::from_str(&text).expect("parse openapi.yaml");
        serde_json::to_value(y).expect("yaml to json")
    })
}

pub async fn app(pool: PgPool) -> (Router, AppState) {
    app_with(pool, |_| {}).await
}

pub async fn app_with(pool: PgPool, tweak: impl FnOnce(&mut Config)) -> (Router, AppState) {
    let mut cfg = Config::for_tests("");
    tweak(&mut cfg);
    let (state, ch) = fogline_server::build_state(pool, cfg, [9u8; 32])
        .await
        .expect("state");
    fogline_server::spawn_background(&state, ch);
    let router = fogline_server::router(state.clone())
        .layer(MockConnectInfo(SocketAddr::from(([127, 0, 0, 1], 40000))));
    (router, state)
}

pub struct Resp {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Value,
    pub raw: Vec<u8>,
}

pub async fn send(
    app: &Router,
    method: Method,
    path: &str,
    cookie: Option<&str>,
    body: Option<Value>,
) -> Resp {
    send_raw(
        app,
        method,
        path,
        cookie,
        body.map(|b| b.to_string().into_bytes()),
        &[],
    )
    .await
}

pub async fn send_raw(
    app: &Router,
    method: Method,
    path: &str,
    cookie: Option<&str>,
    body: Option<Vec<u8>>,
    headers: &[(&str, &str)],
) -> Resp {
    let mut b = Request::builder()
        .method(method.clone())
        .uri(path)
        .header("host", "127.0.0.1:7340");
    if method != Method::GET {
        b = b.header("content-type", "application/json");
    }
    if let Some(c) = cookie {
        b = b.header("cookie", format!("fogline_session={c}"));
    }
    for (k, v) in headers {
        b = b.header(*k, *v);
    }
    let req = b
        .body(body.map(Body::from).unwrap_or_else(Body::empty))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let headers = res.headers().clone();
    let raw = axum::body::to_bytes(res.into_body(), 64 * 1024 * 1024)
        .await
        .unwrap()
        .to_vec();
    let body = serde_json::from_slice(&raw).unwrap_or(Value::Null);
    Resp {
        status,
        headers,
        body,
        raw,
    }
}

pub fn session_from(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all("set-cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find_map(|v| {
            v.strip_prefix("fogline_session=")
                .map(|r| r.split(';').next().unwrap_or("").to_string())
        })
        .filter(|s| !s.is_empty())
}

/// Creates the demo user and returns a session cookie value.
pub async fn login(app: &Router, state: &AppState) -> String {
    fogline_server::auth::set_password(&state.db, "demo@fogline.local", "fogline-demo")
        .await
        .unwrap();
    let r = send(
        app,
        Method::POST,
        "/api/auth/login",
        None,
        Some(json!({"email": "demo@fogline.local", "password": "fogline-demo"})),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    session_from(&r.headers).expect("cookie")
}

/// Seeds the first `n` Shadow Fiend matches of the demo plan (batch ingest path).
pub async fn seed_some(state: &AppState, n: usize) {
    let plan: Vec<_> = fogline_engine::sim::seed_plan()
        .into_iter()
        .filter(|m| m.hero_id == 11)
        .take(n)
        .collect();
    fogline_server::seed::seed_matches(&state.db, Default::default(), 5, &plan)
        .await
        .unwrap();
}

/// The current GSI token (as the Setup screen shows it).
pub async fn token(app: &Router, cookie: &str) -> String {
    let r = send(
        app,
        Method::GET,
        "/api/setup/gsi-config",
        Some(cookie),
        None,
    )
    .await;
    r.body["token"].as_str().unwrap().to_string()
}

// ------------------------------------------------------------------ schema check

fn resolve(s: &Value) -> &Value {
    match s.get("$ref").and_then(Value::as_str) {
        Some(r) => {
            let mut cur = spec();
            for part in r.trim_start_matches("#/").split('/') {
                cur = &cur[part];
            }
            resolve(cur)
        }
        None => s,
    }
}

fn type_ok(t: &str, v: &Value) -> bool {
    match t {
        "null" => v.is_null(),
        "object" => v.is_object(),
        "array" => v.is_array(),
        "string" => v.is_string(),
        "boolean" => v.is_boolean(),
        "integer" => v.as_i64().is_some() || v.as_u64().is_some(),
        "number" => v.is_number(),
        _ => true,
    }
}

pub fn check(schema: &Value, v: &Value, path: &str, errs: &mut Vec<String>) {
    let s = resolve(schema);
    if let Some(all) = s.get("allOf").and_then(Value::as_array) {
        for sub in all {
            check(sub, v, path, errs);
        }
    }
    for key in ["oneOf", "anyOf"] {
        if let Some(any) = s.get(key).and_then(Value::as_array) {
            let ok = any.iter().any(|sub| {
                let mut e = Vec::new();
                check(sub, v, path, &mut e);
                e.is_empty()
            });
            if !ok {
                errs.push(format!("{path}: matches none of {key}"));
            }
        }
    }
    if let Some(t) = s.get("type") {
        let types: Vec<&str> = match t {
            Value::String(x) => vec![x.as_str()],
            Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
            _ => vec![],
        };
        if !types.iter().any(|t| type_ok(t, v)) {
            errs.push(format!("{path}: expected {types:?}, got {v}"));
            return;
        }
    }
    if v.is_null() {
        return;
    }
    if let (Some(en), false) = (s.get("enum").and_then(Value::as_array), v.is_object()) {
        if !en.contains(v) {
            errs.push(format!("{path}: {v} not in enum {en:?}"));
        }
    }
    if let Some(obj) = v.as_object() {
        if let Some(req) = s.get("required").and_then(Value::as_array) {
            for r in req.iter().filter_map(Value::as_str) {
                if !obj.contains_key(r) {
                    errs.push(format!("{path}: missing required `{r}`"));
                }
            }
        }
        if let Some(props) = s.get("properties").and_then(Value::as_object) {
            for (k, sub) in props {
                if let Some(x) = obj.get(k) {
                    check(sub, x, &format!("{path}.{k}"), errs);
                }
            }
        }
    }
    if let (Some(items), Some(arr)) = (s.get("items"), v.as_array()) {
        for (i, x) in arr.iter().enumerate().take(50) {
            check(items, x, &format!("{path}[{i}]"), errs);
        }
    }
}

/// Asserts `v` conforms to `#/components/schemas/<name>`.
pub fn assert_schema(name: &str, v: &Value) {
    let mut errs = Vec::new();
    check(
        &json!({ "$ref": format!("#/components/schemas/{name}") }),
        v,
        name,
        &mut errs,
    );
    assert!(
        errs.is_empty(),
        "schema {name} mismatches:\n{}",
        errs.join("\n")
    );
}

/// Asserts `v` conforms to an inline schema (e.g. an array of a component).
pub fn assert_inline(schema: Value, v: &Value) {
    let mut errs = Vec::new();
    check(&schema, v, "$", &mut errs);
    assert!(errs.is_empty(), "schema mismatches:\n{}", errs.join("\n"));
}
