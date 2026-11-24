//! Personas: happy and error paths for every operation, validated against the contract.

mod common;

use common::{expect, TestApp};
use serde_json::json;

#[tokio::test]
async fn list_create_patch_delete() {
    let app = TestApp::authed().await;
    let r = app.get("/api/personas").await;
    expect("GET", "/api/personas", &r, 200);
    let names: Vec<&str> = r.body["items"].as_array().unwrap().iter().filter_map(|p| p["name"].as_str()).collect();
    assert_eq!(names, vec!["Brother Null", "Night Shift", "Sister Lethe", "The Examiner"]);
    assert!(r.body["items"].as_array().unwrap().iter().all(|p| p["greeting"].as_str().is_some_and(|g| !g.is_empty())));

    let c = app
        .post(
            "/api/personas",
            json!({"name": "  Sister Lethe II ", "system_prompt": "Listen.", "model": "llama3.2:3b", "voice_id": 1, "temperature": 0.654}),
        )
        .await;
    expect("POST", "/api/personas", &c, 201);
    assert_eq!(c.body["name"], "Sister Lethe II");
    assert_eq!(c.body["temperature"], 0.65);
    assert_eq!(c.body["expressiveness"], 0.5);
    assert_eq!(c.body["voice_name"], "Hushed");
    assert_eq!(c.body["tagline"], "");
    let id = c.body["id"].as_i64().unwrap();

    let p = app.patch(&format!("/api/personas/{id}"), json!({"voice_id": 3, "expressiveness": 1})).await;
    expect("PATCH", "/api/personas/{id}", &p, 200);
    assert_eq!(p.body["voice_name"], "Bright");
    assert_eq!(p.body["name"], "Sister Lethe II");

    let d = app.delete(&format!("/api/personas/{id}")).await;
    expect("DELETE", "/api/personas/{id}", &d, 204);
    let d = app.delete(&format!("/api/personas/{id}")).await;
    expect("DELETE", "/api/personas/{id}", &d, 404);
    let d = app.delete("/api/personas/abc").await;
    expect("DELETE", "/api/personas/{id}", &d, 404);
}

#[tokio::test]
async fn create_errors() {
    let app = TestApp::authed().await;
    let r = app.post("/api/personas", json!({"name": "", "system_prompt": "", "model": "m", "voice_id": 1, "temperature": 3})).await;
    expect("POST", "/api/personas", &r, 422);
    for f in ["name", "system_prompt", "temperature"] {
        assert!(r.body["errors"][f].is_array(), "{f}: {}", r.body);
    }
    let r = app.post("/api/personas", json!({"name": "x"})).await;
    expect("POST", "/api/personas", &r, 422);
    let r = app.post("/api/personas", json!({"name": "x", "system_prompt": "y", "model": "m", "voice_id": 1, "mood": 1})).await;
    expect("POST", "/api/personas", &r, 422);
    let r = app.post("/api/personas", json!({"name": "x", "system_prompt": "y", "model": "m", "voice_id": 9999})).await;
    expect("POST", "/api/personas", &r, 422);
    assert!(r.body["errors"]["voice_id"].is_array());
    let r = app.post("/api/personas", json!({"name": "brother null", "system_prompt": "y", "model": "m", "voice_id": 1})).await;
    expect("POST", "/api/personas", &r, 409);
    // Another user's cloned voice is not visible.
    let other = app.second_user("o@zeromemory.dev").await;
    let owner: i64 = sqlx::query_scalar("SELECT id FROM users WHERE email = 'o@zeromemory.dev'").fetch_one(&app.pool).await.unwrap();
    let vid: i64 = sqlx::query_scalar(
        "INSERT INTO voices (owner_id, kind, name, conditioning, conditioning_sha256, conditioned_by, clip_duration_ms)
         VALUES ($1, 'cloned', 'Theirs', '\\x01', decode(repeat('00', 32), 'hex'), 'sim', 6000) RETURNING id",
    )
    .bind(owner)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    let r = app.post("/api/personas", json!({"name": "x", "system_prompt": "y", "model": "m", "voice_id": vid})).await;
    expect("POST", "/api/personas", &r, 422);
    let r = other.post("/api/personas", json!({"name": "x", "system_prompt": "y", "model": "m", "voice_id": vid})).await;
    expect("POST", "/api/personas", &r, 201);
    // Limit: 100 per user.
    let admin: i64 = sqlx::query_scalar("SELECT id FROM users WHERE email = $1").bind(common::EMAIL).fetch_one(&app.pool).await.unwrap();
    sqlx::query(
        "INSERT INTO personas (owner_id, name, system_prompt, model, voice_id)
         SELECT $1, 'p' || g, 'x', 'm', 1 FROM generate_series(1, 96) g",
    )
    .bind(admin)
    .execute(&app.pool)
    .await
    .unwrap();
    let r = app.post("/api/personas", json!({"name": "one more", "system_prompt": "y", "model": "m", "voice_id": 1})).await;
    expect("POST", "/api/personas", &r, 409);
    assert!(r.body["type"].as_str().unwrap().ends_with("/limit-reached"));
    let anon = TestApp { cookie: None, ..app.clone() };
    expect("GET", "/api/personas", &anon.get("/api/personas").await, 401);
    expect("POST", "/api/personas", &anon.post("/api/personas", json!({})).await, 401);
}

#[tokio::test]
async fn patch_errors() {
    let app = TestApp::authed().await;
    let id = app.persona_id("Night Shift").await;
    let r = app.patch(&format!("/api/personas/{id}"), json!({})).await;
    expect("PATCH", "/api/personas/{id}", &r, 422);
    let r = app.patch(&format!("/api/personas/{id}"), json!({"voice_id": 4242})).await;
    expect("PATCH", "/api/personas/{id}", &r, 422);
    let r = app.patch(&format!("/api/personas/{id}"), json!({"expressiveness": -0.1})).await;
    expect("PATCH", "/api/personas/{id}", &r, 422);
    let r = app.patch(&format!("/api/personas/{id}"), json!({"name": "THE EXAMINER"})).await;
    expect("PATCH", "/api/personas/{id}", &r, 409);
    let r = app.patch("/api/personas/999999", json!({"name": "x"})).await;
    expect("PATCH", "/api/personas/{id}", &r, 404);
    let anon = TestApp { cookie: None, ..app.clone() };
    expect("PATCH", "/api/personas/{id}", &anon.patch(&format!("/api/personas/{id}"), json!({"name": "x"})).await, 401);
    expect("DELETE", "/api/personas/{id}", &anon.delete(&format!("/api/personas/{id}")).await, 401);
    // Other users' personas are invisible (404, not 403).
    let other = app.second_user("p@zeromemory.dev").await;
    expect("PATCH", "/api/personas/{id}", &other.patch(&format!("/api/personas/{id}"), json!({"name": "x"})).await, 404);
}
