//! Playlists: list, create from instances, get, rename, delete, add / reorder / trim /
//! telestrate / remove clips.

mod common;

use common::{expect, match_id, TestApp};
use serde_json::{json, Value};

async fn instance_ids(app: &TestApp, n: usize) -> Vec<i64> {
    let m = match_id(app, "League R7").await;
    let r = app.get(&format!("/api/matches/{m}/instances")).await;
    r.body.as_array().into_iter().flatten().filter(|i| !i["end_ms"].is_null()).filter_map(|i| i["id"].as_i64()).take(n).collect()
}

fn ids(p: &Value) -> Vec<i64> {
    p["items"].as_array().into_iter().flatten().filter_map(|i| i["id"].as_i64()).collect()
}

#[tokio::test]
async fn seeded_list_and_create() {
    let app = TestApp::authed().await;
    let r = app.get("/api/playlists").await;
    expect("GET", "/api/playlists", &r, 200);
    assert_eq!(r.body.as_array().map(Vec::len), Some(2));
    assert!(r.body.as_array().into_iter().flatten().all(|p| p["clip_count"].as_i64().unwrap_or(0) >= 3));
    expect("GET", "/api/playlists", &TestApp::new().await.get("/api/playlists").await, 401);

    let inst = instance_ids(&app, 3).await;
    let r = app.post("/api/playlists", json!({"name": "Review", "instance_ids": inst})).await;
    expect("POST", "/api/playlists", &r, 201);
    assert_eq!(r.body["items"].as_array().map(Vec::len), Some(3));
    assert_eq!(r.body["items"][0]["match_name"], "League R7 v Northside");
    assert_eq!(r.body["items"][0]["footage_available"], true);
    expect("POST", "/api/playlists", &app.post("/api/playlists", json!({"name": ""})).await, 422);
    expect("POST", "/api/playlists", &app.post("/api/playlists", json!({"name": "x", "instance_ids": [99_999_999]})).await, 422);
    let r = app.get("/api/playlists").await;
    assert_eq!(r.body[0]["name"], "Review", "most recently edited first");
}

#[tokio::test]
async fn editor_flow() {
    let app = TestApp::authed().await;
    let list = app.get("/api/playlists").await;
    let pid = list.body[0]["id"].as_i64().unwrap_or(0);
    let url = format!("/api/playlists/{pid}");
    let r = app.get(&url).await;
    expect("GET", "/api/playlists/{playlistId}", &r, 200);
    assert!(r.body["items"].as_array().into_iter().flatten().any(|i| !i["telestration"].is_null()), "seeded telestration");
    let before = ids(&r.body);
    expect("GET", "/api/playlists/{playlistId}", &app.get("/api/playlists/99999").await, 404);

    let r = app.patch(&url, json!({"name": "Renamed"})).await;
    expect("PATCH", "/api/playlists/{playlistId}", &r, 200);
    expect("PATCH", "/api/playlists/{playlistId}", &app.patch(&url, json!({"name": " "})).await, 422);
    expect("PATCH", "/api/playlists/{playlistId}", &app.patch("/api/playlists/99999", json!({"name": "x"})).await, 404);

    // Add at the front.
    let inst = instance_ids(&app, 2).await;
    let r = app.post(&format!("{url}/items"), json!({"position": 0, "items": [{"instance_id": inst[0], "title": "Opener"}, {"instance_id": inst[1]}]})).await;
    expect("POST", "/api/playlists/{playlistId}/items", &r, 200);
    assert_eq!(r.body["items"][0]["title"], "Opener");
    let positions: Vec<i64> = r.body["items"].as_array().into_iter().flatten().filter_map(|i| i["position"].as_i64()).collect();
    assert_eq!(positions, (0..positions.len() as i64).collect::<Vec<_>>());
    let r = app.post(&format!("{url}/items"), json!({"items": []})).await;
    expect("POST", "/api/playlists/{playlistId}/items", &r, 422);
    let r = app.post("/api/playlists/99999/items", json!({"items": [{"instance_id": inst[0]}]})).await;
    expect("POST", "/api/playlists/{playlistId}/items", &r, 404);

    // Reorder: reverse.
    let mut order = ids(&app.get(&url).await.body);
    order.reverse();
    let r = app.put(&format!("{url}/order"), json!({"item_ids": order})).await;
    expect("PUT", "/api/playlists/{playlistId}/order", &r, 200);
    assert_eq!(ids(&r.body), order);
    let r = app.put(&format!("{url}/order"), json!({"item_ids": before})).await;
    expect("PUT", "/api/playlists/{playlistId}/order", &r, 409);
    expect("PUT", "/api/playlists/{playlistId}/order", &app.put("/api/playlists/99999/order", json!({"item_ids": []})).await, 404);

    // Trim + telestrate a clip, then clear the drawing.
    let item = app.get(&url).await.body["items"][0].clone();
    let iid = item["id"].as_i64().unwrap_or(0);
    let (s, e) = (item["start_ms"].as_i64().unwrap_or(0), item["end_ms"].as_i64().unwrap_or(0));
    let tele = json!({"at_ms": s + 1000, "show_ms": 3000, "shapes": [{"type": "arrow", "color": "playhead", "width": 4, "points": [420, 300, 610, 220]}, {"type": "text", "color": "white", "width": 2, "points": [10, 10], "text": "Press"}]});
    let r = app.patch(&format!("/api/playlist-items/{iid}"), json!({"end_ms": e - 500, "title": "Trimmed", "telestration": tele})).await;
    expect("PATCH", "/api/playlist-items/{itemId}", &r, 200);
    assert_eq!(r.body["items"][0]["telestration"]["shapes"][1]["text"], "Press");
    assert_eq!(r.body["items"][0]["end_ms"].as_i64(), Some(e - 500));
    let r = app.patch(&format!("/api/playlist-items/{iid}"), json!({"telestration": null})).await;
    assert_eq!(r.body["items"][0]["telestration"], Value::Null);
    let bad = json!({"telestration": {"at_ms": s, "show_ms": 3000, "shapes": [{"type": "circle", "color": "white", "width": 3, "points": [1, 2]}]}});
    let r = app.patch(&format!("/api/playlist-items/{iid}"), bad).await;
    expect("PATCH", "/api/playlist-items/{itemId}", &r, 422);
    assert!(r.body["errors"]["telestration.shapes[0].width"].is_array());
    expect("PATCH", "/api/playlist-items/{itemId}", &app.patch("/api/playlist-items/99999", json!({"title": "x"})).await, 404);

    // Remove a clip: positions close the gap.
    let r = app.delete(&format!("/api/playlist-items/{iid}")).await;
    expect("DELETE", "/api/playlist-items/{itemId}", &r, 204);
    let doc = app.get(&url).await.body;
    assert_eq!(doc["items"][0]["position"], 0);
    expect("DELETE", "/api/playlist-items/{itemId}", &app.delete(&format!("/api/playlist-items/{iid}")).await, 404);

    expect("DELETE", "/api/playlists/{playlistId}", &app.delete(&url).await, 204);
    expect("DELETE", "/api/playlists/{playlistId}", &app.delete(&url).await, 404);
}
