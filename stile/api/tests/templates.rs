//! Template authoring endpoints and the starter templates' stored skills.

mod common;

use axum::http::Method;
use common::{expect, TestApp};
use serde_json::{json, Value};
use stile_api::domain::generator::{preview, skills_of, ParamSpec, Spec};

fn input() -> Value {
    json!({
        "workspace_id": 3,
        "pattern": "{a}(x + {b}) = {c}",
        "params": [
            {"name": "a", "min": 2, "max": 9, "nonzero": true},
            {"name": "b", "min": -9, "max": 9, "nonzero": true},
            {"name": "c", "min": -200, "max": 200, "nonzero": false}
        ],
        "derived": "c",
        "solution": {"min": -10, "max": 10}
    })
}

#[tokio::test]
async fn starter_templates_match_engine() {
    let app = TestApp::new().await;
    let rows: Vec<(String, Value, String, i32, i32, Vec<i64>)> =
        sqlx::query_as("SELECT pattern, params, derived, solution_min, solution_max, skill_ids FROM templates ORDER BY id")
            .fetch_all(&app.pool)
            .await
            .unwrap();
    assert_eq!(rows.len(), 12);
    for (pattern, params, derived, smin, smax, skills) in rows {
        let params: Vec<ParamSpec> = params
            .as_array()
            .unwrap()
            .iter()
            .map(|p| ParamSpec {
                name: p["name"].as_str().unwrap().into(),
                min: p["min"].as_i64().unwrap(),
                max: p["max"].as_i64().unwrap(),
                nonzero: p["nonzero"].as_bool().unwrap(),
            })
            .collect();
        let spec = Spec { pattern: pattern.clone(), params, derived, solution_min: smin.into(), solution_max: smax.into() };
        let got: Vec<i64> = skills_of(&preview(&spec, 1).unwrap()).iter().map(|s| s.id()).collect();
        assert_eq!(got, skills, "{pattern}");
    }
}

#[tokio::test]
async fn list_templates() {
    let app = TestApp::authed().await;
    let r = app.get("/api/templates").await;
    expect("GET", "/api/templates", &r, 200);
    let ws = r.body["workspaces"].as_array().unwrap();
    assert_eq!(ws.len(), 4);
    assert!(ws.iter().all(|w| w["templates"].as_array().unwrap().len() == 3));
    assert!(ws[0]["templates"][0]["problem_count"].as_i64().unwrap() > 0);
    let student = TestApp::student().await;
    expect("GET", "/api/templates", &student.get("/api/templates").await, 403);
}

#[tokio::test]
async fn create_update_delete() {
    let app = TestApp::authed().await;
    let r = app.post("/api/templates", input()).await;
    expect("POST", "/api/templates", &r, 201);
    assert_eq!(r.body["problem_count"], 0);
    assert!(r.body["skills"].as_array().unwrap().iter().any(|s| s["code"] == "distribute"));
    let id = r.body["id"].as_i64().unwrap();

    let mut bad = input();
    bad["pattern"] = json!("{a}(x + {b}) = {c} + {d}");
    let r = app.post("/api/templates", bad.clone()).await;
    expect("POST", "/api/templates", &r, 422);
    assert_eq!(r.body["errors"]["pattern"][0], "Pattern error at character 22: {d} has no range.");
    let mut narrow = input();
    narrow["solution"] = json!({"min": 1, "max": 1});
    narrow["params"][0] = json!({"name": "a", "min": 2, "max": 2, "nonzero": true});
    narrow["params"][1] = json!({"name": "b", "min": 1, "max": 1, "nonzero": true});
    let r = app.post("/api/templates", narrow).await;
    expect("POST", "/api/templates", &r, 422);
    assert!(r.body["errors"]["params"][0].as_str().unwrap().starts_with("Ranges too narrow: 1 of 5"));
    let mut ws = input();
    ws["workspace_id"] = json!(42);
    expect("POST", "/api/templates", &app.post("/api/templates", ws).await, 422);

    let mut changed = input();
    changed["pattern"] = json!("{a}(x - {b}) = {c}");
    let r = app.put(&format!("/api/templates/{id}"), changed).await;
    expect("PUT", "/api/templates/{templateId}", &r, 200);
    assert_eq!(r.body["pattern"], "{a}(x - {b}) = {c}");
    expect("PUT", "/api/templates/{templateId}", &app.put(&format!("/api/templates/{id}"), bad).await, 422);
    expect("PUT", "/api/templates/{templateId}", &app.put("/api/templates/9999", input()).await, 404);

    // Deleting a used starter template keeps its problems (template link set to null).
    let used = app.scalar("SELECT count(*) FROM problems WHERE template_id = 1").await;
    assert!(used > 0);
    expect("DELETE", "/api/templates/{templateId}", &app.call(Method::DELETE, "/api/templates/1", None).await, 204);
    assert_eq!(app.scalar("SELECT count(*) FROM problems WHERE template_id IS NULL").await, used);
    expect("DELETE", "/api/templates/{templateId}", &app.call(Method::DELETE, "/api/templates/1", None).await, 404);
    let student = TestApp::student().await;
    expect("POST", "/api/templates", &student.post("/api/templates", input()).await, 403);
    expect("PUT", "/api/templates/{templateId}", &student.put(&format!("/api/templates/{id}"), input()).await, 403);
    expect("DELETE", "/api/templates/{templateId}", &student.call(Method::DELETE, &format!("/api/templates/{id}"), None).await, 403);
}

#[tokio::test]
async fn live_preview() {
    let app = TestApp::authed().await;
    let mut req = input();
    req["seed"] = json!(3);
    let r = app.post("/api/templates/preview", req).await;
    expect("POST", "/api/templates/preview", &r, 200);
    assert_eq!(r.body["ok"], true);
    let inst = r.body["instances"].as_array().unwrap();
    assert_eq!(inst.len(), 5);
    assert_eq!(inst[0]["path"][0]["step_kind"], "distribute");
    assert!(inst[0]["path"].as_array().unwrap().last().unwrap()["display"].as_str().unwrap().starts_with("x = "));
    let again = app.post("/api/templates/preview", input()).await;
    let twice = app.post("/api/templates/preview", input()).await;
    assert_eq!(again.body, twice.body, "same seed, same instances");

    let mut bad = input();
    bad["pattern"] = json!("{a}x*x = {c}");
    let r = app.post("/api/templates/preview", bad).await;
    expect("POST", "/api/templates/preview", &r, 200);
    assert_eq!(r.body["ok"], false);
    assert_eq!(r.body["error"]["field"], "pattern");
    assert!(r.body["instances"].as_array().unwrap().is_empty());
    let r = app.post("/api/templates/preview", json!({"pattern": 3})).await;
    expect("POST", "/api/templates/preview", &r, 422);
    let student = TestApp::student().await;
    expect("POST", "/api/templates/preview", &student.post("/api/templates/preview", input()).await, 403);
}
