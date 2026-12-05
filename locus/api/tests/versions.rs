//! Version history endpoints (happy + error paths), validated against the contract.

mod common;

use common::{expect, TestApp};
use serde_json::json;

async fn graph(app: &TestApp, title: &str) -> (i64, i64) {
    let row: (i64, i64) = sqlx::query_as("SELECT id, revision FROM graphs WHERE title = $1").bind(title).fetch_one(&app.pool).await.unwrap();
    row
}

#[tokio::test]
async fn list_get_and_rename() {
    let app = TestApp::authed().await;
    let (id, _) = graph(&app, "Sine transformations").await;
    let r = app.get(&format!("/api/graphs/{id}/versions")).await;
    expect("GET", "/api/graphs/{id}/versions", &r, 200);
    let seqs: Vec<i64> = r.body.as_array().unwrap().iter().map(|v| v["seq"].as_i64().unwrap()).collect();
    assert_eq!(seqs, vec![4, 3, 2, 1], "newest first");
    assert_eq!(r.body[3]["label"], "Plain sine");
    expect("GET", "/api/graphs/{id}/versions", &app.get("/api/graphs/999999/versions").await, 404);
    let v = app.get(&format!("/api/graphs/{id}/versions/1")).await;
    expect("GET", "/api/graphs/{id}/versions/{seq}", &v, 200);
    assert_eq!(v.body["state"]["expressions"][0]["text"], "y = sin(x)");
    assert_eq!(v.body["expression_count"], 1);
    expect("GET", "/api/graphs/{id}/versions/{seq}", &app.get(&format!("/api/graphs/{id}/versions/99")).await, 404);
    expect("GET", "/api/graphs/{id}/versions/{seq}", &app.get(&format!("/api/graphs/{id}/versions/0")).await, 404);
    let url = format!("/api/graphs/{id}/versions/2");
    let r = app.patch(&url, json!({"label": "  Amplitude slider "})).await;
    expect("PATCH", "/api/graphs/{id}/versions/{seq}", &r, 200);
    assert_eq!((r.body["label"].as_str(), r.body["kind"].as_str()), (Some("Amplitude slider"), Some("manual")));
    let r = app.patch(&url, json!({"label": null})).await;
    expect("PATCH", "/api/graphs/{id}/versions/{seq}", &r, 200);
    assert!(r.body["label"].is_null());
    assert_eq!(r.body["kind"], "manual", "clearing keeps the kind");
    expect("PATCH", "/api/graphs/{id}/versions/{seq}", &app.patch(&url, json!({})).await, 422);
    expect("PATCH", "/api/graphs/{id}/versions/{seq}", &app.patch(&url, json!({"label": ""})).await, 422);
    let r = app.patch(&format!("/api/graphs/{id}/versions/77"), json!({"label": "x"})).await;
    expect("PATCH", "/api/graphs/{id}/versions/{seq}", &r, 404);
    let anon = TestApp::new().await;
    expect("GET", "/api/graphs/{id}/versions", &anon.get(&format!("/api/graphs/{id}/versions")).await, 401);
}

#[tokio::test]
async fn snapshot_and_version_limit() {
    let app = TestApp::authed().await;
    let (id, rev) = graph(&app, "Polar roses").await;
    let url = format!("/api/graphs/{id}/versions");
    let r = app.post(&url, json!({"base_revision": rev, "label": "Four petals"})).await;
    expect("POST", "/api/graphs/{id}/versions", &r, 201);
    assert_eq!((r.body["seq"].as_i64(), r.body["kind"].as_str()), (Some(1), Some("manual")));
    let r = app.post(&url, json!({"base_revision": rev})).await;
    expect("POST", "/api/graphs/{id}/versions", &r, 201);
    assert!(r.body["label"].is_null());
    let r = app.post(&url, json!({"base_revision": rev + 5})).await;
    expect("POST", "/api/graphs/{id}/versions", &r, 409);
    assert_eq!(r.body["current_revision"], rev);
    expect("POST", "/api/graphs/{id}/versions", &app.post(&url, json!({"base_revision": rev, "label": " "})).await, 422);
    expect("POST", "/api/graphs/{id}/versions", &app.post("/api/graphs/999999/versions", json!({"base_revision": 1})).await, 404);
    // 200 manual versions: snapshots answer 409 version-limit
    sqlx::query(
        "INSERT INTO graph_versions (graph_id, seq, kind, state)
         SELECT $1, s, 'manual', (SELECT state FROM graphs WHERE id = $1) FROM generate_series(3, 200) s",
    )
    .bind(id)
    .execute(&app.pool)
    .await
    .unwrap();
    sqlx::query("UPDATE graphs SET next_version_seq = 201 WHERE id = $1").bind(id).execute(&app.pool).await.unwrap();
    let r = app.post(&url, json!({"base_revision": rev})).await;
    expect("POST", "/api/graphs/{id}/versions", &r, 409);
    assert!(r.body["type"].as_str().unwrap().ends_with("version-limit"));
    // with one auto among them, the oldest auto is pruned instead
    sqlx::query("UPDATE graph_versions SET kind = 'auto' WHERE graph_id = $1 AND seq = 5").bind(id).execute(&app.pool).await.unwrap();
    let r = app.post(&url, json!({"base_revision": rev})).await;
    expect("POST", "/api/graphs/{id}/versions", &r, 201);
    let list = app.get(&url).await;
    let arr = list.body.as_array().unwrap();
    assert_eq!(arr.len(), 200);
    assert!(arr.iter().all(|v| v["seq"] != 5));
}

#[tokio::test]
async fn restore_backs_up_and_never_rewrites_history() {
    let app = TestApp::authed().await;
    let (id, rev) = graph(&app, "Find the intersections").await;
    let url = format!("/api/graphs/{id}/versions/1/restore");
    // current state equals the newest version (seq 4): no backup needed
    let r = app.post(&url, json!({"base_revision": rev})).await;
    expect("POST", "/api/graphs/{id}/versions/{seq}/restore", &r, 200);
    assert!(r.body["backup"].is_null());
    assert_eq!(r.body["graph"]["revision"], rev + 1);
    assert_eq!(r.body["graph"]["state"]["expressions"].as_array().unwrap().len(), 1);
    // now current (1 row) differs from the newest version: restoring 4 backs it up
    let r = app.post(&format!("/api/graphs/{id}/versions/4/restore"), json!({"base_revision": rev + 1})).await;
    expect("POST", "/api/graphs/{id}/versions/{seq}/restore", &r, 200);
    assert_eq!(r.body["backup"]["seq"], 5);
    assert_eq!(r.body["backup"]["label"], "Before restoring version 4");
    assert_eq!(r.body["backup"]["kind"], "auto");
    assert_eq!(r.body["graph"]["state"]["expressions"].as_array().unwrap().len(), 3);
    let r = app.post(&url, json!({"base_revision": rev})).await;
    expect("POST", "/api/graphs/{id}/versions/{seq}/restore", &r, 409);
    assert_eq!(r.body["current_revision"], rev + 2);
    let r = app.post(&format!("/api/graphs/{id}/versions/42/restore"), json!({"base_revision": rev + 2})).await;
    expect("POST", "/api/graphs/{id}/versions/{seq}/restore", &r, 404);
    let r = app.post(&url, json!({"base_revision": 0})).await;
    expect("POST", "/api/graphs/{id}/versions/{seq}/restore", &r, 422);
    let anon = TestApp::new().await;
    expect("POST", "/api/graphs/{id}/versions/{seq}/restore", &anon.post(&url, json!({"base_revision": 1})).await, 401);
}
