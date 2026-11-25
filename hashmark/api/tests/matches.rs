//! Sessions (matches): library, create, header, patch, delete, sim frames, practice score.

mod common;

use axum::http::Method;
use common::{expect, match_id, TestApp};
use serde_json::json;

#[tokio::test]
async fn library_lists_seeded_sessions_and_filters() {
    let app = TestApp::authed().await;
    let r = app.get("/api/matches").await;
    expect("GET", "/api/matches", &r, 200);
    let items = r.body["items"].as_array().cloned().unwrap_or_default();
    assert_eq!(items.len(), 3);
    assert_eq!(items[0]["name"], "Finishing drill", "newest first");
    assert!(items.iter().filter(|m| m["sim_variant"] == "match").all(|m| m["instance_count"].as_i64().unwrap_or(0) >= 200));
    assert_eq!(r.body["limits"]["max_upload_bytes"], 2_147_483_648_u64);
    let r = app.get("/api/matches?q=harbor").await;
    expect("GET", "/api/matches", &r, 200);
    assert_eq!(r.body["items"].as_array().map(Vec::len), Some(1));
    let r = app.get("/api/matches?q=100%25_").await;
    assert_eq!(r.body["items"].as_array().map(Vec::len), Some(0), "wildcards are literal");
    let r = app.get("/api/matches?kind=video").await;
    assert_eq!(r.body["items"].as_array().map(Vec::len), Some(0));
    expect("GET", "/api/matches", &app.get("/api/matches?kind=tape").await, 422);
    let anon = TestApp::new().await;
    expect("GET", "/api/matches", &anon.get("/api/matches").await, 401);
}

#[tokio::test]
async fn create_get_patch_delete() {
    let app = TestApp::authed().await;
    let r = app.post("/api/matches", json!({"name": "Scrimmage", "kind": "sim", "sim_variant": "drill", "seed": 42})).await;
    expect("POST", "/api/matches", &r, 201);
    assert_eq!(r.body["duration_ms"], 600_000);
    assert_eq!(r.body["periods"].as_array().map(Vec::len), Some(1));
    let r = app.post("/api/matches", json!({"name": "League R8", "opponent": "Eastside", "kind": "video", "played_on": "2026-05-01"})).await;
    expect("POST", "/api/matches", &r, 201);
    assert_eq!(r.body["duration_ms"], serde_json::Value::Null);
    assert_eq!(r.body["has_video"], false);
    let vid = r.body["id"].as_i64().unwrap_or(0);
    let r = app.post("/api/matches", json!({"name": "", "kind": "sim"})).await;
    expect("POST", "/api/matches", &r, 422);
    assert!(r.body["errors"]["seed"].is_array() && r.body["errors"]["name"].is_array());
    expect("POST", "/api/matches", &app.post("/api/matches", json!({"name": "x", "kind": "sim", "seed": 4_294_967_296_i64})).await, 422);
    expect("POST", "/api/matches", &app.post("/api/matches", json!({"name": "x", "kind": "video", "code_window_id": 999})).await, 422);

    let r = app.get(&format!("/api/matches/{vid}")).await;
    expect("GET", "/api/matches/{matchId}", &r, 200);
    expect("GET", "/api/matches/{matchId}", &app.get("/api/matches/99999").await, 404);
    expect("GET", "/api/matches/{matchId}", &app.get("/api/matches/abc").await, 404);

    let r = app.patch(&format!("/api/matches/{vid}"), json!({"name": "League R8 (home)", "duration_ms": 5_400_000})).await;
    expect("PATCH", "/api/matches/{matchId}", &r, 200);
    assert_eq!(r.body["name"], "League R8 (home)");
    assert_eq!(r.body["periods"][1]["start_ms"], 2_700_000);
    let sim = match_id(&app, "Spring Cup").await;
    let r = app.patch(&format!("/api/matches/{sim}"), json!({"duration_ms": 1000})).await;
    expect("PATCH", "/api/matches/{matchId}", &r, 422);
    expect("PATCH", "/api/matches/{matchId}", &app.patch(&format!("/api/matches/{sim}"), json!({})).await, 422);
    expect("PATCH", "/api/matches/{matchId}", &app.patch("/api/matches/99999", json!({"name": "x"})).await, 404);

    let r = app.call(Method::DELETE, &format!("/api/matches/{vid}"), None).await;
    expect("DELETE", "/api/matches/{matchId}", &r, 204);
    expect("DELETE", "/api/matches/{matchId}", &app.delete(&format!("/api/matches/{vid}")).await, 404);
    // Deleting a coded session removes its instances and the playlist clips cut from it.
    expect("DELETE", "/api/matches/{matchId}", &app.delete(&format!("/api/matches/{sim}")).await, 204);
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM instances WHERE match_id = $1").bind(sim).fetch_one(&app.pool).await.unwrap();
    assert_eq!(n, 0);
}

#[tokio::test]
async fn video_duration_clamps_instances() {
    let app = TestApp::authed().await;
    let win = common::football(&app).await;
    let r = app.post("/api/matches", json!({"name": "Clip", "kind": "video", "code_window_id": win["id"]})).await;
    let id = r.body["id"].as_i64().unwrap_or(0);
    expect("PATCH", "/api/matches/{matchId}", &app.patch(&format!("/api/matches/{id}"), json!({"duration_ms": 60_000})).await, 200);
    let shot = common::button_id(&win, "Shot");
    let r = app.post(&format!("/api/matches/{id}/instances"), json!({"button_id": shot, "t_ms": 50_000})).await;
    assert_eq!(r.body["instances"][0]["end_ms"], 54_000);
    let r = app.patch(&format!("/api/matches/{id}"), json!({"duration_ms": 52_000})).await;
    expect("PATCH", "/api/matches/{matchId}", &r, 200);
    let r = app.get(&format!("/api/matches/{id}/instances")).await;
    assert_eq!(r.body[0]["end_ms"], 52_000);
}

#[tokio::test]
async fn sim_frames_window() {
    let app = TestApp::authed().await;
    let id = match_id(&app, "Spring Cup").await;
    let r = app.get(&format!("/api/matches/{id}/sim/frames?from_ms=754000&span_ms=1000")).await;
    expect("GET", "/api/matches/{matchId}/sim/frames", &r, 200);
    assert_eq!(r.body["frame_count"], 10);
    assert_eq!(r.body["positions_cm"].as_array().map(Vec::len), Some(10 * 23 * 2));
    let again = app.get(&format!("/api/matches/{id}/sim/frames?from_ms=754000&span_ms=1000")).await;
    assert_eq!(r.body, again.body, "deterministic");
    let r = app.get(&format!("/api/matches/{id}/sim/frames")).await;
    expect("GET", "/api/matches/{matchId}/sim/frames", &r, 422);
    let r = app.get(&format!("/api/matches/{id}/sim/frames?from_ms=0&span_ms=60001")).await;
    expect("GET", "/api/matches/{matchId}/sim/frames", &r, 422);
    expect("GET", "/api/matches/{matchId}/sim/frames", &app.get("/api/matches/99999/sim/frames?from_ms=0").await, 404);
    let v = app.post("/api/matches", json!({"name": "Tape", "kind": "video"})).await;
    let vid = v.body["id"].as_i64().unwrap_or(0);
    let r = app.get(&format!("/api/matches/{vid}/sim/frames?from_ms=0")).await;
    expect("GET", "/api/matches/{matchId}/sim/frames", &r, 409);
}

#[tokio::test]
async fn practice_score_is_imperfect_but_good() {
    let app = TestApp::authed().await;
    let id = match_id(&app, "Spring Cup").await;
    let r = app.get(&format!("/api/matches/{id}/practice-score")).await;
    expect("GET", "/api/matches/{matchId}/practice-score", &r, 200);
    let p = r.body["precision"].as_f64().unwrap_or(0.0);
    let rec = r.body["recall"].as_f64().unwrap_or(0.0);
    assert!((0.75..0.99).contains(&p), "precision {p}");
    assert!((0.7..0.98).contains(&rec), "recall {rec}");
    assert!(!r.body["missed"].as_array().map(Vec::is_empty).unwrap_or(true));
    assert!(!r.body["extra"].as_array().map(Vec::is_empty).unwrap_or(true));
    let wide = app.get(&format!("/api/matches/{id}/practice-score?tolerance_ms=5000")).await;
    assert!(wide.body["matched_count"].as_i64() >= r.body["matched_count"].as_i64());
    let r = app.get(&format!("/api/matches/{id}/practice-score?tolerance_ms=5")).await;
    expect("GET", "/api/matches/{matchId}/practice-score", &r, 200);
    assert_eq!(r.body["tolerance_ms"], 100, "clamped");
    let drill = match_id(&app, "Finishing drill").await;
    let r = app.get(&format!("/api/matches/{drill}/practice-score")).await;
    expect("GET", "/api/matches/{matchId}/practice-score", &r, 200);
    assert_eq!(r.body["precision"], serde_json::Value::Null);
    let v = app.post("/api/matches", json!({"name": "Tape", "kind": "video"})).await;
    let vid = v.body["id"].as_i64().unwrap_or(0);
    expect("GET", "/api/matches/{matchId}/practice-score", &app.get(&format!("/api/matches/{vid}/practice-score")).await, 409);
    expect("GET", "/api/matches/{matchId}/practice-score", &app.get("/api/matches/99999/practice-score").await, 404);
}
