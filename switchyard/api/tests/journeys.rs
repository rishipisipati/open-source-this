//! Journeys: list/create/load/save/publish/status/versions/simulate, happy + error paths, all
//! validated against the contract (`expect`). The template DB carries the full demo seed.

mod common;

use axum::http::Method;
use common::{expect, TestApp};
use serde_json::{json, Value};

async fn email_template(app: &TestApp) -> i64 {
    let r = app.get("/api/templates?channel=email").await;
    expect("GET", "/api/templates", &r, 200);
    r.body[0]["id"].as_i64().expect("template id")
}

fn graph(template_id: i64) -> Value {
    json!({
        "goal": {"event": "purchase", "within_days": 7},
        "nodes": [
            {"id": "entry", "type": "entry", "title": "Signed up", "position": {"x": 0, "y": 0}, "config": {"segment_id": null, "trigger_event": "signup", "re_entry": "never"}},
            {"id": "hold", "type": "holdout", "title": "Holdout", "position": {"x": 100, "y": 0}, "config": {"percent": 20, "seed": 9}},
            {"id": "msg", "type": "message", "title": "Welcome", "position": {"x": 200, "y": 0}, "config": {"template_id": template_id}},
            {"id": "done", "type": "exit", "title": "Done", "position": {"x": 300, "y": 0}, "config": {"reason": "completed"}}
        ],
        "edges": [
            {"from": "entry", "port": "out", "to": "hold"},
            {"from": "hold", "port": "treat", "to": "msg"},
            {"from": "hold", "port": "held", "to": "done"},
            {"from": "msg", "port": "out", "to": "done"}
        ]
    })
}

#[tokio::test]
async fn list_and_load_seeded_journeys() {
    let app = TestApp::authed().await;
    let r = app.get("/api/journeys").await;
    expect("GET", "/api/journeys", &r, 200);
    let list = r.body.as_array().expect("array");
    assert_eq!(list.len(), 4);
    let live = list.iter().filter(|j| j["status"] == "live").count();
    assert_eq!(live, 3);
    let cart = list.iter().find(|j| j["name"] == "Cart abandonment").expect("cart");
    assert!(cart["entered_7d"].as_i64().unwrap_or(0) > 100, "{cart}");
    assert_eq!(cart["entered_daily"].as_array().map(Vec::len), Some(7));
    let id = list.iter().find(|j| j["name"] == "Onboarding").and_then(|j| j["id"].as_i64()).expect("id");
    let j = app.get(&format!("/api/journeys/{id}")).await;
    expect("GET", "/api/journeys/{id}", &j, 200);
    assert_eq!(j.body["validation"]["valid"], true);
    assert_eq!(j.body["versions"].as_array().map(Vec::len), Some(2), "Onboarding has v2 and v1");
    assert_eq!(j.body["versions"][0]["version"], 2);
    assert_eq!(j.body["has_unpublished_changes"], false);
    expect("GET", "/api/journeys/{id}", &app.get("/api/journeys/9999").await, 404);
    expect("GET", "/api/journeys/{id}", &app.get("/api/journeys/abc").await, 404);
    let anon = TestApp::new().await;
    expect("GET", "/api/journeys", &anon.get("/api/journeys").await, 401);
}

#[tokio::test]
async fn create_save_publish_pause_resume() {
    let app = TestApp::authed().await;
    let tid = email_template(&app).await;
    let r = app.post("/api/journeys", json!({"name": "Test flow", "graph": graph(tid)})).await;
    expect("POST", "/api/journeys", &r, 201);
    assert_eq!(r.body["status"], "draft");
    assert_eq!(r.body["validation"]["valid"], true, "{}", r.body["validation"]);
    let id = r.body["id"].as_i64().expect("id");
    let rev = r.body["revision"].as_i64().expect("rev");
    expect("POST", "/api/journeys", &app.post("/api/journeys", json!({"name": "test FLOW"})).await, 409);
    let bad = app.post("/api/journeys", json!({"name": ""})).await;
    expect("POST", "/api/journeys", &bad, 422);
    assert!(bad.body["errors"]["name"].is_array());

    // Save an invalid draft: it is stored, with issues pinned to the node.
    let mut g = graph(tid);
    g["edges"].as_array_mut().expect("edges").pop();
    let r = app.put(&format!("/api/journeys/{id}"), json!({"name": "Test flow", "graph": g, "revision": rev})).await;
    expect("PUT", "/api/journeys/{id}", &r, 200);
    assert_eq!(r.body["validation"]["valid"], false);
    let issue = &r.body["validation"]["issues"][0];
    assert_eq!((issue["code"].as_str(), issue["node_id"].as_str(), issue["port"].as_str()), (Some("port_unconnected"), Some("msg"), Some("out")));
    let rev2 = r.body["revision"].as_i64().expect("rev");
    assert_eq!(rev2, rev + 1);
    let stale = app.put(&format!("/api/journeys/{id}"), json!({"name": "Test flow", "graph": g, "revision": rev})).await;
    expect("PUT", "/api/journeys/{id}", &stale, 409);
    expect("PUT", "/api/journeys/{id}", &app.put("/api/journeys/9999", json!({"name": "x", "graph": g, "revision": 1})).await, 404);
    let mut badg = graph(tid);
    badg["nodes"][0]["id"] = json!("bad id!");
    let r = app.put(&format!("/api/journeys/{id}"), json!({"name": "Test flow", "graph": badg, "revision": rev2})).await;
    expect("PUT", "/api/journeys/{id}", &r, 422);
    assert!(r.body["errors"]["graph.nodes.0.id"].is_array(), "{}", r.body);

    // Publishing the invalid draft fails with the validation attached.
    let r = app.post(&format!("/api/journeys/{id}/publish"), json!({"revision": rev2})).await;
    expect("POST", "/api/journeys/{id}/publish", &r, 422);
    assert_eq!(r.body["validation"]["valid"], false);
    let r = app.put(&format!("/api/journeys/{id}"), json!({"name": "Test flow", "graph": graph(tid), "revision": rev2})).await;
    expect("PUT", "/api/journeys/{id}", &r, 200);
    let rev3 = r.body["revision"].as_i64().expect("rev");
    expect("POST", "/api/journeys/{id}/publish", &app.post(&format!("/api/journeys/{id}/publish"), json!({"revision": rev2})).await, 409);
    let p = app.post(&format!("/api/journeys/{id}/publish"), json!({"revision": rev3})).await;
    expect("POST", "/api/journeys/{id}/publish", &p, 201);
    assert_eq!((p.body["status"].as_str(), p.body["version"]["version"].as_i64()), (Some("live"), Some(1)));
    assert_eq!(p.body["version"]["published_by"], "Demo Admin");
    let again = app.post(&format!("/api/journeys/{id}/publish"), json!({"revision": rev3})).await;
    expect("POST", "/api/journeys/{id}/publish", &again, 409);
    expect("POST", "/api/journeys/{id}/publish", &app.post("/api/journeys/9999/publish", json!({"revision": 1})).await, 404);

    // Versions.
    let v = app.get(&format!("/api/journeys/{id}/versions/1")).await;
    expect("GET", "/api/journeys/{id}/versions/{version}", &v, 200);
    assert_eq!(v.body["node_count"], 4);
    expect("GET", "/api/journeys/{id}/versions/{version}", &app.get(&format!("/api/journeys/{id}/versions/2")).await, 404);

    // Pause / resume.
    let s = app.post(&format!("/api/journeys/{id}/status"), json!({"status": "paused"})).await;
    expect("POST", "/api/journeys/{id}/status", &s, 200);
    assert_eq!(s.body["status"], "paused");
    expect("POST", "/api/journeys/{id}/status", &app.post(&format!("/api/journeys/{id}/status"), json!({"status": "paused"})).await, 409);
    expect("POST", "/api/journeys/{id}/status", &app.post(&format!("/api/journeys/{id}/status"), json!({"status": "draft"})).await, 422);
    let s = app.post(&format!("/api/journeys/{id}/status"), json!({"status": "live"})).await;
    expect("POST", "/api/journeys/{id}/status", &s, 200);
    expect("POST", "/api/journeys/{id}/status", &app.post("/api/journeys/9999/status", json!({"status": "live"})).await, 404);
    let draft = app.post("/api/journeys", json!({"name": "Never published"})).await;
    let did = draft.body["id"].as_i64().expect("id");
    expect("POST", "/api/journeys/{id}/status", &app.post(&format!("/api/journeys/{did}/status"), json!({"status": "paused"})).await, 409);
}

#[tokio::test]
async fn simulate_real_and_simulator_sources() {
    let app = TestApp::authed().await;
    let list = app.get("/api/journeys").await;
    let id = list.body.as_array().and_then(|l| l.iter().find(|j| j["name"] == "Onboarding")).and_then(|j| j["id"].as_i64()).expect("id");
    let j = app.get(&format!("/api/journeys/{id}")).await;
    let g = j.body["graph"].clone();

    let r = app.post(&format!("/api/journeys/{id}/simulate"), json!({"graph": g, "source": {"kind": "real"}})).await;
    expect("POST", "/api/journeys/{id}/simulate", &r, 200);
    assert_eq!(r.body["ran"], true);
    let entered = r.body["totals"]["entered"].as_i64().unwrap_or(0);
    assert!(entered > 100, "{}", r.body["totals"]);
    assert_eq!(r.body["meta"]["profiles_total"], 5000);
    let hold = &r.body["holdouts"][0];
    assert_eq!(hold["treat"]["profiles"].as_i64().unwrap_or(0) + hold["held"]["profiles"].as_i64().unwrap_or(0), entered);
    assert_eq!(hold["uplift"]["method"], "newcombe_wilson");
    let edge = r.body["edges"].as_array().and_then(|e| e.iter().find(|e| e["from"] == "hold" && e["port"] == "held")).expect("edge");
    assert!(edge["share"].as_f64().unwrap_or(1.0) < 0.2);

    // Trace a profile that entered: steps explain the path.
    let pid = r.body["trace_candidates"][0]["profile_id"].as_i64().expect("candidate");
    let t = app.post(&format!("/api/journeys/{id}/simulate"), json!({"graph": g, "source": {"kind": "real"}, "trace_profile_id": pid})).await;
    expect("POST", "/api/journeys/{id}/simulate", &t, 200);
    assert_eq!(t.body["trace"]["source"], "simulated");
    assert_eq!(t.body["trace"]["steps"][0]["outcome"], "entered");
    assert_eq!(t.body["totals"], r.body["totals"], "tracing does not change counts");

    // Simulator: deterministic per seed.
    let body = json!({"graph": g, "source": {"kind": "simulator", "profiles": 800, "seed": 7}, "trace_profile_id": 3});
    let a = app.post(&format!("/api/journeys/{id}/simulate"), body.clone()).await;
    expect("POST", "/api/journeys/{id}/simulate", &a, 200);
    let b = app.post(&format!("/api/journeys/{id}/simulate"), body).await;
    assert_eq!(a.body["totals"], b.body["totals"]);
    assert_eq!(a.body["nodes"], b.body["nodes"]);
    assert_eq!(a.body["meta"]["profiles_total"], 800);
    assert_eq!(a.body["trace"]["profile_id"], 3);

    // Unrunnable graph -> ran=false; bad sizes -> 422; unknown journey -> 404.
    let empty = json!({"goal": null, "nodes": [], "edges": []});
    let r = app.post(&format!("/api/journeys/{id}/simulate"), json!({"graph": empty, "source": {"kind": "real"}})).await;
    expect("POST", "/api/journeys/{id}/simulate", &r, 200);
    assert_eq!(r.body["ran"], false);
    assert_eq!(r.body["validation"]["issues"][0]["code"], "no_entry");
    let r = app.post(&format!("/api/journeys/{id}/simulate"), json!({"graph": g, "source": {"kind": "simulator", "profiles": 5001, "seed": 1}})).await;
    expect("POST", "/api/journeys/{id}/simulate", &r, 422);
    assert!(r.body["errors"]["source.profiles"].is_array());
    let r = app.post("/api/journeys/9999/simulate", json!({"graph": g, "source": {"kind": "real"}})).await;
    expect("POST", "/api/journeys/{id}/simulate", &r, 404);
    let r = app.call(Method::POST, &format!("/api/journeys/{id}/simulate"), Some(json!({"graph": 1}))).await;
    expect("POST", "/api/journeys/{id}/simulate", &r, 422);
}
