//! Student solver endpoints: meta, parse, workspaces, problems, steps, hints. Happy and error
//! paths, every body validated against the contract (`expect`).

mod common;

use axum::http::Method;
use common::{expect, TestApp};
use serde_json::{json, Value};
use stile_api::domain::ideal;

#[tokio::test]
async fn meta_is_public() {
    let app = TestApp::new().await;
    let r = app.get("/api/meta").await;
    expect("GET", "/api/meta", &r, 200);
    assert_eq!(r.body["demo"], true);
}

#[tokio::test]
async fn parse_preview() {
    let app = TestApp::student().await;
    let r = app.post("/api/parse", json!({"text": "3(x-2)=2x+7"})).await;
    expect("POST", "/api/parse", &r, 200);
    assert_eq!(r.body, json!({"ok": true, "display": "3(x − 2) = 2x + 7"}));
    let r = app.post("/api/parse", json!({"text": "x*x = 4"})).await;
    expect("POST", "/api/parse", &r, 200);
    assert_eq!(r.body["ok"], false);
    assert_eq!(r.body["error"]["position"], 2);
    let r = app.post("/api/parse", json!({"text": ""})).await;
    expect("POST", "/api/parse", &r, 200);
    assert_eq!(r.body["error"]["position"], 1);
    let r = app.post("/api/parse", json!({"text": "1".repeat(201)})).await;
    expect("POST", "/api/parse", &r, 422);
    let anon = TestApp::new().await;
    expect("POST", "/api/parse", &anon.post("/api/parse", json!({"text": "x=1"})).await, 401);
}

#[tokio::test]
async fn workspaces_home() {
    let app = TestApp::student().await;
    let r = app.get("/api/workspaces").await;
    expect("GET", "/api/workspaces", &r, 200);
    let ws = r.body["workspaces"].as_array().unwrap();
    assert_eq!(ws.len(), 4);
    assert_eq!(ws[0]["code"], "one_step");
    assert_eq!(ws[3]["status"], "not_started");
    assert_eq!(ws[2]["status"], "in_progress");
    assert_eq!(r.body["current"]["workspace_name"], "Distributive property");
    let teacher = TestApp::authed().await;
    expect("GET", "/api/workspaces", &teacher.get("/api/workspaces").await, 403);
    expect("GET", "/api/workspaces", &TestApp::new().await.get("/api/workspaces").await, 401);
}

#[tokio::test]
async fn workspace_detail() {
    let app = TestApp::student().await;
    let r = app.get("/api/workspaces/3").await;
    expect("GET", "/api/workspaces/{workspaceId}", &r, 200);
    let p = &r.body["problem"];
    assert_eq!(p["solved"], false);
    assert!(p["lines"].as_array().is_some_and(|l| !l.is_empty()), "{p}");
    assert!(r.body["skills"].as_array().is_some_and(|s| s.len() == 5));
    let r = app.get("/api/workspaces/4").await;
    expect("GET", "/api/workspaces/{workspaceId}", &r, 200);
    assert!(r.body["problem"].is_null());
    expect("GET", "/api/workspaces/{workspaceId}", &app.get("/api/workspaces/99").await, 404);
    expect("GET", "/api/workspaces/{workspaceId}", &app.get("/api/workspaces/abc").await, 404);
    let teacher = TestApp::authed().await;
    expect("GET", "/api/workspaces/{workspaceId}", &teacher.get("/api/workspaces/1").await, 403);
}

async fn start(app: &TestApp, ws: i64) -> Value {
    let r = app.call(Method::POST, &format!("/api/workspaces/{ws}/problems"), None).await;
    assert!(r.status.as_u16() == 200 || r.status.as_u16() == 201, "{}", r.body);
    r.body
}

#[tokio::test]
async fn next_problem_is_idempotent_and_explains_selection() {
    let app = TestApp::student().await;
    let r = app.call(Method::POST, "/api/workspaces/4/problems", None).await;
    expect("POST", "/api/workspaces/{workspaceId}/problems", &r, 201);
    assert!(r.body["selection_reason"].as_str().unwrap().ends_with('.'));
    let again = app.call(Method::POST, "/api/workspaces/4/problems", None).await;
    expect("POST", "/api/workspaces/{workspaceId}/problems", &again, 200);
    assert_eq!(again.body["id"], r.body["id"]);
    expect("POST", "/api/workspaces/{workspaceId}/problems", &app.call(Method::POST, "/api/workspaces/9/problems", None).await, 404);
    sqlx::query("DELETE FROM templates WHERE workspace_id = 2").execute(&app.pool).await.unwrap();
    sqlx::query("UPDATE problems SET solved_at = now() WHERE workspace_id = 2").execute(&app.pool).await.unwrap();
    let r = app.call(Method::POST, "/api/workspaces/2/problems", None).await;
    expect("POST", "/api/workspaces/{workspaceId}/problems", &r, 409);
    assert!(r.body["type"].as_str().unwrap().ends_with("/no-templates"));
    let teacher = TestApp::authed().await;
    expect("POST", "/api/workspaces/{workspaceId}/problems", &teacher.call(Method::POST, "/api/workspaces/1/problems", None).await, 403);
}

#[tokio::test]
async fn solving_step_by_step_with_a_misconception() {
    let app = TestApp::student().await;
    let p = start(&app, 4).await;
    let id = p["id"].as_i64().unwrap();
    let text = p["equation"]["text"].as_str().unwrap().to_string();
    let path = ideal::path(&text).unwrap();
    let url = format!("/api/problems/{id}/steps");

    // Not equivalent first: line stays, error counted, explain shows both solutions.
    let bad = app.post(&url, json!({"line_no": 1, "text": "x = 1000"})).await;
    expect("POST", "/api/problems/{problemId}/steps", &bad, 200);
    assert_eq!(bad.body["step"]["verdict"], "rejected");
    assert!(bad.body["step"]["explain"]["text"].as_str().unwrap().starts_with("Line above is true only at x = "));
    assert_eq!(bad.body["next_line_no"], 1);
    assert_eq!(bad.body["mastery"].as_array().unwrap().len(), 1, "first event on the line is an observation");

    let mut line = 1;
    for (i, s) in path.iter().enumerate() {
        let r = app.post(&url, json!({"line_no": line, "text": s.text})).await;
        expect("POST", "/api/problems/{problemId}/steps", &r, 200);
        assert_eq!(r.body["step"]["verdict"], "accepted", "{}", r.body);
        assert_eq!(r.body["step"]["step_kind"], s.kind.code());
        line += 1;
        let last = i + 1 == path.len();
        assert_eq!(r.body["solved"], last);
        if last {
            assert!(r.body["next_reason"].as_str().is_some_and(|t| t.ends_with('.')));
        } else {
            assert!(r.body["next_reason"].is_null());
        }
        if i > 0 {
            assert!(r.body["mastery"][0]["after"].as_f64().is_some(), "first event on a fresh line is observed");
        }
    }
    let r = app.post(&url, json!({"line_no": line, "text": "x = 1"})).await;
    expect("POST", "/api/problems/{problemId}/steps", &r, 409);
    assert!(r.body["type"].as_str().unwrap().ends_with("/already-solved"));
    let errors = app.scalar(&format!("SELECT errors_count::int8 FROM problems WHERE id = {id}")).await;
    assert_eq!(errors, 1);
    let ws = app.get("/api/workspaces/4").await;
    expect("GET", "/api/workspaces/{workspaceId}", &ws, 200);
    assert_eq!(ws.body["problem"]["solved"], true);
    assert!(ws.body["problem"]["next_reason"].is_string());
}

#[tokio::test]
async fn step_errors() {
    let app = TestApp::student().await;
    let p = start(&app, 4).await;
    let id = p["id"].as_i64().unwrap();
    let url = format!("/api/problems/{id}/steps");
    let r = app.post(&url, json!({"line_no": 2, "text": "x = 1"})).await;
    expect("POST", "/api/problems/{problemId}/steps", &r, 409);
    assert!(r.body["type"].as_str().unwrap().ends_with("/stale-line"));
    let r = app.post(&url, json!({"line_no": 1, "text": "x*x = 4"})).await;
    expect("POST", "/api/problems/{problemId}/steps", &r, 422);
    assert!(r.body["errors"]["text"][0].as_str().unwrap().contains("character 2"));
    let r = app.post(&url, json!({"line_no": 1, "text": "x = 99999999999999999999"})).await;
    expect("POST", "/api/problems/{problemId}/steps", &r, 422);
    assert!(r.body["type"].as_str().unwrap().ends_with("/overflow"));
    let r = app.post(&url, json!({"line_no": 1, "text": ""})).await;
    expect("POST", "/api/problems/{problemId}/steps", &r, 422);
    // Someone else's problem is a 404.
    let other = app.scalar("SELECT min(p.id) FROM problems p JOIN users u ON u.id = p.user_id WHERE u.is_simulated").await;
    let r = app.post(&format!("/api/problems/{other}/steps"), json!({"line_no": 1, "text": "x = 1"})).await;
    expect("POST", "/api/problems/{problemId}/steps", &r, 404);
    let teacher = TestApp::authed().await;
    expect("POST", "/api/problems/{problemId}/steps", &teacher.post(&url, json!({"line_no": 1, "text": "x=1"})).await, 403);
}

#[tokio::test]
async fn misconception_message_reaches_the_student() {
    let app = TestApp::student().await;
    let p = start(&app, 4).await;
    let id = p["id"].as_i64().unwrap();
    // Replace the generated instance with a known equation (current line is the engine input).
    sqlx::query("UPDATE problems SET current_line = '3(x-2)=2x+7', equation_text = '3(x-2)=2x+7' WHERE id = $1")
        .bind(id)
        .execute(&app.pool)
        .await
        .unwrap();
    let r = app.post(&format!("/api/problems/{id}/steps"), json!({"line_no": 1, "text": "3x-2=2x+7"})).await;
    expect("POST", "/api/problems/{problemId}/steps", &r, 200);
    assert_eq!(r.body["step"]["reason"], "partial_distribution");
    assert_eq!(r.body["step"]["message"], "Multiply 3 by both terms inside the parentheses, the 2 as well as the x.");
    assert_eq!(r.body["step"]["explain"]["text"], "Line above is true only at x = 13; yours is true only at x = 9.");
    assert_eq!(r.body["mastery"][0]["skill"]["code"], "distribute");
    // Any valid path: move x right first.
    let r = app.post(&format!("/api/problems/{id}/steps"), json!({"line_no": 1, "text": "3x-6=2x+7"})).await;
    expect("POST", "/api/problems/{problemId}/steps", &r, 200);
    assert_eq!(r.body["step"]["step_kind"], "distribute");
    assert!(r.body["mastery"].as_array().unwrap().is_empty(), "not the first event on the line");
    let r = app.post(&format!("/api/problems/{id}/steps"), json!({"line_no": 2, "text": "-6 = -x + 7"})).await;
    expect("POST", "/api/problems/{problemId}/steps", &r, 200);
    assert_eq!(r.body["step"]["step_kind"], "add_x_term");
}

#[tokio::test]
async fn hints_three_levels() {
    let app = TestApp::student().await;
    let p = start(&app, 4).await;
    let id = p["id"].as_i64().unwrap();
    let url = format!("/api/problems/{id}/hints");
    let r = app.post(&url, json!({"level": 2})).await;
    expect("POST", "/api/problems/{problemId}/hints", &r, 409);
    assert!(r.body["type"].as_str().unwrap().ends_with("/hint-order"));
    let r = app.post(&url, json!({"level": 1})).await;
    expect("POST", "/api/problems/{problemId}/hints", &r, 200);
    assert!(r.body["text"].as_str().unwrap().starts_with("Goal: "));
    assert_eq!(r.body["counted"], true);
    assert_eq!(r.body["mastery"].as_array().unwrap().len(), 1);
    let r = app.post(&url, json!({"level": 2})).await;
    expect("POST", "/api/problems/{problemId}/hints", &r, 200);
    assert!(r.body["text"].as_str().unwrap().starts_with("Action: "));
    assert_eq!(r.body["counted"], false);
    let r = app.post(&url, json!({"level": 3})).await;
    expect("POST", "/api/problems/{problemId}/hints", &r, 200);
    assert!(r.body["text"].as_str().unwrap().starts_with("Next line: "));
    assert!(r.body["line"]["text"].is_string());
    let again = app.post(&url, json!({"level": 1})).await;
    expect("POST", "/api/problems/{problemId}/hints", &again, 200);
    let n = app.scalar(&format!("SELECT count(*) FROM step_events WHERE problem_id = {id} AND kind = 'hint'")).await;
    assert_eq!(n, 3, "asking again for a shown level logs nothing");
    let bottom = app.scalar(&format!("SELECT bottom_out::int::int8 FROM problems WHERE id = {id}")).await;
    assert_eq!(bottom, 1);
    let ws = app.get("/api/workspaces/4").await;
    assert_eq!(ws.body["problem"]["hints"].as_array().unwrap().len(), 3);
    expect("POST", "/api/problems/{problemId}/hints", &app.post(&url, json!({"level": 4})).await, 422);
    expect("POST", "/api/problems/{problemId}/hints", &app.post("/api/problems/999999/hints", json!({"level": 1})).await, 404);
    let teacher = TestApp::authed().await;
    expect("POST", "/api/problems/{problemId}/hints", &teacher.post(&url, json!({"level": 1})).await, 403);
}
