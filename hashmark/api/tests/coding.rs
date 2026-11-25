//! Live coding: timeline list, presses (instance / toggle / label / manual range), trim, delete,
//! matrix and sorter.

mod common;

use common::{button_id, expect, football, label_id, match_id, TestApp};
use serde_json::{json, Value};

/// A fresh simulated session on the Football window (no instances).
async fn fresh(app: &TestApp, win: &Value) -> i64 {
    let r = app.post("/api/matches", json!({"name": "Live", "kind": "sim", "seed": 5, "code_window_id": win["id"]})).await;
    r.body["id"].as_i64().unwrap_or(0)
}

#[tokio::test]
async fn timeline_list_and_filters() {
    let app = TestApp::authed().await;
    let win = football(&app).await;
    let id = match_id(&app, "Spring Cup").await;
    let r = app.get(&format!("/api/matches/{id}/instances")).await;
    expect("GET", "/api/matches/{matchId}/instances", &r, 200);
    let all = r.body.as_array().map(Vec::len).unwrap_or(0);
    assert!((230..=280).contains(&all), "{all}");
    let shot = button_id(&win, "Shot");
    let corner = button_id(&win, "Corner");
    let r = app.get(&format!("/api/matches/{id}/instances?button_id={shot}&button_id={corner}&from_ms=0&to_ms=2760000")).await;
    expect("GET", "/api/matches/{matchId}/instances", &r, 200);
    let list = r.body.as_array().cloned().unwrap_or_default();
    assert!(!list.is_empty() && list.iter().all(|i| i["button_id"] == shot || i["button_id"] == corner));
    assert!(list.windows(2).all(|w| w[0]["start_ms"].as_i64() <= w[1]["start_ms"].as_i64()));
    expect("GET", "/api/matches/{matchId}/instances", &app.get(&format!("/api/matches/{id}/instances?from_ms=-1")).await, 422);
    expect("GET", "/api/matches/{matchId}/instances", &app.get("/api/matches/99999/instances").await, 404);
}

#[tokio::test]
async fn presses_window_toggle_and_label() {
    let app = TestApp::authed().await;
    let win = football(&app).await;
    let id = fresh(&app, &win).await;
    let url = format!("/api/matches/{id}/instances");
    let (shot, home, away) = (button_id(&win, "Shot"), button_id(&win, "Possession Home"), button_id(&win, "Possession Away"));
    let right = label_id(&win, "Right");

    // Label before any instance: nothing to label.
    let r = app.post(&url, json!({"button_id": right, "t_ms": 1000})).await;
    expect("POST", "/api/matches/{matchId}/instances", &r, 409);

    let r = app.post(&url, json!({"button_id": shot, "t_ms": 762_000})).await;
    expect("POST", "/api/matches/{matchId}/instances", &r, 200);
    assert_eq!((r.body["action"].clone(), r.body["instances"][0]["start_ms"].clone(), r.body["instances"][0]["end_ms"].clone()), (json!("created"), json!(754_000), json!(766_000)));
    let shot_id = r.body["primary_id"].as_i64().unwrap_or(0);
    let r = app.post(&url, json!({"button_id": shot, "t_ms": 3_000})).await;
    assert_eq!((r.body["adjusted"].clone(), r.body["instances"][0]["start_ms"].clone()), (json!(true), json!(0)));

    // Label attaches to the given target; the same label again removes it.
    let r = app.post(&url, json!({"button_id": right, "t_ms": 763_000, "target_instance_id": shot_id})).await;
    expect("POST", "/api/matches/{matchId}/instances", &r, 200);
    assert_eq!(r.body["action"], "labelled");
    assert_eq!(r.body["instances"][0]["labels"][0]["name"], "Right");
    let r = app.post(&url, json!({"button_id": right, "t_ms": 763_500, "target_instance_id": shot_id})).await;
    assert_eq!(r.body["action"], "unlabelled");

    // Toggles: start home, start away (ends home at t), stop away.
    let r = app.post(&url, json!({"button_id": home, "t_ms": 10_000})).await;
    assert_eq!((r.body["action"].clone(), r.body["instances"][0]["end_ms"].clone()), (json!("started"), Value::Null));
    let home_id = r.body["primary_id"].clone();
    let r = app.post(&url, json!({"button_id": away, "t_ms": 25_000})).await;
    expect("POST", "/api/matches/{matchId}/instances", &r, 200);
    assert_eq!(r.body["instances"].as_array().map(Vec::len), Some(2));
    assert_eq!(r.body["instances"][1]["id"], home_id);
    assert_eq!(r.body["instances"][1]["end_ms"], 25_000);
    let r = app.post(&url, json!({"button_id": away, "t_ms": 40_000})).await;
    assert_eq!((r.body["action"].clone(), r.body["instances"][0]["end_ms"].clone()), (json!("stopped"), json!(40_000)));
    // Scrubbed back into a coded spell: an open toggle would overlap the later one.
    let r = app.post(&url, json!({"button_id": home, "t_ms": 5_000})).await;
    expect("POST", "/api/matches/{matchId}/instances", &r, 409);

    // Manual range (undo) with labels, stopping at the exclusive neighbour.
    let r = app.post(&url, json!({"button_id": home, "start_ms": 35_000, "end_ms": 60_000, "notes": "restored"})).await;
    expect("POST", "/api/matches/{matchId}/instances", &r, 200);
    assert_eq!((r.body["instances"][0]["start_ms"].clone(), r.body["adjusted"].clone()), (json!(40_000), json!(true)));
    let r = app.post(&url, json!({"button_id": shot, "start_ms": 100_000, "end_ms": 110_000, "label_ids": [right, label_id(&win, "On target")]})).await;
    assert_eq!(r.body["instances"][0]["labels"].as_array().map(Vec::len), Some(2));
    assert_eq!(r.body["instances"][0]["t_ms"], 108_000, "t = start + lead");

    // Errors.
    let r = app.post(&url, json!({"button_id": shot, "t_ms": 1, "start_ms": 0, "end_ms": 5})).await;
    expect("POST", "/api/matches/{matchId}/instances", &r, 422);
    let r = app.post(&url, json!({"button_id": shot, "start_ms": 0, "end_ms": 5000, "label_ids": [right, label_id(&win, "Left")]})).await;
    expect("POST", "/api/matches/{matchId}/instances", &r, 422);
    let r = app.post(&url, json!({"button_id": 999_999, "t_ms": 1})).await;
    expect("POST", "/api/matches/{matchId}/instances", &r, 422);
    let r = app.post("/api/matches/99999/instances", json!({"button_id": shot, "t_ms": 1})).await;
    expect("POST", "/api/matches/{matchId}/instances", &r, 404);
    // Another session's instance cannot be a label target.
    let other = match_id(&app, "Spring Cup").await;
    let foreign = app.get(&format!("/api/matches/{other}/instances")).await.body[0]["id"].clone();
    let r = app.post(&url, json!({"button_id": right, "t_ms": 1, "target_instance_id": foreign})).await;
    expect("POST", "/api/matches/{matchId}/instances", &r, 422);
}

#[tokio::test]
async fn trim_labels_notes_delete() {
    let app = TestApp::authed().await;
    let win = football(&app).await;
    let id = fresh(&app, &win).await;
    let url = format!("/api/matches/{id}/instances");
    let shot = button_id(&win, "Shot");
    let r = app.post(&url, json!({"button_id": shot, "t_ms": 20_000})).await;
    let iid = r.body["primary_id"].as_i64().unwrap_or(0);
    let r = app.patch(&format!("/api/instances/{iid}"), json!({"end_ms": 30_000, "notes": "great finish"})).await;
    expect("PATCH", "/api/instances/{instanceId}", &r, 200);
    assert_eq!((r.body["action"].clone(), r.body["adjusted"].clone(), r.body["instances"][0]["end_ms"].clone()), (json!("updated"), json!(false), json!(30_000)));
    let r = app.patch(&format!("/api/instances/{iid}"), json!({"end_ms": 99_000_000})).await;
    assert_eq!(r.body["adjusted"], true, "clamped to the footage");
    let r = app.patch(&format!("/api/instances/{iid}"), json!({"label_ids": [label_id(&win, "Left"), label_id(&win, "#9")]})).await;
    assert_eq!(r.body["instances"][0]["labels"].as_array().map(Vec::len), Some(2));
    expect("PATCH", "/api/instances/{instanceId}", &app.patch(&format!("/api/instances/{iid}"), json!({})).await, 422);
    expect("PATCH", "/api/instances/{instanceId}", &app.patch(&format!("/api/instances/{iid}"), json!({"start_ms": 40_000_000, "end_ms": 1})).await, 422);
    expect("PATCH", "/api/instances/{instanceId}", &app.patch("/api/instances/99999999", json!({"notes": ""})).await, 404);
    expect("DELETE", "/api/instances/{instanceId}", &app.delete(&format!("/api/instances/{iid}")).await, 204);
    expect("DELETE", "/api/instances/{instanceId}", &app.delete(&format!("/api/instances/{iid}")).await, 404);
}

#[tokio::test]
async fn matrix_and_sorter_explain_numbers() {
    let app = TestApp::authed().await;
    let win = football(&app).await;
    let id = match_id(&app, "Spring Cup").await;
    let r = app.get(&format!("/api/matches/{id}/matrix")).await;
    expect("GET", "/api/matches/{matchId}/matrix", &r, 200);
    let total = r.body["grand_total"]["count"].as_i64().unwrap_or(0);
    let rows: i64 = r.body["rows"].as_array().into_iter().flatten().map(|x| x["total"]["count"].as_i64().unwrap_or(0)).sum();
    assert_eq!(total, rows);
    let shot = button_id(&win, "Shot");
    let right = label_id(&win, "Right");
    let row = r.body["rows"].as_array().and_then(|a| a.iter().find(|x| x["button_id"] == shot)).cloned().unwrap_or_default();
    let cell = row["cells"].as_array().and_then(|a| a.iter().find(|c| c["label_id"] == right)).cloned().unwrap_or_default();
    expect("GET", "/api/matches/{matchId}/matrix", &app.get("/api/matches/99999/matrix").await, 404);

    // The cell clicks through to exactly its instances.
    let url = format!("/api/matches/{id}/sorter");
    let r = app.post(&url, json!({"conditions": [{"ref": "code", "id": shot}, {"join": "and", "ref": "label", "id": right}]})).await;
    expect("POST", "/api/matches/{matchId}/sorter", &r, 200);
    assert_eq!(r.body["count"], cell["count"]);
    assert_eq!(r.body["total_duration_ms"], cell["duration_ms"]);
    let blocked = label_id(&win, "Blocked");
    let r = app.post(&url, json!({"conditions": [{"ref": "code", "id": shot}, {"ref": "label", "id": right}, {"negate": true, "ref": "label", "id": blocked}], "period": 2})).await;
    assert_eq!(r.body["description"], "Shot AND Right AND NOT Blocked, 2nd half");
    let r = app.post(&url, json!({"conditions": [{"ref": "code", "id": shot}, {"negate": true, "ref": "any_label"}]})).await;
    assert_eq!(r.body["count"], row["no_label"]["count"]);
    let r = app.post(&url, json!({})).await;
    assert_eq!(r.body["count"].as_i64(), Some(total));
    let r = app.post(&url, json!({"conditions": [{"ref": "code", "id": 999_999}]})).await;
    expect("POST", "/api/matches/{matchId}/sorter", &r, 422);
    assert!(r.body["errors"]["conditions[0].id"].is_array());
    expect("POST", "/api/matches/{matchId}/sorter", &app.post("/api/matches/99999/sorter", json!({})).await, 404);
}
