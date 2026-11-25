//! Code windows: list, create (document / template), get, save with versioning, archive.

mod common;

use common::{expect, football, TestApp};
use serde_json::json;

#[tokio::test]
async fn list_create_get() {
    let app = TestApp::authed().await;
    let r = app.get("/api/code-windows").await;
    expect("GET", "/api/code-windows", &r, 200);
    assert_eq!(r.body[0]["button_count"], 12);
    assert_eq!(r.body[0]["match_count"], 3);
    expect("GET", "/api/code-windows", &TestApp::new().await.get("/api/code-windows").await, 401);

    let r = app.post("/api/code-windows", json!({"name": "Football copy", "from_template": "football"})).await;
    expect("POST", "/api/code-windows", &r, 201);
    assert_eq!(r.body["buttons"].as_array().map(Vec::len), Some(12));
    assert_eq!(r.body["label_groups"].as_array().map(Vec::len), Some(3));
    let doc = json!({
        "name": "Rugby",
        "buttons": [{"name": "Tackle", "kind": "instance", "hotkey": "T", "color_token": "code-1"},
                    {"name": "Attack", "kind": "toggle", "hotkey": "A", "color_token": "code-2", "exclusive_group": "phase"}],
        "label_groups": [{"name": "Zone", "labels": [{"name": "22", "hotkey": "2", "color_token": "code-3"}]}]
    });
    let r = app.post("/api/code-windows", doc).await;
    expect("POST", "/api/code-windows", &r, 201);
    assert_eq!(r.body["buttons"][0]["lead_ms"], 5000, "default lead");
    assert_eq!(r.body["version"], 1);
    let id = r.body["id"].as_i64().unwrap_or(0);
    let bad = json!({"name": "Bad", "buttons": [
        {"name": "A", "kind": "instance", "hotkey": "J", "color_token": "code-1"},
        {"name": "B", "kind": "instance", "hotkey": "S", "color_token": "code-1"},
        {"name": "C", "kind": "instance", "hotkey": "S", "color_token": "code-1"}]});
    let r = app.post("/api/code-windows", bad).await;
    expect("POST", "/api/code-windows", &r, 422);
    assert!(r.body["errors"]["buttons[0].hotkey"].is_array());
    assert!(r.body["errors"]["buttons[2].hotkey"][0].as_str().unwrap_or("").contains("already used by B"));
    expect("POST", "/api/code-windows", &app.post("/api/code-windows", json!({"name": "x", "from_template": "hockey"})).await, 422);

    let r = app.get(&format!("/api/code-windows/{id}")).await;
    expect("GET", "/api/code-windows/{codeWindowId}", &r, 200);
    expect("GET", "/api/code-windows/{codeWindowId}", &app.get("/api/code-windows/99999").await, 404);
}

#[tokio::test]
async fn save_document_versions_and_archive() {
    let app = TestApp::authed().await;
    let mut w = football(&app).await;
    let id = w["id"].as_i64().unwrap_or(0);
    // Swap two hotkeys, drop a button, add one, rename.
    let buttons = w["buttons"].as_array_mut().expect("buttons");
    let (s, g) = (buttons[2]["hotkey"].clone(), buttons[3]["hotkey"].clone());
    buttons[2]["hotkey"] = g;
    buttons[3]["hotkey"] = s;
    buttons.remove(11);
    buttons.push(json!({"name": "Press", "kind": "instance", "hotkey": "P", "color_token": "code-5", "lead_ms": 2000, "lag_ms": 6000}));
    w["name"] = json!("Football v2");
    let r = app.put(&format!("/api/code-windows/{id}"), w.clone()).await;
    expect("PUT", "/api/code-windows/{codeWindowId}", &r, 200);
    assert_eq!(r.body["version"], 2);
    assert_eq!(r.body["buttons"][2]["hotkey"], "G");
    assert_eq!(r.body["buttons"][11]["name"], "Press");
    // Stale version.
    let r = app.put(&format!("/api/code-windows/{id}"), w.clone()).await;
    expect("PUT", "/api/code-windows/{codeWindowId}", &r, 409);
    // Hotkey clash with a label.
    let mut w2 = app.get(&format!("/api/code-windows/{id}")).await.body;
    w2["buttons"][0]["hotkey"] = json!("1");
    let r = app.put(&format!("/api/code-windows/{id}"), w2.clone()).await;
    expect("PUT", "/api/code-windows/{codeWindowId}", &r, 422);
    w2["buttons"][0]["id"] = json!(999_999);
    w2["buttons"][0]["hotkey"] = json!("H");
    let r = app.put(&format!("/api/code-windows/{id}"), w2).await;
    expect("PUT", "/api/code-windows/{codeWindowId}", &r, 422);
    assert!(r.body["errors"]["buttons[0].id"].is_array());
    expect("PUT", "/api/code-windows/{codeWindowId}", &app.put("/api/code-windows/99999", json!({"name": "x", "version": 1})).await, 404);

    // Archive: gone from the list, sessions keep their instances.
    let r = app.delete(&format!("/api/code-windows/{id}")).await;
    expect("DELETE", "/api/code-windows/{codeWindowId}", &r, 204);
    let r = app.get("/api/code-windows").await;
    assert_eq!(r.body.as_array().map(Vec::len), Some(0));
    expect("DELETE", "/api/code-windows/{codeWindowId}", &app.delete(&format!("/api/code-windows/{id}")).await, 404);
    let m = common::match_id(&app, "Spring Cup").await;
    let r = app.get(&format!("/api/matches/{m}/instances")).await;
    assert!(r.body.as_array().map(Vec::len).unwrap_or(0) > 200);
}
