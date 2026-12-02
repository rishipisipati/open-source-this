//! Integration-test harness: each `#[sqlx::test]` gets its own fresh database (migrations applied).
#![allow(dead_code)]

use std::net::SocketAddr;

use axum::body::Body;
use axum::extract::connect_info::MockConnectInfo;
use axum::http::{header, HeaderMap, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use seedline::config::{Config, DEMO_EMAIL, DEMO_PASSWORD};
use seedline::http::{router, AppState};
use serde_json::Value;
use sqlx::PgPool;
use tower::ServiceExt;

pub const ORIGIN: &str = "http://localhost:8080";

pub struct TestApp {
    pub router: Router,
    pub state: AppState,
    pub pool: PgPool,
    pub cookie: Option<String>,
}

pub struct Resp {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Value,
}

pub fn test_config() -> Config {
    let mut cfg = Config::for_tests("unused");
    cfg.admin_email = Some(DEMO_EMAIL.into());
    cfg.admin_password = Some(DEMO_PASSWORD.into());
    cfg
}

/// Small deterministic world: 80 creators, 40 days of history.
pub async fn seeded(pool: PgPool) -> TestApp {
    let cfg = test_config();
    seedline::app::seed::seed_world(&pool, &cfg, 80, 40).await.expect("seed");
    let mut app = build(pool, cfg);
    app.login().await;
    app
}

/// Empty database with only the admin user and simulator state.
pub async fn empty(pool: PgPool) -> TestApp {
    let cfg = test_config();
    seedline::bootstrap(&pool, &cfg).await.expect("bootstrap");
    build(pool, cfg)
}

pub fn build(pool: PgPool, cfg: Config) -> TestApp {
    let state = AppState::new(pool.clone(), cfg);
    let router = router(state.clone()).layer(MockConnectInfo(SocketAddr::from(([127, 0, 0, 1], 40000))));
    TestApp { router, state, pool, cookie: None }
}

impl TestApp {
    pub async fn login(&mut self) {
        let r = self.post("/api/v1/auth/login", serde_json::json!({"email": DEMO_EMAIL, "password": DEMO_PASSWORD})).await;
        assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
        let set = r.headers.get(header::SET_COOKIE).and_then(|v| v.to_str().ok()).expect("cookie").to_string();
        self.cookie = set.split(';').next().map(String::from);
    }

    pub async fn send(&self, method: Method, uri: &str, body: Option<Value>, origin: Option<&str>, cookie: bool) -> Resp {
        let mut b = Request::builder().method(method).uri(uri);
        if let Some(o) = origin {
            b = b.header(header::ORIGIN, o);
        }
        if cookie {
            if let Some(c) = &self.cookie {
                b = b.header(header::COOKIE, c);
            }
        }
        let req = match body {
            Some(v) => b.header(header::CONTENT_TYPE, "application/json").body(Body::from(v.to_string())),
            None => b.body(Body::empty()),
        }
        .expect("request");
        let resp = self.router.clone().oneshot(req).await.expect("response");
        let status = resp.status();
        let headers = resp.headers().clone();
        let bytes = resp.into_body().collect().await.expect("body").to_bytes();
        let body = if bytes.is_empty() { Value::Null } else { serde_json::from_slice(&bytes).unwrap_or(Value::Null) };
        Resp { status, headers, body }
    }

    pub async fn get(&self, uri: &str) -> Resp {
        self.send(Method::GET, uri, None, None, true).await
    }
    pub async fn post(&self, uri: &str, body: Value) -> Resp {
        self.send(Method::POST, uri, Some(body), Some(ORIGIN), true).await
    }
    pub async fn post_empty(&self, uri: &str) -> Resp {
        self.send(Method::POST, uri, None, Some(ORIGIN), true).await
    }
    pub async fn put(&self, uri: &str, body: Value) -> Resp {
        self.send(Method::PUT, uri, Some(body), Some(ORIGIN), true).await
    }
    pub async fn patch(&self, uri: &str, body: Value) -> Resp {
        self.send(Method::PATCH, uri, Some(body), Some(ORIGIN), true).await
    }
    pub async fn delete(&self, uri: &str) -> Resp {
        self.send(Method::DELETE, uri, None, Some(ORIGIN), true).await
    }
}

pub fn assert_problem(r: &Resp, status: u16, kind: &str) {
    assert_eq!(r.status.as_u16(), status, "{}", r.body);
    assert_eq!(r.headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()), Some("application/problem+json"));
    assert_eq!(r.body["type"], format!("urn:seedline:problem:{kind}"), "{}", r.body);
    assert_eq!(r.body["status"], status);
}
