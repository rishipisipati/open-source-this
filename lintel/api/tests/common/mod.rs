#![allow(dead_code)]
//! Test harness: builds the real router over a per-test database (sqlx::test) and drives it with oneshot requests.

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, HeaderMap, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use lintel_api::config::Config;
use lintel_api::{build_app, seed, AppState};
use serde_json::Value;
use sqlx::PgPool;
use std::net::SocketAddr;
use tower::ServiceExt;
use uuid::Uuid;

pub const ORIGIN: &str = "http://localhost:8080";
pub const ADMIN: &str = "admin@lintel.dev";
pub const ADMIN_PW: &str = "lintel-demo-admin";
pub const USER_PW: &str = "lintel-demo-user";

pub struct Resp {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Value,
}

impl Resp {
    pub fn location(&self) -> String {
        self.headers.get(header::LOCATION).and_then(|v| v.to_str().ok()).unwrap_or("").to_string()
    }
    pub fn problem(&self) -> String {
        self.body["type"].as_str().unwrap_or("").trim_start_matches("urn:lintel:problem:").to_string()
    }
    pub fn cookie(&self) -> Option<String> {
        self.headers
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .find(|c| c.starts_with("lintel_session="))
            .map(|c| c.split(';').next().unwrap_or("").to_string())
    }
}

pub struct T {
    pub app: Router,
    pub pool: PgPool,
    pub st: AppState,
}

pub struct Req<'a> {
    pub method: Method,
    pub path: String,
    pub body: Option<Value>,
    pub form: Option<String>,
    pub cookie: Option<&'a str>,
    pub origin: Option<&'a str>,
    pub headers: Vec<(&'a str, String)>,
    pub ip: [u8; 4],
}

impl<'a> Req<'a> {
    pub fn new(method: Method, path: &str) -> Self {
        Req { method, path: path.into(), body: None, form: None, cookie: None, origin: Some(ORIGIN), headers: vec![], ip: [127, 0, 0, 1] }
    }
    pub fn json(mut self, v: Value) -> Self {
        self.body = Some(v);
        self
    }
    pub fn cookie(mut self, c: &'a str) -> Self {
        self.cookie = Some(c);
        self
    }
    pub fn no_origin(mut self) -> Self {
        self.origin = None;
        self
    }
    pub fn origin(mut self, o: &'a str) -> Self {
        self.origin = Some(o);
        self
    }
    pub fn header(mut self, k: &'a str, v: &str) -> Self {
        self.headers.push((k, v.to_string()));
        self
    }
    pub fn form(mut self, f: &str) -> Self {
        self.form = Some(f.into());
        self
    }
    pub fn ip(mut self, ip: [u8; 4]) -> Self {
        self.ip = ip;
        self
    }
}

impl T {
    pub async fn new(pool: PgPool) -> T {
        let st = AppState::new(pool.clone(), Config::for_tests("unused")).await.expect("state");
        T { app: build_app(st.clone()), pool, st }
    }

    /// Fresh database with the full demo seed.
    pub async fn seeded(pool: PgPool) -> T {
        assert!(seed::seed(&pool, ADMIN_PW).await.expect("seed"));
        T::new(pool).await
    }

    pub async fn send(&self, r: Req<'_>) -> Resp {
        let mut b = Request::builder().method(r.method).uri(&r.path);
        if let Some(o) = r.origin {
            b = b.header(header::ORIGIN, o);
        }
        if let Some(c) = r.cookie {
            b = b.header(header::COOKIE, c);
        }
        for (k, v) in &r.headers {
            b = b.header(*k, v);
        }
        let body = if let Some(j) = r.body {
            b = b.header(header::CONTENT_TYPE, "application/json");
            Body::from(serde_json::to_vec(&j).expect("json"))
        } else if let Some(f) = r.form {
            b = b.header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
            Body::from(f)
        } else {
            Body::empty()
        };
        let mut req = b.body(body).expect("request");
        req.extensions_mut().insert(ConnectInfo(SocketAddr::from((r.ip, 40000))));
        let res = self.app.clone().oneshot(req).await.expect("response");
        let status = res.status();
        let headers = res.headers().clone();
        let bytes = res.into_body().collect().await.expect("body").to_bytes();
        let body = if bytes.is_empty() { Value::Null } else { serde_json::from_slice(&bytes).unwrap_or(Value::String(String::from_utf8_lossy(&bytes).into())) };
        Resp { status, headers, body }
    }

    pub async fn get(&self, path: &str, cookie: &str) -> Resp {
        self.send(Req::new(Method::GET, path).cookie(cookie)).await
    }
    pub async fn post(&self, path: &str, cookie: &str, body: Value) -> Resp {
        self.send(Req::new(Method::POST, path).cookie(cookie).json(body)).await
    }
    pub async fn put(&self, path: &str, cookie: &str, body: Value) -> Resp {
        self.send(Req::new(Method::PUT, path).cookie(cookie).json(body)).await
    }
    pub async fn patch(&self, path: &str, cookie: &str, body: Value) -> Resp {
        self.send(Req::new(Method::PATCH, path).cookie(cookie).json(body)).await
    }
    pub async fn delete(&self, path: &str, cookie: &str) -> Resp {
        self.send(Req::new(Method::DELETE, path).cookie(cookie)).await
    }

    pub async fn login_as(&self, email: &str, pw: &str) -> String {
        let r = self.send(Req::new(Method::POST, "/api/v1/auth/login").json(serde_json::json!({ "email": email, "password": pw }))).await;
        assert_eq!(r.status, StatusCode::OK, "login {email}: {:?}", r.body);
        r.cookie().expect("cookie")
    }

    pub async fn admin(&self) -> String {
        self.login_as(ADMIN, ADMIN_PW).await
    }

    pub async fn id_by(&self, sql: &str) -> Uuid {
        sqlx::query_scalar::<_, Uuid>(sql).fetch_one(&self.pool).await.expect(sql)
    }

    pub async fn group(&self, name: &str) -> Uuid {
        sqlx::query_scalar("SELECT id FROM groups WHERE name = $1").bind(name).fetch_one(&self.pool).await.expect("group")
    }
    pub async fn app_id(&self, name: &str) -> Uuid {
        sqlx::query_scalar("SELECT id FROM apps WHERE display_name = $1").bind(name).fetch_one(&self.pool).await.expect("app")
    }
    pub async fn policy(&self, name: &str) -> Uuid {
        sqlx::query_scalar("SELECT id FROM policies WHERE name = $1").bind(name).fetch_one(&self.pool).await.expect("policy")
    }
    pub async fn zone(&self, name: &str) -> Uuid {
        sqlx::query_scalar("SELECT id FROM network_zones WHERE name = $1").bind(name).fetch_one(&self.pool).await.expect("zone")
    }
    /// An active, non-admin member of exactly `group` (and no other group), optionally with TOTP.
    pub async fn member_only_of(&self, group: &str, with_factor: bool) -> (Uuid, String) {
        sqlx::query_as::<_, (Uuid, String)>(
            "SELECT u.id, u.email FROM users u WHERE u.status = 'active' AND NOT u.is_admin
               AND (SELECT array_agg(g.name) FROM memberships m JOIN groups g ON g.id = m.group_id WHERE m.user_id = u.id) = ARRAY[$1]
               AND ($2 = (u.totp_enrolled_at IS NOT NULL OR u.webauthn_enrolled_at IS NOT NULL))
             ORDER BY u.email LIMIT 1",
        )
        .bind(group)
        .bind(with_factor)
        .fetch_one(&self.pool)
        .await
        .expect("member")
    }
}
