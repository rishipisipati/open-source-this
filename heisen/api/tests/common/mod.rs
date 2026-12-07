//! Shared harness for integration tests: an in-process app over a per-test database.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::net::SocketAddr;

use axum::body::Body;
use axum::extract::connect_info::MockConnectInfo;
use axum::http::{header, HeaderMap, Method, Request, StatusCode};
use axum::Router;
use chrono::Utc;
use heisen_api::config::Config;
use heisen_api::seed::{self, SeedOptions};
use heisen_api::AppState;
use http_body_util::BodyExt;
use serde_json::Value;
use sqlx::PgPool;
use tower::ServiceExt;

pub const ADMIN_EMAIL: &str = "admin@heisen.local";
pub const ADMIN_PASSWORD: &str = "heisen-demo";
pub const TOKEN: &str = "hsn_TestToken0123456789abcdefABCDEFx";
pub const SLUG: &str = "acme-monorepo";
pub const P: &str = "/api/v1/projects/acme-monorepo";

pub struct Resp {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Value,
}

impl Resp {
    pub fn problem_type(&self) -> &str {
        self.body["type"].as_str().unwrap_or("")
    }
}

pub struct TestApp {
    pub app: Router,
    pub pool: PgPool,
    pub cookie: Option<String>,
}

pub fn app_for(pool: PgPool) -> Router {
    let config = Config::for_tests("postgres://unused");
    heisen_api::app(AppState::new(pool, config))
        .layer(MockConnectInfo(SocketAddr::from(([10, 0, 0, 7], 4000))))
}

impl TestApp {
    /// Empty database with only the admin user.
    pub async fn empty(pool: PgPool) -> Self {
        heisen_api::ensure_admin(&pool, ADMIN_EMAIL, ADMIN_PASSWORD)
            .await
            .unwrap();
        Self {
            app: app_for(pool.clone()),
            pool,
            cookie: None,
        }
    }

    /// The small deterministic seed (same stories, fewer tests and runs), signed in.
    pub async fn seeded(pool: PgPool) -> Self {
        let mut opts = SeedOptions::small(ADMIN_EMAIL, ADMIN_PASSWORD);
        opts.ingest_token = Some(TOKEN.to_string());
        seed::seed(&pool, &opts, Utc::now()).await.unwrap();
        let mut app = Self {
            app: app_for(pool.clone()),
            pool,
            cookie: None,
        };
        app.sign_in().await;
        app
    }

    pub async fn sign_in(&mut self) {
        let res = self
            .send(json_request(
                Method::POST,
                "/api/v1/auth/session",
                &serde_json::json!({
                    "email": ADMIN_EMAIL, "password": ADMIN_PASSWORD
                }),
            ))
            .await;
        assert_eq!(res.status, StatusCode::OK, "{}", res.body);
        let set_cookie = res
            .headers
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap();
        self.cookie = Some(set_cookie.split(';').next().unwrap().to_string());
    }

    pub async fn send(&self, mut req: Request<Body>) -> Resp {
        if let Some(c) = &self.cookie {
            if !req.headers().contains_key(header::COOKIE) {
                req.headers_mut().insert(header::COOKIE, c.parse().unwrap());
            }
        }
        let res = self.app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let headers = res.headers().clone();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let body = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes)
                .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into()))
        };
        Resp {
            status,
            headers,
            body,
        }
    }

    pub async fn get(&self, path: &str) -> Resp {
        self.send(Request::get(path).body(Body::empty()).unwrap())
            .await
    }

    pub async fn post(&self, path: &str, body: &Value) -> Resp {
        self.send(json_request(Method::POST, path, body)).await
    }

    pub async fn patch(&self, path: &str, body: &Value) -> Resp {
        self.send(json_request(Method::PATCH, path, body)).await
    }

    /// Upload JUnit XML with the ingest token.
    pub async fn ingest(&self, xml: &str, sha: &str, run_id: &str, attempt: u16) -> Resp {
        let req = Request::post(format!("{P}/runs"))
            .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
            .header(header::CONTENT_TYPE, "application/xml")
            .header("x-heisen-sha", sha)
            .header("x-heisen-branch", "main")
            .header("x-heisen-run-id", run_id)
            .header("x-heisen-attempt", attempt.to_string())
            .body(Body::from(xml.to_string()))
            .unwrap();
        self.send(req).await
    }

    /// Id of a seeded test by name.
    pub async fn test_id(&self, name: &str) -> i64 {
        sqlx::query_scalar::<_, i64>("SELECT id FROM test_cases WHERE name = $1")
            .bind(name)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

pub fn json_request(method: Method, path: &str, body: &Value) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(path)
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::ORIGIN, "http://localhost:5173")
        .body(Body::from(body.to_string()))
        .unwrap()
}

pub fn assert_problem(res: &Resp, status: StatusCode, kind: &str) {
    assert_eq!(res.status, status, "{}", res.body);
    assert_eq!(
        res.headers
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
        Some("application/problem+json")
    );
    assert_eq!(
        res.problem_type(),
        format!("https://heisen.dev/problems/{kind}")
    );
    assert!(res.body["request_id"]
        .as_str()
        .is_some_and(|s| !s.is_empty()));
    assert!(res.headers.contains_key("x-request-id"));
}
