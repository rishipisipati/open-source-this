//! Files screen endpoints.

use axum::http::{header, Method, StatusCode};
use bytes::Bytes;
use serde_json::json;
use sqlx::PgPool;

use crate::common::*;

#[sqlx::test(migrations = "./migrations")]
async fn item_detail_has_breadcrumb_can_and_links(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.get(&format!("/api/items/{}", t.q3), &t.admin_c).await;
    assert_eq!(r.status, StatusCode::OK);
    let j = r.json();
    assert_eq!(j["path"], "/Finance/Close/q3-close.csv");
    assert_eq!(j["label"]["effective"], "confidential");
    assert!(j["label"]["own"].is_null());
    assert_eq!(j["label"]["inherited_from"]["path"], "/Finance");
    assert_eq!(j["breadcrumb"][0]["name"], "Finance");
    assert_eq!(j["breadcrumb"][1]["name"], "Close");
    assert_eq!(j["my_role"], "manager");
    assert_eq!(j["can"], json!(["preview", "download", "rename", "trash", "share", "set_label", "manage_links"]));
    // admin + Contractors (bob reaches; guest blocked) => admin, Contractors, bob
    assert_eq!(j["access_count"], 3);
    let r = t.get(&format!("/api/items/{}", t.eng), &t.ann_c).await;
    assert_eq!(r.json()["can"], json!(["preview", "upload", "rename", "trash"]));
    assert_eq!(r.json()["links"], json!([]));
}

#[sqlx::test(migrations = "./migrations")]
async fn item_detail_hides_unreachable(pool: PgPool) {
    let t = setup(pool).await;
    assert_eq!(t.get(&format!("/api/items/{}", t.finance), &t.ann_c).await.code(), "not_found");
    assert_eq!(t.get(&format!("/api/items/{}", t.finance), &t.guest_c).await.code(), "not_found");
    assert_eq!(t.get("/api/items/not-a-uuid", &t.ann_c).await.status, StatusCode::NOT_FOUND);
    assert_eq!(t.get(&format!("/api/items/{}", uuid::Uuid::new_v4()), &t.admin_c).await.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = "./migrations")]
async fn children_sort_filter_and_paginate(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.get(&format!("/api/items/{}/children", t.root), &t.admin_c).await;
    let names: Vec<String> = r.json()["items"].as_array().unwrap().iter().map(|i| i["name"].as_str().unwrap().to_string()).collect();
    assert_eq!(names, ["Eng", "Finance", "Public"]);
    assert_eq!(r.json()["items"][1]["file_count"], 2);
    assert_eq!(r.json()["items"][0]["has_children"], true);
    // Folders first, then files; paging with a cursor.
    let r = t.get(&format!("/api/items/{}/children?limit=1&sort=-name", t.eng), &t.admin_c).await;
    assert_eq!(r.json()["items"][0]["name"], "Notes");
    let cur = r.json()["next_cursor"].as_str().unwrap().to_string();
    let r = t.get(&format!("/api/items/{}/children?limit=1&sort=-name&cursor={cur}", t.eng), &t.admin_c).await;
    assert_eq!(r.json()["items"][0]["name"], "runbook.md");
    assert!(r.json()["next_cursor"].is_null());
    let r = t.get(&format!("/api/items/{}/children?q=REF&kind=file", t.public), &t.admin_c).await;
    assert_eq!(r.json()["items"].as_array().unwrap().len(), 1);
    // A guest sees only what they reach: Public, not Finance (blocked) or Eng (no grant).
    let r = t.get(&format!("/api/items/{}/children?kind=folder", t.root), &t.guest_c).await;
    let names: Vec<String> = r.json()["items"].as_array().unwrap().iter().map(|i| i["name"].as_str().unwrap().to_string()).collect();
    assert_eq!(names, ["Public"]);
}

#[sqlx::test(migrations = "./migrations")]
async fn children_errors(pool: PgPool) {
    let t = setup(pool).await;
    assert_eq!(t.get(&format!("/api/items/{}/children?sort=weird", t.root), &t.admin_c).await.code(), "validation_failed");
    assert_eq!(t.get(&format!("/api/items/{}/children?limit=500", t.root), &t.admin_c).await.code(), "validation_failed");
    assert_eq!(t.get(&format!("/api/items/{}/children?cursor=%%%", t.root), &t.admin_c).await.status, StatusCode::BAD_REQUEST);
    assert_eq!(t.get(&format!("/api/items/{}/children", t.finance), &t.guest_c).await.code(), "not_found");
}

#[sqlx::test(migrations = "./migrations")]
async fn preview_from_index(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.get(&format!("/api/items/{}/preview", t.refunds), &t.ann_c).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["kind"], "markdown");
    assert!(r.json()["text"].as_str().unwrap().contains("refund policy"));
    assert_eq!(r.json()["truncated"], false);
    let r = t.get(&format!("/api/items/{}/preview", t.q3), &t.bob_c).await;
    assert_eq!(r.json()["kind"], "csv");
}

#[sqlx::test(migrations = "./migrations")]
async fn preview_blocked_for_guest_by_label_rule(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.get(&format!("/api/items/{}/preview", t.q3), &t.guest_c).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(r.code(), "blocked_by_label_rule");
    assert_eq!(t.get(&format!("/api/items/{}/preview", t.q3), &t.ann_c).await.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = "./migrations")]
async fn download_streams_attachment_and_audits(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.get(&format!("/api/items/{}/content", t.refunds), &t.ann_c).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    assert_eq!(r.headers[header::CONTENT_TYPE], "application/octet-stream");
    assert!(r.headers[header::CONTENT_DISPOSITION].to_str().unwrap().starts_with("attachment; filename=\"refunds.md\""));
    assert!(std::str::from_utf8(&r.body).unwrap().contains("Refund policy"));
    assert_eq!(t.audit_count("item.download").await, 1);
    // Viewing as: audited with the admin as actor and viewing_as in detail.
    let g = t.guest.to_string();
    let r = t.req_h(Method::GET, &format!("/api/items/{}/content", t.refunds), Some(&t.admin_c), None, &[("x-view-as", &g)]).await;
    assert_eq!(r.status, StatusCode::OK);
    let (actor, va): (uuid::Uuid, String) = sqlx::query_as(
        "SELECT actor_id, detail->>'viewing_as' FROM audit_events WHERE action = 'item.download' ORDER BY occurred_at DESC LIMIT 1",
    )
    .fetch_one(&t.state.db)
    .await
    .unwrap();
    assert_eq!(actor, t.admin);
    assert_eq!(va, g);
}

#[sqlx::test(migrations = "./migrations")]
async fn download_blocked_and_storage_changed(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.get(&format!("/api/items/{}/content", t.q3), &t.guest_c).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(r.code(), "blocked_by_label_rule");
    assert_eq!(t.audit_count("access.blocked").await, 1);
    t.store.put("Public/refunds.md", Bytes::from_static(b"changed behind our back")).await.unwrap();
    sqlx::query("UPDATE items SET etag = 'stale' WHERE id = $1").bind(t.refunds).execute(&t.state.db).await.unwrap();
    let r = t.get(&format!("/api/items/{}/content", t.refunds), &t.ann_c).await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    assert_eq!(r.code(), "storage_changed");
    // Folders are not downloadable.
    let r = t.get(&format!("/api/items/{}/content", t.eng), &t.ann_c).await;
    assert_eq!(r.code(), "validation_failed");
}

#[sqlx::test(migrations = "./migrations")]
async fn upload_writes_storage_indexes_and_renames_on_conflict(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.upload(t.eng, &t.ann_c, &[("runbook.md", b"new runbook about payroll".to_vec()), ("data.csv", b"a,b\n1,2\n".to_vec())], "").await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json());
    let items = r.json()["items"].as_array().unwrap().clone();
    assert_eq!(items[0]["name"], "runbook (1).md");
    assert_eq!(items[0]["path"], "/Eng/runbook (1).md");
    assert_eq!(items[0]["label"]["effective"], "internal");
    assert_eq!(&t.store.get_bytes("Eng/runbook (1).md").await.unwrap()[..], b"new runbook about payroll");
    assert_eq!(t.audit_count("item.upload").await, 2);
    let r = t.get("/api/search?q=payroll", &t.ann_c).await;
    assert!(r.json()["files"].as_array().unwrap().iter().any(|f| f["name"] == "runbook (1).md"));
}

#[sqlx::test(migrations = "./migrations")]
async fn upload_errors(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.upload(t.eng, &t.ann_c, &[("runbook.md", b"x".to_vec())], "?on_conflict=fail").await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    assert_eq!(r.code(), "name_taken");
    let big = vec![b'a'; 25 * 1024 * 1024 + 10];
    let r = t.upload(t.eng, &t.ann_c, &[("big.txt", big)], "").await;
    assert_eq!(r.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(r.code(), "payload_too_large");
    let r = t.upload(t.public, &t.ann_c, &[("x.md", b"x".to_vec())], "").await;
    assert_eq!(r.code(), "forbidden", "viewers cannot upload");
    let r = t.upload(t.eng, &t.ann_c, &[("../evil.md", b"x".to_vec())], "").await;
    assert_eq!(r.status, StatusCode::CREATED, "path components are stripped from client file names");
    assert_eq!(r.json()["items"][0]["name"], "evil.md");
    let r = t.upload(t.eng, &t.ann_c, &[("..", b"x".to_vec())], "").await;
    assert_eq!(r.code(), "validation_failed");
}

#[sqlx::test(migrations = "./migrations")]
async fn create_folder_and_conflicts(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.post(&format!("/api/items/{}/folders", t.eng), &t.ann_c, json!({"name": "Q4 close"})).await;
    assert_eq!(r.status, StatusCode::CREATED);
    assert_eq!(r.json()["path"], "/Eng/Q4 close");
    assert_eq!(r.json()["file_count"], 0);
    assert!(t.store.get_bytes("Eng/Q4 close/.keep").await.is_ok());
    let r = t.post(&format!("/api/items/{}/folders", t.eng), &t.ann_c, json!({"name": "q4 CLOSE"})).await;
    assert_eq!(r.code(), "name_taken");
    let r = t.post(&format!("/api/items/{}/folders", t.eng), &t.ann_c, json!({"name": "a/b"})).await;
    assert_eq!(r.code(), "validation_failed");
    let r = t.req_h(Method::POST, &format!("/api/items/{}/folders", t.eng), Some(&t.ann_c), None, &[("content-type", "text/plain")]).await;
    assert_eq!(r.code(), "unsupported_media_type");
}

#[sqlx::test(migrations = "./migrations")]
async fn rename_file_and_folder_in_storage(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.req(Method::PATCH, &format!("/api/items/{}", t.runbook), Some(&t.ann_c), Some(json!({"name": "ops.md"}))).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["path"], "/Eng/ops.md");
    assert!(t.store.get_bytes("Eng/ops.md").await.is_ok());
    let r = t.req(Method::PATCH, &format!("/api/items/{}", t.notes), Some(&t.ann_c), Some(json!({"name": "Design"}))).await;
    assert_eq!(r.status, StatusCode::OK);
    let key: String = sqlx::query_scalar("SELECT key FROM items WHERE name = 'arch.md'").fetch_one(&t.state.db).await.unwrap();
    assert_eq!(key, "Eng/Design/arch.md");
    assert!(t.store.get_bytes("Eng/Design/arch.md").await.is_ok());
    // The file is still downloadable after the move.
    let id: uuid::Uuid = sqlx::query_scalar("SELECT id FROM items WHERE name = 'arch.md'").fetch_one(&t.state.db).await.unwrap();
    assert_eq!(t.get(&format!("/api/items/{id}/content"), &t.ann_c).await.status, StatusCode::OK);
}

#[sqlx::test(migrations = "./migrations")]
async fn rename_errors(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.req(Method::PATCH, &format!("/api/items/{}", t.runbook), Some(&t.ann_c), Some(json!({"name": "NOTES"}))).await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    assert_eq!(r.code(), "name_taken");
    let r = t.req(Method::PATCH, &format!("/api/items/{}", t.root), Some(&t.admin_c), Some(json!({"name": "x"}))).await;
    assert_eq!(r.code(), "forbidden");
    let r = t.req(Method::PATCH, &format!("/api/items/{}", t.refunds), Some(&t.ann_c), Some(json!({"name": "x.md"}))).await;
    assert_eq!(r.code(), "forbidden");
}

#[sqlx::test(migrations = "./migrations")]
async fn trash_soft_deletes_subtree(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.post("/api/items/trash", &t.ann_c, json!({"item_ids": [t.notes]})).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let live: i64 = sqlx::query_scalar("SELECT count(*) FROM items WHERE key LIKE 'Eng/Notes/%' AND deleted_at IS NULL").fetch_one(&t.state.db).await.unwrap();
    assert_eq!(live, 0);
    assert_eq!(t.get(&format!("/api/items/{}", t.notes), &t.ann_c).await.status, StatusCode::NOT_FOUND);
    assert!(t.store.get_bytes("Eng/Notes/arch.md").await.is_ok(), "bytes stay in the bucket");
    // A rescan does not resurrect trashed content.
    let s = coffer_api::scan::begin(&t.state, t.source, None).await.unwrap();
    let c = coffer_api::scan::run(&t.state, t.source, s.id, None).await.unwrap();
    assert_eq!((c.added, c.removed), (0, 0));
}

#[sqlx::test(migrations = "./migrations")]
async fn trash_is_all_or_nothing(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.post("/api/items/trash", &t.ann_c, json!({"item_ids": [t.runbook, t.refunds]})).await;
    assert_eq!(r.code(), "forbidden");
    assert_eq!(t.get(&format!("/api/items/{}", t.runbook), &t.ann_c).await.status, StatusCode::OK);
    assert_eq!(t.post("/api/items/trash", &t.admin_c, json!({"item_ids": [t.root]})).await.code(), "forbidden");
    assert_eq!(t.post("/api/items/trash", &t.admin_c, json!({"item_ids": []})).await.code(), "validation_failed");
}

#[sqlx::test(migrations = "./migrations")]
async fn set_label_with_policy_version(pool: PgPool) {
    let t = setup(pool).await;
    let v = t.policy_version().await;
    let r = t.req(Method::PUT, &format!("/api/items/{}/label", t.eng), Some(&t.admin_c), Some(json!({"label": "restricted", "if_policy_version": v}))).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json());
    assert!(r.json()["policy_version"].as_i64().unwrap() > v);
    assert_eq!(r.json()["item"]["label"]["own"], "restricted");
    assert_eq!(t.audit_count("label.set").await, 1);
    let r = t.req(Method::PUT, &format!("/api/items/{}/label", t.eng), Some(&t.admin_c), Some(json!({"label": null}))).await;
    assert_eq!(r.json()["item"]["label"]["effective"], serde_json::Value::Null);
    assert_eq!(t.audit_count("label.clear").await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn set_label_stale_and_forbidden(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.req(Method::PUT, &format!("/api/items/{}/label", t.eng), Some(&t.admin_c), Some(json!({"label": "public", "if_policy_version": 1}))).await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    assert_eq!(r.code(), "stale_policy");
    let r = t.req(Method::PUT, &format!("/api/items/{}/label", t.eng), Some(&t.ann_c), Some(json!({"label": "public"}))).await;
    assert_eq!(r.code(), "forbidden");
}
