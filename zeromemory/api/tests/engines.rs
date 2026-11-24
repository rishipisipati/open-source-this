//! Engines: status (unreachable engines reported, not errors), mode switch (RAM only), latency
//! probe (sim; one at a time; local errors), and health (public; 503 when the DB is down).

mod common;

use common::fakes;
use common::{expect, TestApp};
use serde_json::json;
use zeromemory_api::config::EngineMode;

#[tokio::test]
async fn status_reports_unreachable_engines() {
    let app = TestApp::authed().await;
    let r = app.get("/api/engines").await;
    expect("GET", "/api/engines", &r, 200);
    assert_eq!(r.body["mode"], "sim");
    assert_eq!(r.body["ollama"]["reachable"], false);
    assert!(r.body["ollama"]["error"].is_string());
    assert_eq!(r.body["voice_engine"]["reachable"], false);
    assert_eq!(r.body["voice_engine"]["tts"]["watermark"], false, "unknown engine: no watermark claimed");
    assert_eq!(r.body["selectable_models"], json!(["sim"]));
    assert_eq!(r.body["wipe_unloads_model"], true);
    let anon = TestApp { cookie: None, ..app.clone() };
    expect("GET", "/api/engines", &anon.get("/api/engines").await, 401);
}

#[tokio::test]
async fn status_with_fake_ollama_and_voice_engine() {
    let fake = fakes::start().await;
    let url = fake.url.clone();
    let mut app = TestApp::with_config(move |c| {
        c.ollama_url = url.clone();
        c.voice_engine_url = url;
        c.engine_mode = EngineMode::Local;
    })
    .await;
    app.login().await;
    let r = app.get("/api/engines").await;
    expect("GET", "/api/engines", &r, 200);
    assert_eq!(r.body["ollama"]["version"], "0.0.0-fake");
    assert_eq!(r.body["ollama"]["models"][0]["name"], fakes::MODEL);
    assert_eq!(r.body["voice_engine"]["stt"]["ready"], true);
    assert_eq!(r.body["selectable_models"], json!([fakes::MODEL]));
    let p = app.post("/api/engines/probe", json!({})).await;
    expect("POST", "/api/engines/probe", &p, 200);
    assert_eq!(p.body["mode"], "local");
    assert_eq!(p.body["model"], fakes::MODEL);
    let p = app.post("/api/engines/probe", json!({"model": "not-pulled:1b"})).await;
    expect("POST", "/api/engines/probe", &p, 422);
}

#[tokio::test]
async fn mode_switch_is_ram_only_and_validated() {
    let app = TestApp::authed().await;
    let r = app.put("/api/engines/mode", json!({"mode": "local"})).await;
    expect("PUT", "/api/engines/mode", &r, 200);
    assert_eq!(r.body["mode"], "local");
    let h = app.get("/api/health").await;
    expect("GET", "/api/health", &h, 200);
    assert_eq!(h.body["mode"], "local");
    let r = app.put("/api/engines/mode", json!({"mode": "cloud"})).await;
    expect("PUT", "/api/engines/mode", &r, 422);
    let r = app.put("/api/engines/mode", json!({})).await;
    expect("PUT", "/api/engines/mode", &r, 422);
    let anon = TestApp { cookie: None, ..app.clone() };
    expect("PUT", "/api/engines/mode", &anon.put("/api/engines/mode", json!({"mode": "sim"})).await, 401);
}

#[tokio::test]
async fn probe_sim_conflict_and_errors() {
    let app = TestApp::authed().await;
    // No body at all is allowed (requestBody required: false).
    let r = app.call(axum::http::Method::POST, "/api/engines/probe", None).await;
    expect("POST", "/api/engines/probe", &r, 200);
    assert_eq!(r.body["mode"], "sim");
    assert_eq!(r.body["model"], "sim");
    assert!(r.body["first_audio_ms"].as_u64().is_some());
    let r = app.post("/api/engines/probe", json!({"model": ""})).await;
    expect("POST", "/api/engines/probe", &r, 422);
    let r = app.post("/api/engines/probe", json!({"modle": "x"})).await;
    expect("POST", "/api/engines/probe", &r, 422);
    {
        let _held = app.state.probe.lock().await;
        let r = app.post("/api/engines/probe", json!({})).await;
        expect("POST", "/api/engines/probe", &r, 409);
    }
    app.put("/api/engines/mode", json!({"mode": "local"})).await;
    let r = app.post("/api/engines/probe", json!({})).await;
    expect("POST", "/api/engines/probe", &r, 503);
    let anon = TestApp { cookie: None, ..app.clone() };
    expect("POST", "/api/engines/probe", &anon.post("/api/engines/probe", json!({})).await, 401);
}

#[tokio::test]
async fn health_is_public_and_degrades_without_db() {
    let app = TestApp::new().await;
    let r = app.get("/api/health").await;
    expect("GET", "/api/health", &r, 200);
    assert_eq!(r.body["status"], "ok");
    assert_eq!(r.body["version"], env!("CARGO_PKG_VERSION"));
    app.pool.close().await;
    let r = app.get("/api/health").await;
    expect("GET", "/api/health", &r, 503);
    assert_eq!(r.body["db"], "down");
    assert_eq!(r.body["status"], "degraded");
}
