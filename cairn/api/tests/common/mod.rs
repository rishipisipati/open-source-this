#![allow(dead_code)]
//! Test harness: seeded DB (same seed as the demo) + in-process router.

use std::net::SocketAddr;

use axum::body::Body;
use axum::extract::connect_info::MockConnectInfo;
use axum::http::{HeaderMap, Request};
use axum::Router;
use http_body_util::BodyExt;
use serde_json::Value;
use sqlx::PgPool;
use tower::ServiceExt;

use cairn_api::config::Config;
use cairn_api::{app, bootstrap, seed, AppState};

pub const ORIGIN: &str = "http://localhost:8080";
pub const TEACHER: &str = "teacher@cairn.test";
pub const ADMIN: &str = "admin@cairn.test";
pub const PW: &str = "cairn-demo-2026";

pub struct H {
    pub app: Router,
    pub pool: PgPool,
}

pub struct Resp {
    pub status: u16,
    pub headers: HeaderMap,
    pub json: Value,
}

impl Resp {
    pub fn problem_type(&self) -> &str {
        self.json["type"].as_str().unwrap_or("")
    }
    pub fn set_cookie(&self) -> Option<String> {
        self.headers.get("set-cookie").and_then(|v| v.to_str().ok()).map(|s| s.to_string())
    }
}

impl H {
    pub async fn new(pool: PgPool) -> H {
        bootstrap::upsert_templates(&pool).await.expect("templates");
        seed::run(&pool).await.expect("seed");
        bootstrap::ensure_windows(&pool).await.expect("windows");
        let state = AppState::new(pool.clone(), Config::test()).expect("state");
        let app = app(state).layer(MockConnectInfo(SocketAddr::from(([10, 1, 2, 3], 5555))));
        H { app, pool }
    }

    pub async fn raw(&self, method: &str, path: &str, cookie: Option<&str>, body: Option<String>, headers: &[(&str, &str)]) -> Resp {
        let mut b = Request::builder().method(method).uri(path);
        if let Some(c) = cookie {
            b = b.header("cookie", c);
        }
        for (k, v) in headers {
            b = b.header(*k, *v);
        }
        let req = b.body(body.map(Body::from).unwrap_or_else(Body::empty)).expect("request");
        let res = self.app.clone().oneshot(req).await.expect("response");
        let status = res.status().as_u16();
        let headers = res.headers().clone();
        let bytes = res.into_body().collect().await.expect("body").to_bytes();
        let json = serde_json::from_slice(&bytes).unwrap_or(Value::String(String::from_utf8_lossy(&bytes).into()));
        Resp { status, headers, json }
    }

    /// JSON call with a valid Origin on unsafe methods.
    pub async fn call(&self, method: &str, path: &str, cookie: Option<&str>, body: Option<Value>) -> Resp {
        let mut h: Vec<(&str, &str)> = vec![];
        if method != "GET" {
            h.push(("origin", ORIGIN));
        }
        if body.is_some() {
            h.push(("content-type", "application/json"));
        }
        self.raw(method, path, cookie, body.map(|b| b.to_string()), &h).await
    }

    pub async fn get(&self, path: &str, cookie: &str) -> Resp {
        self.call("GET", path, Some(cookie), None).await
    }

    pub async fn login(&self, email: &str) -> String {
        let r = self.call("POST", "/api/v1/auth/login", None, Some(serde_json::json!({"email": email, "password": PW}))).await;
        assert_eq!(r.status, 200, "login {email}: {}", r.json);
        let c = r.set_cookie().expect("cookie");
        c.split(';').next().expect("pair").to_string()
    }

    pub async fn teacher(&self) -> String {
        self.login(TEACHER).await
    }
    pub async fn admin(&self) -> String {
        self.login(ADMIN).await
    }

    pub async fn scalar_uuid(&self, sql: &str) -> uuid::Uuid {
        sqlx::query_scalar::<_, uuid::Uuid>(sql).fetch_one(&self.pool).await.expect(sql)
    }

    /// Like `scalar_uuid`, with one bound uuid parameter ($1).
    pub async fn scalar_uuid_for(&self, sql: &str, id: uuid::Uuid) -> uuid::Uuid {
        sqlx::query_scalar::<_, uuid::Uuid>(sql).bind(id).fetch_one(&self.pool).await.expect(sql)
    }

    /// A student in the teacher's class Room 204 (grade 3).
    pub async fn my_student(&self) -> uuid::Uuid {
        self.scalar_uuid(
            "SELECT s.id FROM students s JOIN classes c ON c.id = s.class_id WHERE c.name = 'Room 204' ORDER BY s.last_name, s.first_name LIMIT 1",
        )
        .await
    }

    /// A student in a class the teacher does not own.
    pub async fn other_student(&self) -> uuid::Uuid {
        self.scalar_uuid("SELECT s.id FROM students s JOIN classes c ON c.id = s.class_id WHERE c.teacher_id IS NULL LIMIT 1").await
    }

    /// A progress-monitored student of the teacher (has an active intervention).
    pub async fn my_pm_student(&self) -> uuid::Uuid {
        self.scalar_uuid(
            "SELECT s.id FROM students s JOIN classes c ON c.id = s.class_id JOIN interventions i ON i.student_id = s.id
             WHERE c.teacher_id IS NOT NULL AND i.end_date IS NULL ORDER BY s.id LIMIT 1",
        )
        .await
    }
}
