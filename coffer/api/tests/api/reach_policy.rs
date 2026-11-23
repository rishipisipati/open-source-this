//! Reach summary/trace/preview, label rules, sources and scans.

use axum::http::{Method, StatusCode};
use bytes::Bytes;
use serde_json::json;
use sqlx::PgPool;

use crate::common::*;

#[sqlx::test(migrations = "./migrations")]
async fn summary_for_group_counts_reach_and_blocks(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.get(&format!("/api/reach/summary?principal_id={}", t.contractors), &t.admin_c).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json());
    let j = r.json();
    assert_eq!(j["totals"]["total_files"], 6);
    assert_eq!(j["totals"]["reached_files"], 4, "Finance (2, bob reaches) + Public (2)");
    assert_eq!(j["totals"]["blocked_files"], 2, "guest member blocked on Finance");
    assert_eq!(j["totals"]["blocked"][0]["reason"], "label_blocks_external");
    assert_eq!(j["totals"]["reach_pct"], 66);
    let fin = j["tiles"].as_array().unwrap().iter().find(|x| x["name"] == "Finance").cloned().unwrap();
    assert_eq!(fin["kind"], "folder");
    assert_eq!(fin["reach_pct"], 100);
    // Drill into a folder: breadcrumb and files_here tile.
    let r = t.get(&format!("/api/reach/summary?principal_id={}&folder_id={}", t.guest, t.finance), &t.admin_c).await;
    assert_eq!(r.json()["breadcrumb"][0]["name"], "Finance");
    assert!(r.json()["tiles"].as_array().unwrap().iter().any(|x| x["kind"] == "files_here"));
    assert_eq!(r.json()["totals"]["reached_files"], 0);
    // A user may view their own reach.
    assert_eq!(t.get(&format!("/api/reach/summary?principal_id={}", t.ann), &t.ann_c).await.status, StatusCode::OK);
}

#[sqlx::test(migrations = "./migrations")]
async fn summary_exposures_when_rule_opens(pool: PgPool) {
    let t = setup(pool).await;
    sqlx::query("UPDATE label_rules SET external_access = 'allow' WHERE label = 'confidential'").execute(&t.state.db).await.unwrap();
    let r = t.get(&format!("/api/reach/summary?principal_id={}", t.guest), &t.admin_c).await;
    assert_eq!(r.json()["exposures_count"], 1);
    assert_eq!(r.json()["exposures"][0]["path_kind"], "guest");
    assert_eq!(r.json()["exposures"][0]["item"]["path"], "/Finance");
}

#[sqlx::test(migrations = "./migrations")]
async fn summary_errors(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.get(&format!("/api/reach/summary?principal_id={}", t.bob), &t.ann_c).await;
    assert_eq!(r.code(), "forbidden");
    let r = t.get(&format!("/api/reach/summary?principal_id={}", uuid::Uuid::new_v4()), &t.admin_c).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(t.get("/api/reach/summary", &t.admin_c).await.code(), "validation_failed");
}

#[sqlx::test(migrations = "./migrations")]
async fn trace_steps_and_files(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.get(&format!("/api/reach/trace?principal_id={}&item_id={}&files=5", t.guest, t.close), &t.admin_c).await;
    assert_eq!(r.status, StatusCode::OK);
    let kinds: Vec<String> = r.json()["steps"].as_array().unwrap().iter().map(|s| s["kind"].as_str().unwrap().to_string()).collect();
    assert_eq!(kinds, ["membership", "grant", "inherited", "label_rule", "result"]);
    assert_eq!(r.json()["result"]["reached"], false);
    assert_eq!(r.json()["counts"]["total_files"], 1);
    assert_eq!(r.json()["files"][0]["name"], "q3-close.csv");
    let r = t.get(&format!("/api/reach/trace?principal_id={}&item_id={}", t.agent, t.refunds), &t.admin_c).await;
    let kinds: Vec<String> = r.json()["steps"].as_array().unwrap().iter().map(|s| s["kind"].as_str().unwrap().to_string()).collect();
    assert_eq!(kinds, ["owner", "grant", "inherited", "label_rule", "agent_scope", "result"]);
    assert_eq!(r.json()["result"]["role"], "viewer");
}

#[sqlx::test(migrations = "./migrations")]
async fn trace_errors(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.get(&format!("/api/reach/trace?principal_id={}&item_id={}&files=99", t.guest, t.close), &t.admin_c).await;
    assert_eq!(r.code(), "validation_failed");
    let r = t.get(&format!("/api/reach/trace?principal_id={}&item_id={}", t.ann, t.q3), &t.ann_c).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND, "non-admins cannot trace items they cannot see");
}

#[sqlx::test(migrations = "./migrations")]
async fn preview_grant_is_computed_without_writing(pool: PgPool) {
    let t = setup(pool).await;
    let before: i64 = sqlx::query_scalar("SELECT count(*) FROM grants").fetch_one(&t.state.db).await.unwrap();
    let v = t.policy_version().await;
    let body = json!({
        "changes": [{"op": "grant_add", "principal_id": t.contractors, "item_id": t.eng, "role": "viewer"}],
        "map": {"principal_id": t.contractors, "folder_id": null}
    });
    let r = t.post("/api/reach/preview", &t.admin_c, body).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json());
    let j = r.json();
    assert_eq!(j["policy_version"], v);
    assert_eq!(j["files_gained"]["total"], 2);
    assert_eq!(j["files_gained"]["by_label"]["internal"], 2);
    assert_eq!(j["principals_affected"]["users"], 2);
    assert_eq!(j["principals_affected"]["guests"], 1);
    assert_eq!(j["principals_affected"]["groups"], 1);
    assert_eq!(j["per_change"][0]["files_gained"], 2);
    assert!(!j["sample_gained"].as_array().unwrap().is_empty());
    let eng = j["tile_deltas"].as_array().unwrap().iter().find(|d| d["folder_id"] == t.eng.to_string()).cloned().unwrap();
    assert_eq!((eng["reached_before"].as_i64(), eng["reached_after"].as_i64(), eng["reach_pct_after"].as_i64()), (Some(0), Some(2), Some(100)));
    let after: i64 = sqlx::query_scalar("SELECT count(*) FROM grants").fetch_one(&t.state.db).await.unwrap();
    assert_eq!(before, after);
    assert_eq!(t.policy_version().await, v);
    // Label rule + item label + grant remove in one request.
    let gid: uuid::Uuid = sqlx::query_scalar("SELECT id FROM grants WHERE principal_id = $1 AND item_id = $2").bind(t.ann).bind(t.eng).fetch_one(&t.state.db).await.unwrap();
    let body = json!({"changes": [
        {"op": "label_rule", "label": "confidential", "external_access": "allow", "share_links": "allow"},
        {"op": "item_label", "item_id": t.q3, "label": "restricted"},
        {"op": "grant_remove", "grant_id": gid}
    ]});
    let r = t.post("/api/reach/preview", &t.admin_c, body).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json());
    assert_eq!(r.json()["per_change"].as_array().unwrap().len(), 3);
    assert_eq!(r.json()["per_change"][0]["files_gained"], 2, "guest gains Finance");
    assert_eq!(r.json()["per_change"][2]["files_lost"], 2, "ann loses Eng");
    assert_eq!(r.json()["files_gained"]["total"], 1, "q3 becomes restricted, so only budget.md is gained");
}

#[sqlx::test(migrations = "./migrations")]
async fn preview_errors(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.post("/api/reach/preview", &t.ann_c, json!({"changes": [{"op": "label_rule", "label": "public", "agent_access": "block"}]})).await;
    assert_eq!(r.code(), "forbidden");
    assert_eq!(t.post("/api/reach/preview", &t.admin_c, json!({"changes": []})).await.code(), "validation_failed");
    let r = t.post("/api/reach/preview", &t.ann_c, json!({"changes": [{"op": "grant_add", "principal_id": t.bob, "item_id": t.eng, "role": "viewer"}]})).await;
    assert_eq!(r.code(), "forbidden", "needs manager on the item");
    let r = t.post("/api/reach/preview", &t.admin_c, json!({"changes": [{"op": "grant_remove", "grant_id": uuid::Uuid::new_v4()}]})).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = t.post("/api/reach/preview", &t.admin_c, json!({"changes": [{"op": "explode"}]})).await;
    assert_eq!(r.code(), "validation_failed");
}

#[sqlx::test(migrations = "./migrations")]
async fn label_rules_matrix(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.get("/api/label-rules", &t.ann_c).await;
    assert_eq!(r.status, StatusCode::OK);
    let rules = r.json()["rules"].as_array().unwrap().clone();
    assert_eq!(rules.len(), 4);
    assert_eq!(rules[2]["label"], "confidential");
    assert_eq!(rules[2]["external_access"], "block");
    assert_eq!(rules[2]["file_count"], 2);
    assert_eq!(t.req(Method::GET, "/api/label-rules", None, None).await.code(), "unauthenticated");
}

#[sqlx::test(migrations = "./migrations")]
async fn patch_label_rules(pool: PgPool) {
    let t = setup(pool).await;
    let v = t.policy_version().await;
    let r = t
        .req(Method::PATCH, "/api/label-rules", Some(&t.admin_c), Some(json!({"if_policy_version": v, "rules": [{"label": "public", "agent_access": "block"}]})))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json());
    assert_eq!(r.json()["rules"][0]["agent_access"], "block");
    assert!(r.json()["policy_version"].as_i64().unwrap() > v);
    assert_eq!(t.audit_count("label_rule.update").await, 1);
    let r = t.req(Method::PATCH, "/api/label-rules", Some(&t.admin_c), Some(json!({"if_policy_version": v, "rules": [{"label": "public", "agent_access": "allow"}]}))).await;
    assert_eq!(r.code(), "stale_policy");
    let r = t.req(Method::PATCH, "/api/label-rules", Some(&t.ann_c), Some(json!({"rules": [{"label": "public", "agent_access": "allow"}]}))).await;
    assert_eq!(r.code(), "forbidden");
}

#[sqlx::test(migrations = "./migrations")]
async fn sources_list(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.get("/api/sources", &t.admin_c).await;
    assert_eq!(r.status, StatusCode::OK);
    let s = &r.json()["sources"][0];
    assert_eq!(s["files_indexed"], 6);
    assert_eq!(s["root"], "memory");
    assert_eq!(s["root_item_id"], t.root.to_string());
    assert_eq!(s["last_scan"]["status"], "succeeded");
    assert_eq!(s["last_scan"]["added"], 6);
    let r = t.get("/api/sources", &t.ann_c).await;
    assert!(r.json()["sources"][0].get("root").is_none(), "root is admin only");
    assert_eq!(t.req(Method::GET, "/api/sources", None, None).await.status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrations = "./migrations")]
async fn scan_detects_added_changed_removed(pool: PgPool) {
    let t = setup(pool).await;
    t.store.put("Public/new.md", Bytes::from_static(b"brand new pricing page")).await.unwrap();
    t.store.put("Public/refunds.md", Bytes::from_static(b"# Refund policy v2")).await.unwrap();
    t.store.delete("Eng/runbook.md").await.unwrap();
    let r = t.req(Method::POST, &format!("/api/sources/{}/scan", t.source), Some(&t.admin_c), None).await;
    assert_eq!(r.status, StatusCode::ACCEPTED, "{:?}", r.json());
    assert_eq!(r.json()["status"], "running");
    let mut last = serde_json::Value::Null;
    for _ in 0..100 {
        last = t.get("/api/sources", &t.admin_c).await.json()["sources"][0]["last_scan"].clone();
        if last["status"] != "running" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(last["status"], "succeeded");
    assert_eq!((last["added"].as_i64(), last["changed"].as_i64(), last["removed"].as_i64()), (Some(1), Some(1), Some(1)));
    let p = t.get(&format!("/api/items/{}/preview", t.refunds), &t.admin_c).await;
    assert_eq!(p.json()["text"], "# Refund policy v2");
    assert!(t.audit_count("source.scan").await >= 2);
}

#[sqlx::test(migrations = "./migrations")]
async fn scan_errors(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.req(Method::POST, &format!("/api/sources/{}/scan", t.source), Some(&t.ann_c), None).await;
    assert_eq!(r.code(), "forbidden");
    sqlx::query("INSERT INTO scans (source_id) VALUES ($1)").bind(t.source).execute(&t.state.db).await.unwrap();
    let r = t.req(Method::POST, &format!("/api/sources/{}/scan", t.source), Some(&t.admin_c), None).await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    assert_eq!(r.code(), "scan_in_progress");
    let r = t.req(Method::POST, &format!("/api/sources/{}/scan", uuid::Uuid::new_v4()), Some(&t.admin_c), None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}
