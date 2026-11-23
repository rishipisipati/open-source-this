//! Test fixture: a small org over an in-memory bucket, indexed by a real scan.
//!
//! Tree: / {Finance (confidential) / Close / q3-close.csv, Finance/budget.md,
//!          Public (public) / refunds.md, faq.md, Eng (internal) / runbook.md, Eng/Notes/arch.md}
//! People: admin (manager on root), ann (editor on Eng, viewer on Public), bob (internal, Contractors),
//!         guest (external, Contractors). Contractors: viewer on Finance and Public.
//! Agent "Helper" owned by ann, scope /Public.

#![allow(dead_code)]

use std::sync::Arc;

use axum::body::Body;
use axum::http::{header, HeaderMap, Method, Request, StatusCode};
use axum::Router;
use bytes::Bytes;
use coffer_api::config::{Config, SourceConfig};
use coffer_api::state::AppState;
use coffer_api::storage::{ObjectStoreBackend, Storage};
use coffer_api::types::SourceKind;
use serde_json::Value;
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

pub const ORIGIN: &str = "http://localhost:8080";
pub const PASSWORD: &str = "correct horse battery";

pub struct T {
    pub app: Router,
    pub state: AppState,
    pub store: Arc<dyn Storage>,
    pub source: Uuid,
    pub root: Uuid,
    pub finance: Uuid,
    pub close: Uuid,
    pub public: Uuid,
    pub eng: Uuid,
    pub notes: Uuid,
    pub q3: Uuid,
    pub budget: Uuid,
    pub refunds: Uuid,
    pub runbook: Uuid,
    pub admin: Uuid,
    pub ann: Uuid,
    pub bob: Uuid,
    pub guest: Uuid,
    pub contractors: Uuid,
    pub agent: Uuid,
    pub agent_token: String,
    pub admin_c: String,
    pub ann_c: String,
    pub bob_c: String,
    pub guest_c: String,
}

pub struct Resp {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Bytes,
}

impl Resp {
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
    pub fn code(&self) -> String {
        self.json()["code"].as_str().unwrap_or_default().to_string()
    }
}

async fn id_of(pool: &PgPool, key: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM items WHERE key = $1 AND deleted_at IS NULL").bind(key).fetch_one(pool).await.unwrap()
}

async fn user(pool: &PgPool, name: &str, email: &str, admin: bool, external: bool, pw: Option<&str>) -> Uuid {
    let id: Uuid = sqlx::query_scalar("INSERT INTO principals (kind, name) VALUES ('user', $1) RETURNING id").bind(name).fetch_one(pool).await.unwrap();
    let hash = pw.map(|p| coffer_api::auth::hash_password(p).unwrap());
    sqlx::query("INSERT INTO users (principal_id, email, password_hash, is_admin, is_external, organization) VALUES ($1, $2, $3, $4, $5, $6)")
        .bind(id)
        .bind(email)
        .bind(hash)
        .bind(admin)
        .bind(external)
        .bind(external.then_some("Brightwater Consulting"))
        .execute(pool)
        .await
        .unwrap();
    id
}

pub async fn grant(pool: &PgPool, principal: Uuid, kind: &str, item: Uuid, role: &str) -> Uuid {
    sqlx::query_scalar("INSERT INTO grants (principal_id, principal_kind, item_id, role) VALUES ($1, $2::principal_kind, $3, $4::grant_role) RETURNING id")
        .bind(principal)
        .bind(kind)
        .bind(item)
        .bind(role)
        .fetch_one(pool)
        .await
        .unwrap()
}

pub async fn setup(pool: PgPool) -> T {
    let state = AppState::new(pool.clone(), Config::for_tests("unused"));
    let source = coffer_api::ensure_source(&state, &SourceConfig { name: "Test bucket".into(), kind: SourceKind::Local, root: "memory".into() })
        .await
        .unwrap();
    let store: Arc<dyn Storage> = Arc::new(ObjectStoreBackend::in_memory());
    state.set_storage(source, store.clone());
    for (k, v) in [
        ("Finance/Close/q3-close.csv", "account,amount\nrevenue,100\npayroll,40\n"),
        ("Finance/budget.md", "# FY27 budget\n\nPayroll forecast and pricing assumptions.\n"),
        ("Public/refunds.md", "# Refund policy\n\nOur refund policy covers annual plans.\n"),
        ("Public/faq.md", "# FAQ\n\nRenewal questions and pricing answers.\n"),
        ("Eng/runbook.md", "# Runbook\n\nRestart the worker. Mentions payroll export job.\n"),
        ("Eng/Notes/arch.md", "# Architecture\n\nSearch indexer design.\n"),
        ("Eng/Notes/.keep", ""),
    ] {
        store.put(k, Bytes::from(v)).await.unwrap();
    }
    let scan = coffer_api::scan::begin(&state, source, None).await.unwrap();
    coffer_api::scan::run(&state, source, scan.id, None).await.unwrap();

    let root: Uuid = sqlx::query_scalar("SELECT id FROM items WHERE source_id = $1 AND parent_id IS NULL").bind(source).fetch_one(&pool).await.unwrap();
    let finance = id_of(&pool, "Finance/").await;
    let public = id_of(&pool, "Public/").await;
    let eng = id_of(&pool, "Eng/").await;
    for (id, l) in [(finance, "confidential"), (public, "public"), (eng, "internal")] {
        sqlx::query("UPDATE items SET label = $2::label_name WHERE id = $1").bind(id).bind(l).execute(&pool).await.unwrap();
    }
    let admin = user(&pool, "Admin", "admin@test.example", true, false, Some(PASSWORD)).await;
    let ann = user(&pool, "Ann Lee", "ann@test.example", false, false, Some(PASSWORD)).await;
    let bob = user(&pool, "Bob Ray", "bob@test.example", false, false, None).await;
    let guest = user(&pool, "Maya Guest", "maya@guest.example", false, true, None).await;
    let contractors: Uuid = sqlx::query_scalar("INSERT INTO principals (kind, name) VALUES ('group', 'Contractors') RETURNING id").fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO groups (principal_id) VALUES ($1)").bind(contractors).execute(&pool).await.unwrap();
    for m in [bob, guest] {
        sqlx::query("INSERT INTO group_members (group_id, user_id) VALUES ($1, $2)").bind(contractors).bind(m).execute(&pool).await.unwrap();
    }
    grant(&pool, admin, "user", root, "manager").await;
    grant(&pool, ann, "user", eng, "editor").await;
    grant(&pool, ann, "user", public, "viewer").await;
    grant(&pool, contractors, "group", finance, "viewer").await;
    grant(&pool, contractors, "group", public, "viewer").await;

    let agent_token = "cfr_Test_abcdefghijklmnopqrstuvwxyz012345".to_string();
    let agent: Uuid = sqlx::query_scalar("INSERT INTO principals (kind, name) VALUES ('agent', 'Helper') RETURNING id").fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO agents (principal_id, owner_id, token_hash, token_prefix) VALUES ($1, $2, $3, 'cfr_Test')")
        .bind(agent)
        .bind(ann)
        .bind(coffer_api::util::sha256(agent_token.as_bytes()))
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO agent_scopes (agent_id, folder_id) VALUES ($1, $2)").bind(agent).bind(public).execute(&pool).await.unwrap();

    let admin_c = coffer_api::auth::create_session(&state, admin, None, None).await.unwrap();
    let ann_c = coffer_api::auth::create_session(&state, ann, None, None).await.unwrap();
    let bob_c = coffer_api::auth::create_session(&state, bob, None, None).await.unwrap();
    let guest_c = coffer_api::auth::create_session(&state, guest, None, None).await.unwrap();
    T {
        app: coffer_api::router(state.clone()),
        close: id_of(&pool, "Finance/Close/").await,
        notes: id_of(&pool, "Eng/Notes/").await,
        q3: id_of(&pool, "Finance/Close/q3-close.csv").await,
        budget: id_of(&pool, "Finance/budget.md").await,
        refunds: id_of(&pool, "Public/refunds.md").await,
        runbook: id_of(&pool, "Eng/runbook.md").await,
        state,
        store,
        source,
        root,
        finance,
        public,
        eng,
        admin,
        ann,
        bob,
        guest,
        contractors,
        agent,
        agent_token,
        admin_c,
        ann_c,
        bob_c,
        guest_c,
    }
}

impl T {
    /// Sends a request. Cookie requests that are not GET carry the correct Origin.
    pub async fn req(&self, method: Method, uri: &str, cookie: Option<&str>, body: Option<Value>) -> Resp {
        self.req_h(method, uri, cookie, body, &[]).await
    }

    pub async fn req_h(&self, method: Method, uri: &str, cookie: Option<&str>, body: Option<Value>, headers: &[(&str, &str)]) -> Resp {
        let mut b = Request::builder().method(method.clone()).uri(uri);
        if let Some(c) = cookie {
            b = b.header(header::COOKIE, format!("coffer_session={c}"));
            if method != Method::GET && !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("origin")) {
                b = b.header(header::ORIGIN, ORIGIN);
            }
        }
        for (k, v) in headers {
            b = b.header(*k, *v);
        }
        let req = match body {
            Some(v) => b.header(header::CONTENT_TYPE, "application/json").body(Body::from(v.to_string())).unwrap(),
            None => b.body(Body::empty()).unwrap(),
        };
        self.send(req).await
    }

    pub async fn send(&self, req: Request<Body>) -> Resp {
        let resp = self.app.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let headers = resp.headers().clone();
        let body = axum::body::to_bytes(resp.into_body(), 200 * 1024 * 1024).await.unwrap();
        Resp { status, headers, body }
    }

    pub async fn get(&self, uri: &str, cookie: &str) -> Resp {
        self.req(Method::GET, uri, Some(cookie), None).await
    }
    pub async fn post(&self, uri: &str, cookie: &str, body: Value) -> Resp {
        self.req(Method::POST, uri, Some(cookie), Some(body)).await
    }

    pub async fn policy_version(&self) -> i64 {
        sqlx::query_scalar("SELECT policy_version FROM org_state").fetch_one(&self.state.db).await.unwrap()
    }

    pub async fn audit_count(&self, action: &str) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE action = $1").bind(action).fetch_one(&self.state.db).await.unwrap()
    }

    /// Multipart upload request with one part per (name, bytes).
    pub async fn upload(&self, folder: Uuid, cookie: &str, files: &[(&str, Vec<u8>)], query: &str) -> Resp {
        let boundary = "XcofferBoundaryX";
        let mut body: Vec<u8> = Vec::new();
        for (name, data) in files {
            body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"files\"; filename=\"{name}\"\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes());
            body.extend_from_slice(data);
            body.extend_from_slice(b"\r\n");
        }
        body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
        let req = Request::builder()
            .method(Method::POST)
            .uri(format!("/api/items/{folder}/files{query}"))
            .header(header::COOKIE, format!("coffer_session={cookie}"))
            .header(header::ORIGIN, ORIGIN)
            .header(header::CONTENT_TYPE, format!("multipart/form-data; boundary={boundary}"))
            .body(Body::from(body))
            .unwrap();
        self.send(req).await
    }
}
