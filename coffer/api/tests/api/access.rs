//! Access tab, grants, share links (create, revoke, open).

use axum::http::{header, Method, StatusCode};
use serde_json::json;
use sqlx::PgPool;

use crate::common::*;

#[sqlx::test(migrations = "./migrations")]
async fn access_list_explains_why(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.get(&format!("/api/items/{}/access", t.close), &t.admin_c).await;
    assert_eq!(r.status, StatusCode::OK);
    let entries = r.json()["entries"].as_array().unwrap().clone();
    let by = |name: &str| entries.iter().find(|e| e["principal"]["name"] == name).cloned().unwrap();
    assert_eq!(by("Bob Ray")["source"], "group");
    assert_eq!(by("Bob Ray")["why"], "Viewer via group Contractors, granted on /Finance");
    assert_eq!(by("Admin")["source"], "inherited");
    let maya = by("Maya Guest");
    assert!(maya["role"].is_null());
    assert_eq!(maya["blocked"]["reason"], "label_blocks_external");
    assert_eq!(entries.last().unwrap()["principal"]["name"], "Maya Guest", "blocked rows last");
    // Direct grants carry a removable grant_id.
    let r = t.get(&format!("/api/items/{}/access", t.eng), &t.admin_c).await;
    let ann = r.json()["entries"].as_array().unwrap().iter().find(|e| e["principal"]["name"] == "Ann Lee").cloned().unwrap();
    assert_eq!(ann["source"], "direct");
    assert!(ann["grant_id"].is_string());
    let r = t.get(&format!("/api/items/{}/access", t.public), &t.admin_c).await;
    let helper = r.json()["entries"].as_array().unwrap().iter().find(|e| e["principal"]["name"] == "Helper").cloned().unwrap();
    assert_eq!(helper["source"], "agent_owner");
}

#[sqlx::test(migrations = "./migrations")]
async fn access_list_404_when_invisible(pool: PgPool) {
    let t = setup(pool).await;
    assert_eq!(t.get(&format!("/api/items/{}/access", t.finance), &t.ann_c).await.code(), "not_found");
}

#[sqlx::test(migrations = "./migrations")]
async fn grant_upserts_and_bumps_version(pool: PgPool) {
    let t = setup(pool).await;
    let v = t.policy_version().await;
    let r = t.post("/api/grants", &t.admin_c, json!({"principal_id": t.ann, "item_id": t.finance, "role": "viewer", "if_policy_version": v})).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json());
    let id = r.json()["id"].as_str().unwrap().to_string();
    assert_eq!(r.json()["item"]["path"], "/Finance");
    assert!(r.json()["policy_version"].as_i64().unwrap() > v);
    assert_eq!(t.get(&format!("/api/items/{}", t.q3), &t.ann_c).await.status, StatusCode::OK);
    let r = t.post("/api/grants", &t.admin_c, json!({"principal_id": t.ann, "item_id": t.finance, "role": "editor"})).await;
    assert_eq!(r.json()["id"], id, "same pair upserts");
    assert_eq!(t.audit_count("grant.create").await, 1);
    assert_eq!(t.audit_count("grant.update").await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn grant_errors(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.post("/api/grants", &t.admin_c, json!({"principal_id": t.ann, "item_id": t.finance, "role": "viewer", "if_policy_version": 1})).await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    assert_eq!(r.code(), "stale_policy");
    let r = t.post("/api/grants", &t.admin_c, json!({"principal_id": t.agent, "item_id": t.finance, "role": "viewer"})).await;
    assert_eq!(r.code(), "validation_failed");
    let r = t.post("/api/grants", &t.ann_c, json!({"principal_id": t.bob, "item_id": t.eng, "role": "viewer"})).await;
    assert_eq!(r.code(), "forbidden", "editors cannot share");
    let r = t.post("/api/grants", &t.admin_c, json!({"principal_id": t.ann, "item_id": t.finance, "role": "owner"})).await;
    assert_eq!(r.code(), "validation_failed");
}

#[sqlx::test(migrations = "./migrations")]
async fn delete_grant_removes_reach(pool: PgPool) {
    let t = setup(pool).await;
    let id = grant(&t.state.db, t.ann, "user", t.finance, "viewer").await;
    let r = t.req(Method::DELETE, &format!("/api/grants/{id}"), Some(&t.admin_c), None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(t.get(&format!("/api/items/{}", t.finance), &t.ann_c).await.status, StatusCode::NOT_FOUND);
    assert_eq!(t.audit_count("grant.delete").await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn delete_grant_errors(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.req(Method::DELETE, &format!("/api/grants/{}", uuid::Uuid::new_v4()), Some(&t.admin_c), None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let id = grant(&t.state.db, t.bob, "user", t.eng, "viewer").await;
    let r = t.req(Method::DELETE, &format!("/api/grants/{id}"), Some(&t.ann_c), None).await;
    assert_eq!(r.code(), "forbidden");
}

#[sqlx::test(migrations = "./migrations")]
async fn create_link_returns_url_once_and_opens(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.post(&format!("/api/items/{}/links", t.refunds), &t.admin_c, json!({"access": "anyone", "expires_at": "2099-01-01T00:00:00Z"})).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json());
    let url = r.json()["url"].as_str().unwrap().to_string();
    assert!(url.starts_with("http://localhost:8080/api/s/"));
    assert_eq!(r.json()["status"], "active");
    let token = url.rsplit('/').next().unwrap().to_string();
    let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM share_links WHERE token_hash = $1").bind(coffer_api::util::sha256(token.as_bytes())).fetch_one(&t.state.db).await.unwrap();
    assert_eq!(stored, 1, "only the hash is stored");
    // The detail lists it without the URL.
    let d = t.get(&format!("/api/items/{}", t.refunds), &t.admin_c).await;
    assert!(d.json()["links"][0].get("url").is_none());
    // GET /api/s/{token} works without a session for anyone links.
    let o = t.req(Method::GET, &format!("/api/s/{token}"), None, None).await;
    assert_eq!(o.status, StatusCode::OK);
    assert!(o.headers[header::CONTENT_DISPOSITION].to_str().unwrap().starts_with("attachment"));
    assert_eq!(t.audit_count("link.open").await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn create_link_blocked_by_rule(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.post(&format!("/api/items/{}/links", t.q3), &t.admin_c, json!({"access": "org"})).await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    assert_eq!(r.code(), "blocked_by_label_rule");
    let r = t.post(&format!("/api/items/{}/links", t.refunds), &t.admin_c, json!({"access": "org", "expires_at": "2001-01-01T00:00:00Z"})).await;
    assert_eq!(r.code(), "validation_failed");
    let r = t.post(&format!("/api/items/{}/links", t.refunds), &t.ann_c, json!({"access": "org"})).await;
    assert_eq!(r.code(), "forbidden");
}

#[sqlx::test(migrations = "./migrations")]
async fn revoke_link_is_idempotent(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.post(&format!("/api/items/{}/links", t.refunds), &t.admin_c, json!({"access": "anyone"})).await;
    let id = r.json()["id"].as_str().unwrap().to_string();
    let token = r.json()["url"].as_str().unwrap().rsplit('/').next().unwrap().to_string();
    for _ in 0..2 {
        let r = t.req(Method::DELETE, &format!("/api/links/{id}"), Some(&t.admin_c), None).await;
        assert_eq!(r.status, StatusCode::NO_CONTENT);
    }
    assert_eq!(t.audit_count("link.revoke").await, 1);
    let d = t.get(&format!("/api/items/{}", t.refunds), &t.admin_c).await;
    assert_eq!(d.json()["links"][0]["status"], "revoked");
    let o = t.req(Method::GET, &format!("/api/s/{token}"), None, None).await;
    assert_eq!(o.code(), "link_not_found");
}

#[sqlx::test(migrations = "./migrations")]
async fn revoke_link_errors(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.req(Method::DELETE, &format!("/api/links/{}", uuid::Uuid::new_v4()), Some(&t.admin_c), None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = t.post(&format!("/api/items/{}/links", t.refunds), &t.admin_c, json!({"access": "org"})).await;
    let id = r.json()["id"].as_str().unwrap().to_string();
    assert_eq!(t.req(Method::DELETE, &format!("/api/links/{id}"), Some(&t.ann_c), None).await.code(), "forbidden");
}

#[sqlx::test(migrations = "./migrations")]
async fn open_link_errors(pool: PgPool) {
    let t = setup(pool).await;
    assert_eq!(t.req(Method::GET, "/api/s/AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA", None, None).await.code(), "link_not_found");
    assert_eq!(t.req(Method::GET, "/api/s/short", None, None).await.code(), "link_not_found");
    // org links need a session.
    let r = t.post(&format!("/api/items/{}/links", t.refunds), &t.admin_c, json!({"access": "org"})).await;
    let token = r.json()["url"].as_str().unwrap().rsplit('/').next().unwrap().to_string();
    assert_eq!(t.req(Method::GET, &format!("/api/s/{token}"), None, None).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(t.get(&format!("/api/s/{token}"), &t.ann_c).await.status, StatusCode::OK);
    assert_eq!(t.get(&format!("/api/s/{token}"), &t.guest_c).await.code(), "forbidden");
    // Folder links are not supported in v1.
    let r = t.post(&format!("/api/items/{}/links", t.public), &t.admin_c, json!({"access": "anyone"})).await;
    let token = r.json()["url"].as_str().unwrap().rsplit('/').next().unwrap().to_string();
    assert_eq!(t.req(Method::GET, &format!("/api/s/{token}"), None, None).await.code(), "folder_link_unsupported");
    // When the rule starts blocking links, opening is blocked and audited.
    let r = t.post(&format!("/api/items/{}/links", t.refunds), &t.admin_c, json!({"access": "anyone"})).await;
    let token = r.json()["url"].as_str().unwrap().rsplit('/').next().unwrap().to_string();
    sqlx::query("UPDATE label_rules SET share_links = 'block' WHERE label = 'public'").execute(&t.state.db).await.unwrap();
    let o = t.req(Method::GET, &format!("/api/s/{token}"), None, None).await;
    assert_eq!(o.status, StatusCode::FORBIDDEN);
    assert_eq!(o.code(), "blocked_by_label_rule");
    assert_eq!(t.audit_count("access.blocked").await, 1);
    let d = t.get(&format!("/api/items/{}", t.refunds), &t.admin_c).await;
    assert_eq!(d.json()["links"][0]["status"], "blocked");
    assert_eq!(d.json()["links"][0]["blocked_by"]["reason"], "label_blocks_links");
}
