#![allow(dead_code)]

use std::net::SocketAddr;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, HeaderMap, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use muster_api::config::Config;
use muster_api::{router, seed, AppState};
use serde_json::Value;
use sqlx::PgPool;
use tower::ServiceExt;

pub const PASSWORD: &str = "Muster-Demo-2026!";
pub const DEMO_TOKEN: &str = "test-agent-token-0123456789abcdef";

pub struct Resp {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub json: Value,
}

pub struct TestApp {
    pub state: AppState,
    pub router: Router,
    pub cookie: Option<String>,
    pub origin: String,
}

impl TestApp {
    /// Seeded app (1 h backfill), not signed in.
    pub async fn new(pool: PgPool) -> Self {
        let config = Config::for_tests("unused");
        seed::run(&pool, &config).await.expect("seed");
        let origin = config.public_origin.clone();
        let state = AppState::new(pool, config).await.expect("state");
        let router = router(state.clone());
        Self { state, router, cookie: None, origin }
    }

    pub async fn signed_in(pool: PgPool) -> Self {
        let mut app = Self::new(pool).await;
        let r = app.login("admin@muster.local", PASSWORD).await;
        assert_eq!(r.status, StatusCode::OK, "login failed: {}", r.json);
        app
    }

    pub async fn login(&mut self, email: &str, password: &str) -> Resp {
        let body = serde_json::json!({ "email": email, "password": password });
        let r = self.send(Method::POST, "/api/auth/login", Some(body), true).await;
        if let Some(c) = r.headers.get(header::SET_COOKIE).and_then(|v| v.to_str().ok()) {
            let token = c.split(';').next().unwrap_or_default().to_string();
            self.cookie = Some(token);
        }
        r
    }

    pub fn request(&self, method: Method, path: &str, body: Option<Value>, with_origin: bool) -> Request<Body> {
        let mut b = Request::builder().method(method).uri(path);
        if with_origin {
            b = b.header(header::ORIGIN, &self.origin);
        }
        if let Some(c) = &self.cookie {
            b = b.header(header::COOKIE, c);
        }
        let body = match body {
            Some(v) => {
                b = b.header(header::CONTENT_TYPE, "application/json");
                Body::from(v.to_string())
            }
            None => Body::empty(),
        };
        let mut req = b.body(body).expect("request");
        req.extensions_mut().insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 40000))));
        req
    }

    pub async fn call(&self, req: Request<Body>) -> Resp {
        let resp = self.router.clone().oneshot(req).await.expect("response");
        let status = resp.status();
        let headers = resp.headers().clone();
        let bytes = resp.into_body().collect().await.expect("body").to_bytes();
        let json = if bytes.is_empty() { Value::Null } else { serde_json::from_slice(&bytes).unwrap_or(Value::Null) };
        Resp { status, headers, json }
    }

    pub async fn send(&self, method: Method, path: &str, body: Option<Value>, with_origin: bool) -> Resp {
        self.call(self.request(method, path, body, with_origin)).await
    }

    pub async fn get(&self, path: &str) -> Resp {
        self.send(Method::GET, path, None, false).await
    }

    pub async fn post(&self, path: &str, body: Value) -> Resp {
        self.send(Method::POST, path, Some(body), true).await
    }

    pub async fn post_empty(&self, path: &str) -> Resp {
        self.send(Method::POST, path, None, true).await
    }

    pub async fn put(&self, path: &str, body: Value) -> Resp {
        self.send(Method::PUT, path, Some(body), true).await
    }

    pub async fn patch(&self, path: &str, body: Value) -> Resp {
        self.send(Method::PATCH, path, Some(body), true).await
    }

    pub async fn device_id(&self, hostname: &str) -> uuid::Uuid {
        sqlx::query_scalar::<_, uuid::Uuid>("SELECT id FROM devices WHERE hostname = $1")
            .bind(hostname)
            .fetch_one(&self.state.db)
            .await
            .expect("device")
    }
}

pub fn assert_problem(r: &Resp, status: StatusCode, code: &str) {
    assert_eq!(r.status, status, "unexpected status, body: {}", r.json);
    assert_eq!(r.headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()), Some("application/problem+json"));
    assert_eq!(r.json["code"], code, "body: {}", r.json);
    assert_eq!(r.json["status"], status.as_u16());
}

pub fn random_id() -> String {
    uuid::Uuid::new_v4().to_string()
}
