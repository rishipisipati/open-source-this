//! Search, agents, the token API, receipts and the audit log.

use axum::http::{Method, StatusCode};
use serde_json::json;
use sqlx::PgPool;

use crate::common::*;

#[sqlx::test(migrations = "./migrations")]
async fn search_is_reach_filtered(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.get("/api/search?q=payroll", &t.admin_c).await;
    assert_eq!(r.status, StatusCode::OK);
    let paths: Vec<String> = r.json()["files"].as_array().unwrap().iter().map(|f| f["path"].as_str().unwrap().to_string()).collect();
    assert!(paths.contains(&"/Finance/budget.md".to_string()) && paths.contains(&"/Eng/runbook.md".to_string()));
    let hit = &r.json()["files"][0];
    assert!(hit["snippet_parts"].as_array().unwrap().iter().any(|p| p["match"] == true));
    assert!(hit.get("rank").is_none(), "global search does not expose rank");
    let r = t.get("/api/search?q=payroll", &t.ann_c).await;
    let paths: Vec<String> = r.json()["files"].as_array().unwrap().iter().map(|f| f["path"].as_str().unwrap().to_string()).collect();
    assert_eq!(paths, ["/Eng/runbook.md"], "ann cannot see Finance");
    assert!(r.json().get("withheld").is_none());
    let r = t.get("/api/search?q=payroll", &t.guest_c).await;
    assert_eq!(r.json()["files"].as_array().unwrap().len(), 0, "label rule blocks the guest");
    let r = t.get("/api/search?q=finance", &t.admin_c).await;
    assert_eq!(r.json()["folders"][0]["path"], "/Finance");
}

#[sqlx::test(migrations = "./migrations")]
async fn search_validates(pool: PgPool) {
    let t = setup(pool).await;
    assert_eq!(t.get("/api/search?q=", &t.admin_c).await.code(), "validation_failed");
    assert_eq!(t.get("/api/search", &t.admin_c).await.code(), "validation_failed");
    assert_eq!(t.req(Method::GET, "/api/search?q=x", None, None).await.status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrations = "./migrations")]
async fn agents_list_scoped_to_owner(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.get("/api/agents", &t.admin_c).await;
    assert_eq!(r.status, StatusCode::OK);
    let a = &r.json()["agents"][0];
    assert_eq!(a["name"], "Helper");
    assert_eq!(a["owner"]["name"], "Ann Lee");
    assert_eq!(a["scope"][0]["path"], "/Public");
    assert_eq!(a["token_prefix"], "cfr_Test");
    assert_eq!(t.get("/api/agents", &t.ann_c).await.json()["agents"].as_array().unwrap().len(), 1);
    assert_eq!(t.get("/api/agents", &t.bob_c).await.json()["agents"].as_array().unwrap().len(), 0);
    assert_eq!(t.req(Method::GET, "/api/agents", None, None).await.status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrations = "./migrations")]
async fn create_agent_returns_token_once(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.post("/api/agents", &t.ann_c, json!({"name": "Eng bot", "owner_id": t.ann, "scope_folder_ids": [t.eng]})).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json());
    let token = r.json()["token"].as_str().unwrap().to_string();
    assert!(token.starts_with(r.json()["agent"]["token_prefix"].as_str().unwrap()));
    let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM agents WHERE token_hash = $1").bind(coffer_api::util::sha256(token.as_bytes())).fetch_one(&t.state.db).await.unwrap();
    assert_eq!(stored, 1);
    // The new token works on the agent API.
    let r = t.req_h(Method::POST, "/api/agent-api/search", None, Some(json!({"query": "runbook"})), &[("authorization", &format!("Bearer {token}"))]).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["returned"], 1);
    assert_eq!(t.audit_count("agent.create").await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn create_agent_errors(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.post("/api/agents", &t.ann_c, json!({"name": "Helper", "owner_id": t.ann, "scope_folder_ids": [t.public]})).await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    assert_eq!(r.code(), "name_taken");
    let r = t.post("/api/agents", &t.ann_c, json!({"name": "Sneaky", "owner_id": t.bob, "scope_folder_ids": [t.public]})).await;
    assert_eq!(r.code(), "forbidden");
    let r = t.post("/api/agents", &t.admin_c, json!({"name": "Guest bot", "owner_id": t.guest, "scope_folder_ids": [t.public]})).await;
    assert_eq!(r.code(), "validation_failed");
    let r = t.post("/api/agents", &t.admin_c, json!({"name": "Bad scope", "owner_id": t.ann, "scope_folder_ids": [t.refunds]})).await;
    assert_eq!(r.code(), "validation_failed");
}

#[sqlx::test(migrations = "./migrations")]
async fn console_query_writes_receipt_with_withheld_reasons(pool: PgPool) {
    let t = setup(pool).await;
    // payroll: Finance/budget + q3 (owner lacks access), Eng/runbook (outside scope).
    let r = t.post(&format!("/api/agents/{}/query", t.agent), &t.ann_c, json!({"query": "payroll", "limit": 5})).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json());
    let j = r.json();
    assert_eq!(j["returned"], 0);
    assert_eq!(j["withheld"]["owner_lacks_access"], 2);
    assert_eq!(j["withheld"]["outside_agent_scope"], 1);
    assert_eq!(j["withheld"]["total"], 3);
    let rid = j["receipt_id"].as_str().unwrap().to_string();
    assert_eq!(j["receipt_display_id"], format!("r_{}", &rid[..4]));
    let r = t.post(&format!("/api/agents/{}/query", t.agent), &t.ann_c, json!({"query": "refund policy"})).await;
    assert_eq!(r.json()["returned"], 1);
    assert_eq!(r.json()["results"][0]["path"], "/Public/refunds.md");
    assert!(r.json()["results"][0]["rank"].as_f64().unwrap() > 0.0);
    // Agents are blocked by labels whose rule blocks agents.
    sqlx::query("UPDATE label_rules SET agent_access = 'block' WHERE label = 'public'").execute(&t.state.db).await.unwrap();
    let r = t.post(&format!("/api/agents/{}/query", t.agent), &t.ann_c, json!({"query": "refund policy"})).await;
    assert_eq!(r.json()["returned"], 0);
    assert_eq!(r.json()["withheld"]["label_blocks_agents"], 1);
    let d = t.get(&format!("/api/receipts/{rid}"), &t.ann_c).await;
    assert_eq!(d.json()["via"], "console");
    assert_eq!(d.json()["invoked_by"]["name"], "Ann Lee");
}

#[sqlx::test(migrations = "./migrations")]
async fn console_query_errors(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.post(&format!("/api/agents/{}/query", t.agent), &t.bob_c, json!({"query": "x"})).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = t.post(&format!("/api/agents/{}/query", t.agent), &t.ann_c, json!({"query": ""})).await;
    assert_eq!(r.code(), "validation_failed");
    let r = t.post(&format!("/api/agents/{}/query", t.agent), &t.ann_c, json!({"query": "x", "limit": 99})).await;
    assert_eq!(r.code(), "validation_failed");
}

#[sqlx::test(migrations = "./migrations")]
async fn token_api_searches_as_agent(pool: PgPool) {
    let t = setup(pool).await;
    let auth = format!("Bearer {}", t.agent_token);
    // Cookies are ignored on the agent API (no CSRF origin needed, no session identity).
    let r = t.req_h(Method::POST, "/api/agent-api/search", None, Some(json!({"query": "refund"})), &[("authorization", &auth)]).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json());
    assert_eq!(r.json()["returned"], 1);
    let via: String = sqlx::query_scalar("SELECT via::text FROM receipts").fetch_one(&t.state.db).await.unwrap();
    assert_eq!(via, "api");
    assert_eq!(t.audit_count("agent.query").await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn token_api_errors_and_rate_limit(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.req_h(Method::POST, "/api/agent-api/search", None, Some(json!({"query": "x"})), &[("authorization", "Bearer cfr_nope_x")]).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    let r = t.req(Method::POST, "/api/agent-api/search", Some(&t.admin_c), Some(json!({"query": "x"}))).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "a session cookie is not an agent credential");
    for _ in 0..60 {
        t.state.take_agent_token(t.agent).unwrap();
    }
    let auth = format!("Bearer {}", t.agent_token);
    let r = t.req_h(Method::POST, "/api/agent-api/search", None, Some(json!({"query": "x"})), &[("authorization", &auth)]).await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(r.code(), "rate_limited");
    assert!(r.headers.contains_key("retry-after"));
}

#[sqlx::test(migrations = "./migrations")]
async fn receipts_list_and_paginate(pool: PgPool) {
    let t = setup(pool).await;
    for q in ["refund", "faq", "pricing"] {
        t.post(&format!("/api/agents/{}/query", t.agent), &t.ann_c, json!({"query": q})).await;
    }
    let r = t.get("/api/receipts?limit=2", &t.admin_c).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["receipts"].as_array().unwrap().len(), 2);
    assert_eq!(r.json()["receipts"][0]["query"], "pricing");
    let cur = r.json()["next_cursor"].as_str().unwrap().to_string();
    let r = t.get(&format!("/api/receipts?limit=2&cursor={cur}"), &t.admin_c).await;
    assert_eq!(r.json()["receipts"][0]["query"], "refund");
    assert!(r.json()["next_cursor"].is_null());
    assert_eq!(t.get(&format!("/api/receipts?agent_id={}", t.agent), &t.ann_c).await.json()["receipts"].as_array().unwrap().len(), 3);
    assert_eq!(t.get("/api/receipts", &t.bob_c).await.json()["receipts"].as_array().unwrap().len(), 0);
    assert_eq!(t.get("/api/receipts?limit=0", &t.admin_c).await.code(), "validation_failed");
}

#[sqlx::test(migrations = "./migrations")]
async fn receipt_detail_snapshot(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.post(&format!("/api/agents/{}/query", t.agent), &t.ann_c, json!({"query": "refund"})).await;
    let rid = r.json()["receipt_id"].as_str().unwrap().to_string();
    let d = t.get(&format!("/api/receipts/{rid}"), &t.admin_c).await;
    assert_eq!(d.status, StatusCode::OK);
    assert_eq!(d.json()["returned_items"][0]["path"], "/Public/refunds.md");
    assert_eq!(d.json()["returned_items"][0]["label"], "public");
    assert!(d.json()["policy_version"].as_i64().unwrap() > 0);
    assert_eq!(t.get(&format!("/api/receipts/{rid}"), &t.bob_c).await.status, StatusCode::NOT_FOUND);
    assert_eq!(t.get(&format!("/api/receipts/{}", uuid::Uuid::new_v4()), &t.admin_c).await.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = "./migrations")]
async fn audit_log_filters_and_pages(pool: PgPool) {
    let t = setup(pool).await;
    t.get(&format!("/api/items/{}/content", t.refunds), &t.ann_c).await;
    t.get(&format!("/api/items/{}/content", t.q3), &t.guest_c).await;
    let r = t.get("/api/audit", &t.admin_c).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.json()["total"].as_i64().unwrap() >= 3);
    assert_eq!(r.json()["total_is_lower_bound"], false);
    let r = t.get("/api/audit?action=access.blocked&action=item.download", &t.admin_c).await;
    assert_eq!(r.json()["total"], 2);
    let blocked = r.json()["events"].as_array().unwrap().iter().find(|e| e["action"] == "access.blocked").cloned().unwrap();
    assert_eq!(blocked["severity"], "danger");
    assert_eq!(blocked["actor"]["external"], true);
    let r = t.get(&format!("/api/audit?actor_id={}&limit=1", t.ann), &t.admin_c).await;
    assert_eq!(r.json()["events"][0]["action"], "item.download");
    let r = t.get("/api/audit?limit=1", &t.admin_c).await;
    let cur = r.json()["next_cursor"].as_str().unwrap().to_string();
    let r2 = t.get(&format!("/api/audit?limit=1&cursor={cur}"), &t.admin_c).await;
    assert_ne!(r.json()["events"][0]["id"], r2.json()["events"][0]["id"]);
    let r = t.get("/api/audit?from=2999-01-01T00:00:00Z", &t.admin_c).await;
    assert_eq!(r.json()["total"], 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn audit_log_errors(pool: PgPool) {
    let t = setup(pool).await;
    assert_eq!(t.get("/api/audit", &t.ann_c).await.code(), "forbidden");
    assert_eq!(t.get("/api/audit?action=drop.table", &t.admin_c).await.code(), "validation_failed");
    assert_eq!(t.get("/api/audit?from=yesterday", &t.admin_c).await.code(), "validation_failed");
    let g = t.guest.to_string();
    let r = t.req_h(Method::GET, "/api/audit", Some(&t.admin_c), None, &[("x-view-as", &g)]).await;
    assert_eq!(r.code(), "forbidden", "admin powers do not apply while viewing as");
}

#[sqlx::test(migrations = "./migrations")]
async fn seed_creates_fernhill_and_is_idempotent(pool: PgPool) {
    let state = coffer_api::state::AppState::new(pool.clone(), coffer_api::config::Config::for_tests("unused"));
    let src = coffer_api::ensure_source(
        &state,
        &coffer_api::config::SourceConfig { name: "Fernhill bucket".into(), kind: coffer_api::types::SourceKind::Local, root: "memory".into() },
    )
    .await
    .unwrap();
    state.set_storage(src, std::sync::Arc::new(coffer_api::storage::ObjectStoreBackend::in_memory()));
    coffer_api::seed::seed_into(&state, src, 200).await.unwrap();
    let count = |sql: &'static str| {
        let db = pool.clone();
        async move { sqlx::query_scalar::<_, i64>(sql).fetch_one(&db).await.unwrap() }
    };
    assert_eq!(count("SELECT count(*) FROM users").await, 40);
    assert_eq!(count("SELECT count(*) FROM users WHERE is_external").await, 6);
    assert_eq!(count("SELECT count(*) FROM groups").await, 8);
    assert_eq!(count("SELECT count(*) FROM agents").await, 3);
    assert_eq!(count("SELECT count(*) FROM receipts").await, 20);
    assert!(count("SELECT count(*) FROM audit_events").await >= 300);
    assert!(count("SELECT count(*) FROM items WHERE kind = 'file'").await >= 200);
    assert_eq!(count("SELECT count(*) FROM audit_events WHERE occurred_at < now() - interval '31 days'").await, 0);
    // Guests cannot sign in; seeded passwords meet the policy and are argon2id.
    assert_eq!(count("SELECT count(*) FROM users WHERE is_external AND password_hash IS NOT NULL").await, 0);
    assert_eq!(count("SELECT count(*) FROM users WHERE password_hash NOT LIKE '$argon2id$%'").await, 0);
    coffer_api::seed::run(&state).await.unwrap();
    assert_eq!(count("SELECT count(*) FROM users").await, 40, "second run is a no-op");
    assert_eq!(state.demo_email().as_deref(), Some("admin@fernhill.example"));
    // The demo login works and the anyone link under Finance is blocked by the rule.
    let app = coffer_api::router(state.clone());
    let req = axum::http::Request::builder()
        .method(Method::POST)
        .uri("/api/auth/login")
        .header("content-type", "application/json")
        .body(axum::body::Body::from(json!({"email": "admin@fernhill.example", "password": "fernhill-demo-2026"}).to_string()))
        .unwrap();
    let resp = tower::ServiceExt::oneshot(app, req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let snap = coffer_api::engine::Snapshot::load(&pool, &[]).await.unwrap();
    let now = chrono::Utc::now();
    let blocked = snap.links.iter().filter(|l| snap.link_status(l.item, l.expires_at, false, now).0 == "blocked").count();
    assert!(blocked >= 1);
}
