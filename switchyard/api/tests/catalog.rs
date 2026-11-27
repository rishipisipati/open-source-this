//! Segments, templates (+ server preview) and guardrails: happy + error paths vs the contract.

mod common;

use common::{expect, TestApp};
use serde_json::json;

#[tokio::test]
async fn segments_list_create_update_preview() {
    let app = TestApp::authed().await;
    let r = app.get("/api/segments").await;
    expect("GET", "/api/segments", &r, 200);
    let segs = r.body.as_array().expect("array");
    assert_eq!(segs.len(), 6);
    let trial = segs.iter().find(|s| s["name"] == "Trial users").expect("trial");
    assert!(trial["profile_count"].as_i64().unwrap_or(0) > 100, "{trial}");
    expect("GET", "/api/segments", &TestApp::new().await.get("/api/segments").await, 401);

    let rules = json!({"combinator": "and", "conditions": [
        {"kind": "attribute", "attribute": "country", "operator": "eq", "value": "DE"},
        {"kind": "event_count", "event": "session_start", "operator": "gte", "count": 1, "within_days": 14}
    ]});
    let c = app.post("/api/segments", json!({"name": "Active Germany", "description": "DE, active", "rules": rules})).await;
    expect("POST", "/api/segments", &c, 201);
    let id = c.body["id"].as_i64().expect("id");
    let n = c.body["profile_count"].as_i64().unwrap_or(0);
    assert!(n > 0);
    expect("POST", "/api/segments", &app.post("/api/segments", json!({"name": "active germany", "rules": rules})).await, 409);
    let bad = app.post("/api/segments", json!({"name": "Bad", "rules": {"combinator": "and", "conditions": [
        {"kind": "attribute", "attribute": "plan", "operator": "in", "value": "pro"}]}})).await;
    expect("POST", "/api/segments", &bad, 422);
    assert!(bad.body["errors"]["rules.conditions.0.value"].is_array(), "{}", bad.body);

    let u = app.put(&format!("/api/segments/{id}"), json!({"name": "Active Germany", "description": null, "rules": {"combinator": "and", "conditions": [
        {"kind": "attribute", "attribute": "country", "operator": "eq", "value": "DE"}]}})).await;
    expect("PUT", "/api/segments/{id}", &u, 200);
    assert!(u.body["profile_count"].as_i64().unwrap_or(0) >= n);
    expect("PUT", "/api/segments/{id}", &app.put("/api/segments/9999", json!({"name": "x", "rules": rules})).await, 404);
    expect("PUT", "/api/segments/{id}", &app.put(&format!("/api/segments/{id}"), json!({"name": "", "rules": rules})).await, 422);

    let p = app.post("/api/segments/preview", json!({"rules": rules})).await;
    expect("POST", "/api/segments/preview", &p, 200);
    assert_eq!(p.body["count"].as_i64(), Some(n));
    assert_eq!(p.body["total_profiles"], 5000);
    assert_eq!(p.body["sample"].as_array().map(Vec::len), Some(10));
    assert_eq!(p.body["sample"][0]["country"], "DE");
    let p = app.post("/api/segments/preview", json!({"rules": {"combinator": "or", "conditions": []}})).await;
    expect("POST", "/api/segments/preview", &p, 422);
}

#[tokio::test]
async fn templates_crud_and_server_preview() {
    let app = TestApp::authed().await;
    let all = app.get("/api/templates").await;
    expect("GET", "/api/templates", &all, 200);
    assert_eq!(all.body.as_array().map(Vec::len), Some(10));
    let sms = app.get("/api/templates?channel=sms").await;
    expect("GET", "/api/templates", &sms, 200);
    assert!(sms.body.as_array().expect("array").iter().all(|t| t["channel"] == "sms" && t["subject"].is_null()));
    expect("GET", "/api/templates", &TestApp::new().await.get("/api/templates").await, 401);

    let c = app.post("/api/templates", json!({"name": "Hello", "channel": "email", "subject": "Hi {{ first_name }}", "body": "Body {{ plan | default: \"free\" }}"})).await;
    expect("POST", "/api/templates", &c, 201);
    let id = c.body["id"].as_i64().expect("id");
    let bad = app.post("/api/templates", json!({"name": "Broken", "channel": "email", "subject": "ok", "body": "Hi\n {{ name | shout }}"})).await;
    expect("POST", "/api/templates", &bad, 422);
    let msg = bad.body["errors"]["body"][0].as_str().unwrap_or("");
    assert!(msg.contains("Line 2, column 12") && msg.contains("unknown filter 'shout'"), "{msg}");
    let sms_subject = app.post("/api/templates", json!({"name": "S", "channel": "sms", "subject": "x", "body": "y"})).await;
    expect("POST", "/api/templates", &sms_subject, 422);
    expect("POST", "/api/templates", &app.post("/api/templates", json!({"name": "hello", "channel": "email", "subject": "s", "body": "b"})).await, 409);

    let u = app.put(&format!("/api/templates/{id}"), json!({"name": "Hello", "channel": "push", "subject": "T", "body": "B"})).await;
    expect("PUT", "/api/templates/{id}", &u, 200);
    assert_eq!(u.body["channel"], "push");
    // A template used by a journey cannot change channel.
    let used = all.body.as_array().and_then(|l| l.iter().find(|t| t["name"] == "Welcome #1")).and_then(|t| t["id"].as_i64()).expect("used");
    let r = app.put(&format!("/api/templates/{used}"), json!({"name": "Welcome #1", "channel": "sms", "subject": null, "body": "x"})).await;
    expect("PUT", "/api/templates/{id}", &r, 409);
    expect("PUT", "/api/templates/{id}", &app.put("/api/templates/9999", json!({"name": "x", "channel": "sms", "subject": null, "body": "x"})).await, 404);
    expect("PUT", "/api/templates/{id}", &app.put(&format!("/api/templates/{id}"), json!({"name": "x", "channel": "fax", "subject": null, "body": "x"})).await, 422);

    let profile = app.get("/api/profiles?page_size=1").await;
    let pid = profile.body["items"][0]["id"].as_i64().expect("pid");
    let first = profile.body["items"][0]["name"].as_str().unwrap_or("").split(' ').next().unwrap_or("").to_string();
    let p = app.post("/api/templates/preview", json!({"channel": "email", "subject": "Hi {{ first_name }}", "body": "Plan {{ plan | upcase }}", "profile_id": pid})).await;
    expect("POST", "/api/templates/preview", &p, 200);
    assert_eq!(p.body["ok"], true);
    assert_eq!(p.body["subject"], format!("Hi {first}"));
    let p = app.post("/api/templates/preview", json!({"channel": "sms", "subject": null, "body": "Hi {{ frist_name }}", "profile_id": pid})).await;
    expect("POST", "/api/templates/preview", &p, 200);
    assert_eq!(p.body["ok"], false);
    assert_eq!(p.body["errors"][0], json!({"field": "body", "line": 1, "column": 7, "message": "unknown variable 'frist_name'"}));
    expect("POST", "/api/templates/preview", &app.post("/api/templates/preview", json!({"channel": "sms", "subject": null, "body": "x", "profile_id": 999_999})).await, 404);
    expect("POST", "/api/templates/preview", &app.post("/api/templates/preview", json!({"channel": "fax", "subject": null, "body": "x", "profile_id": pid})).await, 422);
}

#[tokio::test]
async fn guardrails_get_put() {
    let app = TestApp::authed().await;
    let g = app.get("/api/guardrails").await;
    expect("GET", "/api/guardrails", &g, 200);
    assert_eq!(g.body["quiet_hours"]["start"], "22:00");
    expect("GET", "/api/guardrails", &TestApp::new().await.get("/api/guardrails").await, 401);
    let body = json!({
        "frequency_cap": {"enabled": true, "max_messages": 3, "window_hours": 48},
        "quiet_hours": {"enabled": true, "start": "21:30", "end": "07:15", "channels": ["sms"]},
        "default_timezone": "Europe/Berlin"
    });
    let p = app.put("/api/guardrails", body).await;
    expect("PUT", "/api/guardrails", &p, 200);
    assert_eq!((p.body["frequency_cap"]["max_messages"].as_i64(), p.body["quiet_hours"]["end"].as_str()), (Some(3), Some("07:15")));
    let bad = app.put("/api/guardrails", json!({
        "frequency_cap": {"enabled": true, "max_messages": 0, "window_hours": 500},
        "quiet_hours": {"enabled": true, "start": "25:00", "end": "07:00", "channels": ["sms", "sms"]},
        "default_timezone": "Mars/Base"
    })).await;
    expect("PUT", "/api/guardrails", &bad, 422);
    for k in ["frequency_cap.max_messages", "frequency_cap.window_hours", "quiet_hours.start", "quiet_hours.channels", "default_timezone"] {
        assert!(bad.body["errors"][k].is_array(), "missing {k}: {}", bad.body);
    }
}
