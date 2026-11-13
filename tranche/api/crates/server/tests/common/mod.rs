//! Test harness: an in-process router over a per-test Postgres database (sqlx::test).
#![allow(dead_code)]

use axum::body::Body;
use axum::http::{HeaderMap, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use tower::ServiceExt;
use tranche_server::{router, AppState, Config};
use uuid::Uuid;

pub const ORIGIN: &str = "http://localhost:8080";

pub struct Resp {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Value,
    pub text: String,
}

impl Resp {
    pub fn code(&self) -> &str {
        self.body["code"].as_str().unwrap_or("")
    }
    pub fn etag(&self) -> String {
        self.headers.get("etag").and_then(|v| v.to_str().ok()).unwrap_or("").to_string()
    }
    pub fn err_codes(&self) -> Vec<String> {
        self.body["errors"].as_array().map(|a| a.iter().filter_map(|e| e["code"].as_str().map(str::to_string)).collect()).unwrap_or_default()
    }
}

pub struct T {
    pub app: Router,
    pub pool: PgPool,
    pub cookie: String,
    pub user: Uuid,
}

pub async fn user_session(pool: &PgPool, username: &str, role: &str, password_hash: &str) -> (Uuid, String) {
    let id = Uuid::now_v7();
    sqlx::query("INSERT INTO users (id, username, display_name, password_hash, role) VALUES ($1, $2, $3, $4, $5::user_role)")
        .bind(id)
        .bind(username)
        .bind(format!("{username} (test)"))
        .bind(password_hash)
        .bind(role)
        .execute(pool)
        .await
        .unwrap();
    let token = format!("tok-{}", Uuid::now_v7());
    sqlx::query("INSERT INTO sessions (id_hash, user_id, expires_at) VALUES ($1, $2, now() + interval '1 day')")
        .bind(Sha256::digest(token.as_bytes()).to_vec())
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    (id, format!("tranche_session={token}"))
}

pub fn app_with(pool: &PgPool, cfg: Config) -> Router {
    router(AppState::new(pool.clone(), cfg))
}

/// An admin session on an empty workspace.
pub async fn setup(pool: PgPool) -> T {
    let (user, cookie) = user_session(&pool, "admin", "admin", "x").await;
    T { app: app_with(&pool, Config::for_tests("unused")), pool, cookie, user }
}

impl T {
    pub async fn send(&self, method: Method, uri: &str, body: Option<Value>, headers: &[(&str, &str)]) -> Resp {
        self.send_as(&self.cookie, method, uri, body, headers).await
    }

    pub async fn send_as(&self, cookie: &str, method: Method, uri: &str, body: Option<Value>, headers: &[(&str, &str)]) -> Resp {
        let mut b = Request::builder().method(method).uri(uri);
        if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("origin")) {
            b = b.header("origin", ORIGIN);
        }
        if !cookie.is_empty() {
            b = b.header("cookie", cookie);
        }
        for (k, v) in headers {
            b = b.header(*k, *v);
        }
        let req = match body {
            Some(v) => b.header("content-type", "application/json").body(Body::from(v.to_string())).unwrap(),
            None => b.body(Body::empty()).unwrap(),
        };
        self.raw(req).await
    }

    pub async fn raw(&self, req: Request<Body>) -> Resp {
        let resp = self.app.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let headers = resp.headers().clone();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        let text = String::from_utf8_lossy(&bytes).to_string();
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Resp { status, headers, body, text }
    }

    pub async fn get(&self, uri: &str) -> Resp {
        self.send(Method::GET, uri, None, &[]).await
    }
    pub async fn post(&self, uri: &str, body: Value) -> Resp {
        self.send(Method::POST, uri, Some(body), &[]).await
    }
    pub async fn post_if(&self, uri: &str, body: Value, etag: &str) -> Resp {
        self.send(Method::POST, uri, Some(body), &[("if-match", etag)]).await
    }

    /// Loads the demo companies and returns (northwind id, larkspur id).
    pub async fn demo(&self) -> (String, String) {
        let r = self.send(Method::POST, "/api/demo-data", None, &[]).await;
        assert_eq!(r.status, StatusCode::CREATED, "{}", r.text);
        let items = r.body["items"].as_array().unwrap();
        let find = |n: &str| items.iter().find(|c| c["name"] == n).unwrap()["id"].as_str().unwrap().to_string();
        (find("Northwind Robotics"), find("Larkspur Bio"))
    }

    pub async fn ledger_tag(&self, cid: &str) -> String {
        self.get(&format!("/api/companies/{cid}")).await.etag()
    }

    /// Creates a small company with Common (10M) and a pool (1M reserved), returns its id.
    pub async fn small_company(&self, name: &str) -> String {
        let r = self.post("/api/companies", json!({"name": name, "incorporationDate": "2024-01-01", "commonClass": {"authorized": 10_000_000}, "optionPool": {"reservedShares": 1_000_000}})).await;
        assert_eq!(r.status, StatusCode::CREATED, "{}", r.text);
        r.body["id"].as_str().unwrap().to_string()
    }

    pub async fn classes(&self, cid: &str) -> Vec<Value> {
        self.get(&format!("/api/companies/{cid}/share-classes")).await.body["items"].as_array().unwrap().clone()
    }
    pub async fn class_id(&self, cid: &str, kind: &str) -> String {
        self.classes(cid).await.into_iter().find(|c| c["kind"] == kind).unwrap()["id"].as_str().unwrap().to_string()
    }
    pub async fn holder_id(&self, cid: &str, name: &str) -> String {
        let r = self.get(&format!("/api/companies/{cid}/stakeholders?q={}", name.replace(' ', "%20"))).await;
        r.body["items"].as_array().unwrap().iter().find(|s| s["name"] == name).unwrap()["id"].as_str().unwrap().to_string()
    }
    pub async fn new_holder(&self, cid: &str, name: &str, kind: &str) -> String {
        let r = self.post(&format!("/api/companies/{cid}/stakeholders"), json!({"name": name, "kind": kind})).await;
        assert_eq!(r.status, StatusCode::CREATED, "{}", r.text);
        r.body["id"].as_str().unwrap().to_string()
    }
    /// Appends a transaction with the current If-Match; asserts 201.
    pub async fn tx(&self, cid: &str, body: Value) -> Value {
        let tag = self.ledger_tag(cid).await;
        let r = self.post_if(&format!("/api/companies/{cid}/transactions"), body, &tag).await;
        assert_eq!(r.status, StatusCode::CREATED, "{}", r.text);
        r.body["transaction"].clone()
    }
    pub async fn tx_id_by(&self, cid: &str, tx_type: &str, holder: &str) -> String {
        let hid = self.holder_id(cid, holder).await;
        let r = self.get(&format!("/api/companies/{cid}/transactions?type={tx_type}&stakeholderId={hid}")).await;
        r.body["items"][0]["id"].as_str().unwrap().to_string()
    }
}

pub fn multipart(name: &str, bytes: &[u8]) -> (String, Vec<u8>) {
    let boundary = "----tranchetestboundary";
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: text/csv\r\n\r\n").as_bytes());
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

impl T {
    pub async fn upload(&self, cid: &str, name: &str, bytes: &[u8]) -> Resp {
        let (ct, body) = multipart(name, bytes);
        let req = Request::builder()
            .method(Method::POST)
            .uri(format!("/api/companies/{cid}/imports"))
            .header("origin", ORIGIN)
            .header("cookie", &self.cookie)
            .header("content-type", ct)
            .body(Body::from(body))
            .unwrap();
        self.raw(req).await
    }
}
