//! Teacher endpoints: classes, live view, step log, heatmap, BKT params + replay, explain trace,
//! simulator. Happy and error paths, bodies validated against the contract.

mod common;

use common::{expect, TestApp, PASSWORD, STUDENT_EMAIL};
use serde_json::json;
use stile_api::http::auth::hash_new_password;

async fn student_id(app: &TestApp) -> i64 {
    sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(STUDENT_EMAIL)
        .fetch_one(&app.pool)
        .await
        .unwrap()
}

/// A second teacher with one class of their own; returns that class id.
async fn other_teacher_class(app: &TestApp) -> i64 {
    let hash = hash_new_password(PASSWORD).unwrap();
    let tid: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, name, password_hash, role) VALUES ('other@stile.dev', 'Mr. Lund', $1, 'teacher') RETURNING id",
    )
    .bind(hash)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    sqlx::query_scalar("INSERT INTO classes (name, teacher_id) VALUES ('Period 7', $1) RETURNING id")
        .bind(tid)
        .fetch_one(&app.pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn class_list() {
    let app = TestApp::authed().await;
    let r = app.get("/api/classes").await;
    expect("GET", "/api/classes", &r, 200);
    assert_eq!(r.body[0]["name"], "Period 2");
    assert_eq!(r.body[0]["student_count"], 25);
    assert_eq!(r.body[1]["student_count"], 24);
    let student = TestApp::student().await;
    expect("GET", "/api/classes", &student.get("/api/classes").await, 403);
}

#[tokio::test]
async fn live_view_has_cards_and_flags() {
    let app = TestApp::authed().await;
    let r = app.get("/api/classes/1/live").await;
    expect("GET", "/api/classes/{classId}/live", &r, 200);
    let cards = r.body["cards"].as_array().unwrap();
    assert!(!cards.is_empty() && cards.len() <= 25, "seed leaves recent activity for a handful");
    assert_eq!(r.body["counts"]["all"], cards.len());
    // Flagged first.
    let first_none = cards.iter().position(|c| c["flag"] == "none").unwrap_or(cards.len());
    assert!(cards[first_none..].iter().all(|c| c["flag"] == "none"));
    // Struggling from a bottom-out hint, idle from an old event.
    sqlx::query("UPDATE problems SET bottom_out = true, solved_at = NULL WHERE id = $1")
        .bind(cards[0]["problem_id"].as_i64().unwrap())
        .execute(&app.pool)
        .await
        .unwrap();
    let r = app.get("/api/classes/1/live").await;
    expect("GET", "/api/classes/{classId}/live", &r, 200);
    assert!(r.body["counts"]["struggling"].as_i64().unwrap() >= 1);
    let other = other_teacher_class(&app).await;
    expect("GET", "/api/classes/{classId}/live", &app.get(&format!("/api/classes/{other}/live")).await, 404);
    expect("GET", "/api/classes/{classId}/live", &app.get("/api/classes/999/live").await, 404);
    let student = TestApp::student().await;
    expect("GET", "/api/classes/{classId}/live", &student.get("/api/classes/1/live").await, 403);
}

#[tokio::test]
async fn student_step_log() {
    let app = TestApp::authed().await;
    let sid: i64 = app.scalar("SELECT min(student_id) FROM enrollments WHERE class_id = 1").await;
    let r = app.get(&format!("/api/classes/1/students/{sid}/steps?limit=20")).await;
    expect("GET", "/api/classes/{classId}/students/{studentId}/steps", &r, 200);
    let items = r.body["items"].as_array().unwrap();
    assert!(!items.is_empty() && items.len() <= 20);
    assert!(items[0]["id"].as_i64() > items[items.len() - 1]["id"].as_i64(), "newest first");
    assert!(items.iter().any(|i| i["kind"] == "step" && i["verdict"].is_string()));
    // Enrolled in Period 5, not Period 2.
    let p5: i64 = app.scalar("SELECT min(student_id) FROM enrollments WHERE class_id = 2").await;
    let r = app.get(&format!("/api/classes/1/students/{p5}/steps")).await;
    expect("GET", "/api/classes/{classId}/students/{studentId}/steps", &r, 404);
    let student = TestApp::student().await;
    let r = student.get(&format!("/api/classes/1/students/{sid}/steps")).await;
    expect("GET", "/api/classes/{classId}/students/{studentId}/steps", &r, 403);
}

#[tokio::test]
async fn heatmap() {
    let app = TestApp::authed().await;
    let r = app.get("/api/classes/1/mastery").await;
    expect("GET", "/api/classes/{classId}/mastery", &r, 200);
    assert_eq!(r.body["skills"].as_array().unwrap().len(), 8);
    let rows = r.body["students"].as_array().unwrap();
    assert_eq!(rows.len(), 25);
    assert!(rows.iter().all(|s| s["cells"].as_array().unwrap().len() == 8));
    assert!(rows.iter().any(|s| s["cells"][0]["p_l"].is_number()));
    expect("GET", "/api/classes/{classId}/mastery", &app.get("/api/classes/77/mastery").await, 404);
    let student = TestApp::student().await;
    expect("GET", "/api/classes/{classId}/mastery", &student.get("/api/classes/1/mastery").await, 403);
}

#[tokio::test]
async fn params_save_replays_the_log() {
    let app = TestApp::authed().await;
    let before = app.scalar("SELECT round(sum(p_l) * 10000)::int8 FROM mastery WHERE skill_id = 1").await;
    let r = app.put("/api/skills/1/params", json!({"p_l0": 0.05, "p_t": 0.05, "p_g": 0.3, "p_s": 0.2})).await;
    expect("PUT", "/api/skills/{skillId}/params", &r, 200);
    assert!(r.body["recompute"]["observations"].as_i64().unwrap() > 0);
    assert_eq!(r.body["skill"]["params"]["p_l0"], 0.05);
    assert_eq!(r.body["skill"]["defaults"]["p_l0"], 0.25);
    let after = app.scalar("SELECT round(sum(p_l) * 10000)::int8 FROM mastery WHERE skill_id = 1").await;
    assert_ne!(before, after, "heatmap recomputed from the same log");
    // Trace folds with the new parameters too, so it matches the heatmap cell.
    let sid = student_id(&app).await;
    let t = app.get(&format!("/api/skills/1/trace?student_id={sid}")).await;
    let cell = app.scalar(&format!("SELECT round(p_l * 10000)::int8 FROM mastery WHERE skill_id = 1 AND user_id = {sid}")).await;
    assert_eq!((t.body["p_l"].as_f64().unwrap() * 10000.0).round() as i64, cell);
    let r = app.put("/api/skills/1/params", json!({"p_l0": 0.2, "p_t": 0.1, "p_g": 0.6, "p_s": 0.5})).await;
    expect("PUT", "/api/skills/{skillId}/params", &r, 422);
    assert!(r.body["errors"]["p_g"].is_array());
    let r = app.put("/api/skills/1/params", json!({"p_l0": 1.2, "p_t": 0.1, "p_g": 0.2, "p_s": 0.1})).await;
    expect("PUT", "/api/skills/{skillId}/params", &r, 422);
    let r = app.put("/api/skills/99/params", json!({"p_l0": 0.2, "p_t": 0.1, "p_g": 0.2, "p_s": 0.1})).await;
    expect("PUT", "/api/skills/{skillId}/params", &r, 404);
    let student = TestApp::student().await;
    let r = student.put("/api/skills/1/params", json!({"p_l0": 0.2, "p_t": 0.1, "p_g": 0.2, "p_s": 0.1})).await;
    expect("PUT", "/api/skills/{skillId}/params", &r, 403);
}

#[tokio::test]
async fn explain_trace() {
    let student = TestApp::student().await;
    let sid = student_id(&student).await;
    let r = student.get("/api/skills/1/trace").await;
    expect("GET", "/api/skills/{skillId}/trace", &r, 200);
    assert_eq!(r.body["student"]["id"], sid);
    let obs = r.body["observations"].as_array().unwrap();
    assert!(!obs.is_empty());
    assert!(obs[0]["arithmetic"].as_str().unwrap().starts_with("P(L|"));
    assert_eq!(obs[0]["prior"], 0.25);
    let r = student.get(&format!("/api/skills/1/trace?student_id={sid}")).await;
    expect("GET", "/api/skills/{skillId}/trace", &r, 200);
    let r = student.get("/api/skills/1/trace?student_id=1").await;
    expect("GET", "/api/skills/{skillId}/trace", &r, 403);
    expect("GET", "/api/skills/{skillId}/trace", &student.get("/api/skills/42/trace").await, 404);

    let teacher = TestApp::authed().await;
    let r = teacher.get(&format!("/api/skills/2/trace?student_id={sid}")).await;
    expect("GET", "/api/skills/{skillId}/trace", &r, 200);
    let r = teacher.get("/api/skills/2/trace").await;
    expect("GET", "/api/skills/{skillId}/trace", &r, 422);
    let r = teacher.get("/api/skills/2/trace?student_id=abc").await;
    expect("GET", "/api/skills/{skillId}/trace", &r, 422);
    let r = teacher.get("/api/skills/2/trace?student_id=1").await;
    expect("GET", "/api/skills/{skillId}/trace", &r, 404);
}

#[tokio::test]
async fn simulator_start_tick_stop() {
    let app = TestApp::authed().await;
    let r = app.get("/api/classes/1/simulator").await;
    expect("GET", "/api/classes/{classId}/simulator", &r, 200);
    assert_eq!(r.body["running"], false);
    assert_eq!(r.body["simulated_students"], 24);
    let ticks = r.body["ticks"].as_i64().unwrap();
    let events = app.scalar("SELECT count(*) FROM step_events").await;
    let r = app.put("/api/classes/1/simulator", json!({"running": true})).await;
    expect("PUT", "/api/classes/{classId}/simulator", &r, 200);
    assert_eq!(r.body["running"], true);
    assert!(r.body["started_at"].is_string());
    tokio::time::sleep(std::time::Duration::from_millis(4600)).await;
    let r = app.put("/api/classes/1/simulator", json!({"running": false})).await;
    expect("PUT", "/api/classes/{classId}/simulator", &r, 200);
    assert_eq!(r.body["running"], false);
    assert!(r.body["ticks"].as_i64().unwrap() >= ticks + 2, "{}", r.body);
    assert!(app.scalar("SELECT count(*) FROM step_events").await > events, "simulated students acted");
    // Same path as real students: events carry verdicts and observations.
    assert!(app.scalar("SELECT count(*) FROM step_events WHERE obs_skill_id IS NOT NULL").await > 0);

    let empty: i64 = sqlx::query_scalar("INSERT INTO classes (name, teacher_id) VALUES ('Period 8', 1) RETURNING id")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let r = app.put(&format!("/api/classes/{empty}/simulator"), json!({"running": true})).await;
    expect("PUT", "/api/classes/{classId}/simulator", &r, 409);
    let r = app.put("/api/classes/1/simulator", json!({"running": "yes"})).await;
    expect("PUT", "/api/classes/{classId}/simulator", &r, 422);
    let r = app.put("/api/classes/404/simulator", json!({"running": true})).await;
    expect("PUT", "/api/classes/{classId}/simulator", &r, 404);
    expect("GET", "/api/classes/{classId}/simulator", &app.get("/api/classes/404/simulator").await, 404);
    let student = TestApp::student().await;
    expect("GET", "/api/classes/{classId}/simulator", &student.get("/api/classes/1/simulator").await, 403);
    let r = student.put("/api/classes/1/simulator", json!({"running": true})).await;
    expect("PUT", "/api/classes/{classId}/simulator", &r, 403);
}
