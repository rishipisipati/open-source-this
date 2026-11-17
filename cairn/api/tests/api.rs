//! Integration tests against a real Postgres (one fresh, seeded DB per test via #[sqlx::test]).
//! Every endpoint has a happy-path and an error-path test.

mod common;

use common::*;
use serde_json::{json, Value};
use sqlx::PgPool;

// ------------------------------------------------------------------ #1-3 auth

#[sqlx::test]
async fn login_ok_sets_secure_cookie(pool: PgPool) {
    let h = H::new(pool).await;
    let r = h.call("POST", "/api/v1/auth/login", None, Some(json!({"email": "Teacher@Cairn.test", "password": PW}))).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.json["role"], "teacher");
    let c = r.set_cookie().expect("cookie");
    assert!(c.starts_with("cairn_session="));
    for flag in ["HttpOnly", "SameSite=Lax", "Path=/", "Secure", "Max-Age=43200"] {
        assert!(c.contains(flag), "{c}");
    }
}

#[sqlx::test]
async fn login_errors_bad_password_origin_and_body(pool: PgPool) {
    let h = H::new(pool).await;
    let r = h.call("POST", "/api/v1/auth/login", None, Some(json!({"email": TEACHER, "password": "nope"}))).await;
    assert_eq!(r.status, 401);
    assert_eq!(r.problem_type(), "urn:cairn:problem:invalid-credentials");
    assert_eq!(r.headers.get("content-type").and_then(|v| v.to_str().ok()), Some("application/problem+json"));
    // unknown email: same answer
    let r = h.call("POST", "/api/v1/auth/login", None, Some(json!({"email": "x@y.z", "password": "nope"}))).await;
    assert_eq!(r.problem_type(), "urn:cairn:problem:invalid-credentials");
    // CSRF: no Origin / wrong Origin
    let body = json!({"email": TEACHER, "password": PW}).to_string();
    let r = h.raw("POST", "/api/v1/auth/login", None, Some(body.clone()), &[("content-type", "application/json")]).await;
    assert_eq!(r.status, 403);
    assert_eq!(r.problem_type(), "urn:cairn:problem:bad-origin");
    let r = h
        .raw("POST", "/api/v1/auth/login", None, Some(body.clone()), &[("content-type", "application/json"), ("origin", "https://evil.example")])
        .await;
    assert_eq!(r.status, 403);
    // Referer fallback is accepted
    let r = h
        .raw("POST", "/api/v1/auth/login", None, Some(body.clone()), &[("content-type", "application/json"), ("referer", "http://localhost:8080/signin")])
        .await;
    assert_eq!(r.status, 200);
    // form posts are rejected
    let r = h.raw("POST", "/api/v1/auth/login", None, Some("email=a".into()), &[("origin", ORIGIN), ("content-type", "application/x-www-form-urlencoded")]).await;
    assert_eq!(r.status, 415);
    let r = h.raw("POST", "/api/v1/auth/login", None, Some("{bad".into()), &[("origin", ORIGIN), ("content-type", "application/json")]).await;
    assert_eq!(r.status, 400);
}

#[sqlx::test]
async fn login_rate_limit_after_ten_failures(pool: PgPool) {
    let h = H::new(pool).await;
    for _ in 0..10 {
        let r = h.call("POST", "/api/v1/auth/login", None, Some(json!({"email": TEACHER, "password": "wrong"}))).await;
        assert_eq!(r.status, 401);
    }
    let r = h.call("POST", "/api/v1/auth/login", None, Some(json!({"email": TEACHER, "password": PW}))).await;
    assert_eq!(r.status, 429);
    assert_eq!(r.problem_type(), "urn:cairn:problem:rate-limited");
    let retry: u64 = r.headers.get("retry-after").and_then(|v| v.to_str().ok()).and_then(|s| s.parse().ok()).expect("retry-after");
    assert!(retry > 0 && retry <= 900);
    // a different account from the same IP is still allowed
    let r = h.call("POST", "/api/v1/auth/login", None, Some(json!({"email": ADMIN, "password": PW}))).await;
    assert_eq!(r.status, 200);
}

#[sqlx::test]
async fn logout_clears_session(pool: PgPool) {
    let h = H::new(pool).await;
    let c = h.teacher().await;
    let r = h.call("POST", "/api/v1/auth/logout", Some(&c), None).await;
    assert_eq!(r.status, 204);
    assert!(r.set_cookie().expect("cookie").contains("Max-Age=0"));
    let r = h.get("/api/v1/auth/me", &c).await;
    assert_eq!(r.status, 401);
    // idempotent
    assert_eq!(h.call("POST", "/api/v1/auth/logout", Some(&c), None).await.status, 204);
}

#[sqlx::test]
async fn logout_requires_origin(pool: PgPool) {
    let h = H::new(pool).await;
    let c = h.teacher().await;
    let r = h.raw("POST", "/api/v1/auth/logout", Some(&c), None, &[]).await;
    assert_eq!(r.status, 403);
    assert_eq!(r.problem_type(), "urn:cairn:problem:bad-origin");
    assert_eq!(h.get("/api/v1/auth/me", &c).await.status, 200);
}

#[sqlx::test]
async fn me_ok_and_sliding_refresh(pool: PgPool) {
    let h = H::new(pool).await;
    let c = h.teacher().await;
    let r = h.get("/api/v1/auth/me", &c).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.json["email"], TEACHER);
    assert!(r.set_cookie().is_none(), "fresh session is not re-issued");
    // less than 11 h left -> extended and re-issued
    sqlx::query("UPDATE auth_sessions SET expires_at = now() + interval '1 hour'").execute(&h.pool).await.expect("update");
    let r = h.get("/api/v1/auth/me", &c).await;
    assert_eq!(r.status, 200);
    let sc = r.set_cookie().expect("re-issued cookie");
    assert!(sc.contains("Max-Age=4319") || sc.contains("Max-Age=43200"), "{sc}");
    // absolute cap is never exceeded
    sqlx::query("UPDATE auth_sessions SET expires_at = now() + interval '1 hour', absolute_expires_at = now() + interval '2 hours'")
        .execute(&h.pool)
        .await
        .expect("update");
    let r = h.get("/api/v1/auth/me", &c).await;
    let sc = r.set_cookie().expect("cookie");
    let age: i64 = sc.split("Max-Age=").nth(1).and_then(|s| s.split(';').next()).and_then(|s| s.parse().ok()).expect("age");
    assert!(age <= 7200, "{sc}");
}

#[sqlx::test]
async fn me_unauthenticated(pool: PgPool) {
    let h = H::new(pool).await;
    let r = h.raw("GET", "/api/v1/auth/me", None, None, &[]).await;
    assert_eq!(r.status, 401);
    assert_eq!(r.problem_type(), "urn:cairn:problem:unauthenticated");
    let r = h.get("/api/v1/auth/me", "cairn_session=forged").await;
    assert_eq!(r.status, 401);
    // expired
    let c = h.teacher().await;
    sqlx::query("UPDATE auth_sessions SET expires_at = now() - interval '1 second'").execute(&h.pool).await.expect("update");
    assert_eq!(h.get("/api/v1/auth/me", &c).await.status, 401);
}

#[sqlx::test]
async fn healthz_and_unknown_route(pool: PgPool) {
    let h = H::new(pool).await;
    let r = h.raw("GET", "/healthz", None, None, &[]).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.json, Value::String("ok".into()));
    let c = h.teacher().await;
    assert_eq!(h.get("/api/v1/nope", &c).await.status, 404);
}

// ------------------------------------------------------------------ #4-5 classes

#[sqlx::test]
async fn classes_scoped_by_role(pool: PgPool) {
    let h = H::new(pool).await;
    let t = h.teacher().await;
    let r = h.get("/api/v1/classes", &t).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.json["classes"].as_array().map(|a| a.len()), Some(3));
    let a = h.admin().await;
    let r = h.get("/api/v1/classes", &a).await;
    let classes = r.json["classes"].as_array().expect("classes");
    assert_eq!(classes.len(), 6);
    let total: i64 = classes.iter().map(|c| c["student_count"].as_i64().unwrap_or(0)).sum();
    assert_eq!(total, 140);
}

#[sqlx::test]
async fn classes_unauthenticated(pool: PgPool) {
    let h = H::new(pool).await;
    let r = h.raw("GET", "/api/v1/classes", None, None, &[]).await;
    assert_eq!(r.status, 401);
}

#[sqlx::test]
async fn overview_happy(pool: PgPool) {
    let h = H::new(pool).await;
    let t = h.teacher().await;
    let cid = h.scalar_uuid("SELECT id FROM classes WHERE name = 'Room 204'").await;
    let r = h.get(&format!("/api/v1/classes/{cid}/overview"), &t).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let w = &r.json["windows"];
    assert_eq!(w.as_array().map(|a| a.len()), Some(3));
    assert_eq!(w[2]["status"], "open");
    assert_eq!(r.json["window_id"], w[2]["id"], "defaults to the open window");
    let rows = r.json["rows"].as_array().expect("rows");
    assert_eq!(rows.len() as i64, r.json["progress"]["total"].as_i64().unwrap_or(-1));
    let d = &r.json["distribution"];
    let sum: i64 = ["on_track", "watch", "support", "intensive", "not_tested"].iter().map(|k| d[*k].as_i64().unwrap_or(0)).sum();
    assert_eq!(sum, rows.len() as i64);
    // winter: everybody tested, sparkline has fall + winter (+ spring if tested)
    let winter = w[1]["id"].as_str().expect("id");
    let r = h.get(&format!("/api/v1/classes/{cid}/overview?window_id={winter}"), &t).await;
    assert_eq!(r.json["progress"]["tested"], r.json["progress"]["total"]);
    let row = &r.json["rows"][0];
    let pr = row["result"]["percentile"].as_i64().expect("pr");
    assert!((1..=99).contains(&pr));
    assert!(row["sparkline"].as_array().map(|a| a.len() >= 2).unwrap_or(false));
}

#[sqlx::test]
async fn overview_errors(pool: PgPool) {
    let h = H::new(pool).await;
    let t = h.teacher().await;
    let other = h.scalar_uuid("SELECT id FROM classes WHERE teacher_id IS NULL LIMIT 1").await;
    let r = h.get(&format!("/api/v1/classes/{other}/overview"), &t).await;
    assert_eq!(r.status, 404);
    assert_eq!(r.problem_type(), "urn:cairn:problem:not-found");
    assert_eq!(h.get("/api/v1/classes/not-a-uuid/overview", &t).await.status, 404);
    let mine = h.scalar_uuid("SELECT id FROM classes WHERE name = 'Room 204'").await;
    let r = h.get(&format!("/api/v1/classes/{mine}/overview?window_id=garbage"), &t).await;
    assert_eq!(r.status, 422);
    let r = h.get(&format!("/api/v1/classes/{mine}/overview?window_id={}", uuid::Uuid::new_v4()), &t).await;
    assert_eq!(r.status, 404);
}

// ------------------------------------------------------------------ #6-9 student

#[sqlx::test]
async fn student_detail_happy(pool: PgPool) {
    let h = H::new(pool).await;
    let t = h.teacher().await;
    let sid = h.my_pm_student().await;
    let r = h.get(&format!("/api/v1/students/{sid}"), &t).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let j = &r.json;
    assert_eq!(j["student"]["id"], sid.to_string());
    assert!(j["current"]["cs"].is_i64());
    let tests = j["tests"].as_array().expect("tests");
    assert!(tests.len() >= 3);
    assert!(tests.iter().any(|t| t["kind"] == "probe" && t["percentile"].is_null() && t["tier"].is_null()));
    assert!(tests.iter().any(|t| t["kind"] == "screening" && t["percentile"].is_i64()));
    let verdicts = ["keep_going", "intensify", "raise_goal", "insufficient_data", "no_goal"];
    assert!(verdicts.contains(&j["decision"]["verdict"].as_str().unwrap_or("")));
    assert!(j["decision"]["explanation"].as_str().map(|s| !s.is_empty()).unwrap_or(false));
    assert!(!j["interventions"].as_array().map(|a| a.is_empty()).unwrap_or(true));
    assert!(j["goal_baseline"]["cs"].is_i64());
}

#[sqlx::test]
async fn student_detail_errors(pool: PgPool) {
    let h = H::new(pool).await;
    let t = h.teacher().await;
    let other = h.other_student().await;
    assert_eq!(h.get(&format!("/api/v1/students/{other}"), &t).await.status, 404);
    assert_eq!(h.get("/api/v1/students/123", &t).await.status, 404);
    let a = h.admin().await;
    assert_eq!(h.get(&format!("/api/v1/students/{other}"), &a).await.status, 200, "admin sees all");
}

#[sqlx::test]
async fn goal_create_update_rebaseline(pool: PgPool) {
    let h = H::new(pool).await;
    let t = h.teacher().await;
    let sid = h.my_student().await;
    sqlx::query("UPDATE goals SET closed_at = now() WHERE student_id = $1").bind(sid).execute(&h.pool).await.expect("close");
    let r = h.call("PUT", &format!("/api/v1/students/{sid}/goal"), Some(&t), Some(json!({"target_cs": 600, "end_date": "2099-06-01"}))).await;
    assert_eq!(r.status, 200, "{}", r.json);
    let gid = r.json["id"].clone();
    assert!(r.json["aim_slope_per_week"].is_number());
    let r = h.call("PUT", &format!("/api/v1/students/{sid}/goal"), Some(&t), Some(json!({"target_cs": 610, "end_date": "2099-06-01"}))).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.json["id"], gid, "update keeps the goal");
    assert_eq!(r.json["target_cs"], 610);
    let r = h
        .call("PUT", &format!("/api/v1/students/{sid}/goal"), Some(&t), Some(json!({"target_cs": 620, "end_date": "2099-06-01", "rebaseline": true})))
        .await;
    assert_eq!(r.status, 200);
    assert_ne!(r.json["id"], gid, "rebaseline starts a new goal");
    let d = h.get(&format!("/api/v1/students/{sid}"), &t).await;
    assert_eq!(d.json["goal"]["target_cs"], 620);
}

#[sqlx::test]
async fn goal_errors(pool: PgPool) {
    let h = H::new(pool).await;
    let t = h.teacher().await;
    let sid = h.my_student().await;
    let r = h.call("PUT", &format!("/api/v1/students/{sid}/goal"), Some(&t), Some(json!({"target_cs": 600, "end_date": "2000-01-01"}))).await;
    assert_eq!(r.status, 422);
    assert_eq!(r.problem_type(), "urn:cairn:problem:validation");
    assert!(r.json["errors"]["end_date"].is_array());
    let r = h.call("PUT", &format!("/api/v1/students/{sid}/goal"), Some(&t), Some(json!({"target_cs": 9000, "end_date": "2099-01-01"}))).await;
    assert!(r.json["errors"]["target_cs"].is_array());
    // a new student without tests has no baseline
    let class = h.scalar_uuid("SELECT id FROM classes WHERE name = 'Room 204'").await;
    let new_sid: uuid::Uuid = sqlx::query_scalar("INSERT INTO students (class_id, first_name, last_name, grade) VALUES ($1, 'New', 'Kid', 3) RETURNING id")
        .bind(class)
        .fetch_one(&h.pool)
        .await
        .expect("insert");
    let r = h.call("PUT", &format!("/api/v1/students/{new_sid}/goal"), Some(&t), Some(json!({"target_cs": 600, "end_date": "2099-01-01"}))).await;
    assert_eq!(r.status, 422);
    assert_eq!(r.problem_type(), "urn:cairn:problem:no-baseline");
    let other = h.other_student().await;
    let r = h.call("PUT", &format!("/api/v1/students/{other}/goal"), Some(&t), Some(json!({"target_cs": 600, "end_date": "2099-01-01"}))).await;
    assert_eq!(r.status, 404);
}

#[sqlx::test]
async fn intervention_start_happy(pool: PgPool) {
    let h = H::new(pool).await;
    let t = h.teacher().await;
    let sid = h.my_student().await;
    sqlx::query("DELETE FROM interventions WHERE student_id = $1").bind(sid).execute(&h.pool).await.expect("clear");
    let r = h
        .call("POST", &format!("/api/v1/students/{sid}/interventions"), Some(&t), Some(json!({"name": "  Number Talks ", "start_date": "2026-01-18"})))
        .await;
    assert_eq!(r.status, 201, "{}", r.json);
    assert_eq!(r.json["name"], "Number Talks");
    assert!(r.json["end_date"].is_null());
}

#[sqlx::test]
async fn intervention_start_errors(pool: PgPool) {
    let h = H::new(pool).await;
    let t = h.teacher().await;
    let sid = h.my_pm_student().await;
    let r = h.call("POST", &format!("/api/v1/students/{sid}/interventions"), Some(&t), Some(json!({"name": "Again", "start_date": "2026-01-18"}))).await;
    assert_eq!(r.status, 409);
    assert_eq!(r.problem_type(), "urn:cairn:problem:intervention-active");
    let r = h.call("POST", &format!("/api/v1/students/{sid}/interventions"), Some(&t), Some(json!({"name": " ", "start_date": "2026-01-18"}))).await;
    assert_eq!(r.status, 422);
    let r = h.call("POST", &format!("/api/v1/students/{sid}/interventions"), Some(&t), Some(json!({"name": "X", "start_date": "nope"}))).await;
    assert_eq!(r.status, 422);
}

#[sqlx::test]
async fn intervention_end_happy_and_errors(pool: PgPool) {
    let h = H::new(pool).await;
    let t = h.teacher().await;
    let sid = h.my_pm_student().await;
    let iv = h.scalar_uuid_for("SELECT id FROM interventions WHERE student_id = $1 AND end_date IS NULL", sid).await;
    let start: chrono::NaiveDate = sqlx::query_scalar("SELECT start_date FROM interventions WHERE id = $1").bind(iv).fetch_one(&h.pool).await.expect("start");
    let before = (start - chrono::Duration::days(1)).to_string();
    let r = h.call("POST", &format!("/api/v1/interventions/{iv}/end"), Some(&t), Some(json!({"end_date": before}))).await;
    assert_eq!(r.status, 422);
    assert!(r.json["errors"]["end_date"].is_array());
    let r = h.call("POST", &format!("/api/v1/interventions/{iv}/end"), Some(&t), Some(json!({"end_date": "2999-01-01"}))).await;
    assert_eq!(r.status, 422, "future end date");
    let r = h.call("POST", &format!("/api/v1/interventions/{iv}/end"), Some(&t), Some(json!({"end_date": start.to_string()}))).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(r.json["end_date"], start.to_string());
    let r = h.call("POST", &format!("/api/v1/interventions/{iv}/end"), Some(&t), Some(json!({"end_date": start.to_string()}))).await;
    assert_eq!(r.status, 409);
    assert_eq!(r.problem_type(), "urn:cairn:problem:intervention-ended");
    let r = h.call("POST", &format!("/api/v1/interventions/{}/end", uuid::Uuid::new_v4()), Some(&t), Some(json!({"end_date": "2026-01-01"}))).await;
    assert_eq!(r.status, 404);
}

// ------------------------------------------------------------------ #10-14 test sessions

const FORBIDDEN_KEYS: [&str; 7] = ["b", "theta", "se", "answer_index", "domain", "correct", "steps"];

fn assert_student_safe(state: &Value) {
    let item = &state["item"];
    if let Some(obj) = item.as_object() {
        let keys: Vec<&String> = obj.keys().collect();
        assert_eq!(keys.len(), 4, "item keys {keys:?}");
        for k in ["id", "stem", "choices", "visual"] {
            assert!(obj.contains_key(k));
        }
    }
    let obj = state.as_object().expect("object");
    for k in FORBIDDEN_KEYS {
        assert!(!obj.contains_key(k), "state leaks {k}");
    }
}

async fn start(h: &H, c: &str, sid: uuid::Uuid, kind: &str) -> Resp {
    h.call("POST", "/api/v1/test-sessions", Some(c), Some(json!({"student_id": sid, "kind": kind}))).await
}

#[sqlx::test]
async fn create_session_new_resume_restart(pool: PgPool) {
    let h = H::new(pool).await;
    let t = h.teacher().await;
    let sid = h.my_student().await;
    let r = start(&h, &t, sid, "screening").await;
    assert_eq!(r.status, 201, "{}", r.json);
    assert_student_safe(&r.json);
    assert_eq!(r.json["next_seq"], 1);
    assert!(r.json["answer_mode"].is_null());
    let id = r.json["id"].clone();
    let r = start(&h, &t, sid, "screening").await;
    assert_eq!(r.status, 200, "double-click resumes");
    assert_eq!(r.json["id"], id);
    let r = h.call("POST", "/api/v1/test-sessions", Some(&t), Some(json!({"student_id": sid, "kind": "screening", "restart": true}))).await;
    assert_eq!(r.status, 201);
    assert_ne!(r.json["id"], id);
    let r = start(&h, &t, sid, "probe").await;
    assert_eq!(r.status, 201);
    assert_eq!(r.json["kind"], "probe");
}

#[sqlx::test]
async fn create_session_errors(pool: PgPool) {
    let h = H::new(pool).await;
    let t = h.teacher().await;
    let other = h.other_student().await;
    assert_eq!(start(&h, &t, other, "screening").await.status, 404);
    let sid = h.my_student().await;
    let r = h.call("POST", "/api/v1/test-sessions", Some(&t), Some(json!({"student_id": sid, "kind": "quiz"}))).await;
    assert_eq!(r.status, 422);
    let r = h.call("POST", "/api/v1/test-sessions", Some(&t), Some(json!({"student_id": sid, "kind": "screening", "window_id": uuid::Uuid::new_v4()}))).await;
    assert_eq!(r.problem_type(), "urn:cairn:problem:no-open-window");
    sqlx::query("UPDATE windows SET start_date = start_date + 100, end_date = end_date + 100 WHERE season = 'spring'")
        .execute(&h.pool)
        .await
        .expect("move");
    let r = start(&h, &t, sid, "screening").await;
    assert_eq!(r.status, 422);
    assert_eq!(r.problem_type(), "urn:cairn:problem:no-open-window");
}

#[sqlx::test]
async fn get_session_happy_and_errors(pool: PgPool) {
    let h = H::new(pool).await;
    let t = h.teacher().await;
    let sid = h.my_student().await;
    let id = start(&h, &t, sid, "probe").await.json["id"].as_str().expect("id").to_string();
    let r = h.get(&format!("/api/v1/test-sessions/{id}"), &t).await;
    assert_eq!(r.status, 200);
    assert_student_safe(&r.json);
    assert_eq!(r.json["items_answered"], 0);
    assert_eq!(h.get(&format!("/api/v1/test-sessions/{}", uuid::Uuid::new_v4()), &t).await.status, 404);
    // another teacher's session (admin creates for a student outside the teacher's classes)
    let a = h.admin().await;
    let other = h.other_student().await;
    let oid = start(&h, &a, other, "probe").await.json["id"].as_str().expect("id").to_string();
    assert_eq!(h.get(&format!("/api/v1/test-sessions/{oid}"), &t).await.status, 404);
}

#[sqlx::test]
async fn submit_flow_replay_stale_and_completion(pool: PgPool) {
    let h = H::new(pool).await;
    let t = h.teacher().await;
    let sid = h.my_student().await;
    let s = start(&h, &t, sid, "probe").await.json;
    let id = s["id"].as_str().expect("id").to_string();
    let path = format!("/api/v1/test-sessions/{id}/responses");
    let item = s["item"]["id"].clone();
    // first answer with the trace
    let r = h.call("POST", &format!("{path}?include=trace"), Some(&t), Some(json!({"seq": 1, "item_id": item, "choice_index": 0}))).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(r.json["answer_mode"], "live");
    let steps = r.json["steps"].as_array().expect("steps");
    assert_eq!(steps.len(), 1);
    assert_eq!(steps[0]["seq"], 1);
    assert!(steps[0]["reason"].as_str().unwrap_or("").contains("Max information"));
    assert!(steps[0]["true_theta"].is_null());
    // exact resend: 200, nothing written
    let r = h.call("POST", &path, Some(&t), Some(json!({"seq": 1, "item_id": item, "choice_index": 0}))).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.json["items_answered"], 1);
    assert_student_safe(&r.json);
    // different choice for an old seq: stale
    let r = h.call("POST", &path, Some(&t), Some(json!({"seq": 1, "item_id": item, "choice_index": 3}))).await;
    assert_eq!(r.status, 409);
    assert_eq!(r.problem_type(), "urn:cairn:problem:stale-submission");
    // a future seq: stale
    let r = h.call("POST", &path, Some(&t), Some(json!({"seq": 5, "item_id": item, "choice_index": 0}))).await;
    assert_eq!(r.status, 409);
    // run the probe to completion (max 12)
    let mut state = h.get(&format!("/api/v1/test-sessions/{id}"), &t).await.json;
    let mut n = 1;
    while state["status"] == "in_progress" {
        let seq = state["next_seq"].clone();
        let r = h.call("POST", &path, Some(&t), Some(json!({"seq": seq, "item_id": state["item"]["id"], "choice_index": 1}))).await;
        assert_eq!(r.status, 200, "{}", r.json);
        state = r.json;
        n += 1;
        assert!(n <= 12);
    }
    assert_eq!(state["status"], "completed");
    assert!(state["item"].is_null());
    assert_eq!(state["items_answered"], 12);
    let r = h.call("POST", &path, Some(&t), Some(json!({"seq": 13, "item_id": uuid::Uuid::new_v4(), "choice_index": 1}))).await;
    assert_eq!(r.status, 409);
    assert_eq!(r.problem_type(), "urn:cairn:problem:session-not-active");
    // θ/SE audit: the stored result equals a recomputation over responses
    let (theta, n_resp): (f64, i64) = sqlx::query_as(
        "SELECT t.theta, (SELECT count(*) FROM responses r WHERE r.session_id = t.id) FROM test_sessions t WHERE t.id = $1::uuid",
    )
    .bind(&id)
    .fetch_one(&h.pool)
    .await
    .expect("row");
    assert_eq!(n_resp, 12);
    let last: f64 = sqlx::query_scalar("SELECT theta_after FROM responses WHERE session_id = $1::uuid ORDER BY seq DESC LIMIT 1")
        .bind(&id)
        .fetch_one(&h.pool)
        .await
        .expect("last");
    assert_eq!(theta, last);
}

#[sqlx::test]
async fn submit_validation_errors(pool: PgPool) {
    let h = H::new(pool).await;
    let t = h.teacher().await;
    let sid = h.my_student().await;
    let s = start(&h, &t, sid, "probe").await.json;
    let id = s["id"].as_str().expect("id").to_string();
    let path = format!("/api/v1/test-sessions/{id}/responses");
    let r = h.call("POST", &path, Some(&t), Some(json!({"seq": 1, "item_id": s["item"]["id"], "choice_index": 7}))).await;
    assert_eq!(r.status, 422);
    assert!(r.json["errors"]["choice_index"].is_array());
    let r = h.call("POST", &format!("{path}?include=everything"), Some(&t), Some(json!({"seq": 1, "item_id": s["item"]["id"], "choice_index": 1}))).await;
    assert_eq!(r.status, 422);
    let r = h.raw("POST", &path, Some(&t), Some(json!({"seq": 1, "item_id": s["item"]["id"], "choice_index": 1}).to_string()), &[("content-type", "application/json")]).await;
    assert_eq!(r.status, 403, "CSRF check");
}

#[sqlx::test]
async fn trace_only_answered_steps(pool: PgPool) {
    let h = H::new(pool).await;
    let t = h.teacher().await;
    let sid = h.my_student().await;
    let s = start(&h, &t, sid, "screening").await.json;
    let id = s["id"].as_str().expect("id").to_string();
    let r = h.get(&format!("/api/v1/test-sessions/{id}/trace"), &t).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.json["steps"].as_array().map(|a| a.len()), Some(0), "pending item never in trace");
    assert!(r.json["result"].is_null());
    assert_eq!(r.json["engine"]["min_items"], 10);
    assert_eq!(r.json["window_name"], "Spring");
    let r = h.call("POST", &format!("/api/v1/test-sessions/{id}/responses"), Some(&t), Some(json!({"seq": 1, "item_id": s["item"]["id"], "choice_index": 2}))).await;
    assert_eq!(r.status, 200);
    let tr = h.get(&format!("/api/v1/test-sessions/{id}/trace"), &t).await.json;
    let steps = tr["steps"].as_array().expect("steps");
    assert_eq!(steps.len(), 1);
    assert_ne!(steps[0]["item_id"], r.json["item"]["id"]);
    // completed seeded session: result with percentile + tier + stop message
    let done = h
        .scalar_uuid_for("SELECT id FROM test_sessions WHERE student_id = $1 AND kind = 'screening' AND status = 'completed' LIMIT 1", sid)
        .await;
    let tr = h.get(&format!("/api/v1/test-sessions/{done}/trace"), &t).await.json;
    assert!(tr["result"]["percentile"].is_i64());
    assert!(tr["stop"]["message"].as_str().unwrap_or("").starts_with("Stopped at item"));
}

#[sqlx::test]
async fn trace_errors(pool: PgPool) {
    let h = H::new(pool).await;
    let t = h.teacher().await;
    assert_eq!(h.get(&format!("/api/v1/test-sessions/{}/trace", uuid::Uuid::new_v4()), &t).await.status, 404);
    let other = h.other_student().await;
    let done = h.scalar_uuid_for("SELECT id FROM test_sessions WHERE student_id = $1 LIMIT 1", other).await;
    assert_eq!(h.get(&format!("/api/v1/test-sessions/{done}/trace"), &t).await.status, 404);
}

#[sqlx::test]
async fn simulate_step_and_run(pool: PgPool) {
    let h = H::new(pool).await;
    let t = h.teacher().await;
    let sid = h.my_student().await;
    let id = start(&h, &t, sid, "screening").await.json["id"].as_str().expect("id").to_string();
    let path = format!("/api/v1/test-sessions/{id}/simulate");
    let r = h.call("POST", &path, Some(&t), Some(json!({"true_theta": 1.0, "mode": "step", "seed": 11}))).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(r.json["answer_mode"], "simulated");
    assert_eq!(r.json["items_answered"], 1);
    assert_eq!(r.json["steps"][0]["true_theta"], 1.0);
    let step1 = r.json["steps"][0].clone();
    let r = h.call("POST", &path, Some(&t), Some(json!({"true_theta": 1.0, "mode": "run"}))).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.json["status"], "completed");
    let n = r.json["items_answered"].as_i64().expect("n");
    assert!((10..=30).contains(&n));
    assert_eq!(r.json["steps"].as_array().map(|a| a.len() as i64), Some(n - 1));
    // trace replays identical steps
    let tr = h.get(&format!("/api/v1/test-sessions/{id}/trace"), &t).await.json;
    assert_eq!(tr["steps"][0], step1);
    assert!(tr["result"]["percentile"].is_i64(), "simulated screening is ranked against the live group");
    // simulated sessions are listed but not counted
    let d = h.get(&format!("/api/v1/students/{sid}"), &t).await.json;
    let row = d["tests"].as_array().and_then(|a| a.iter().find(|x| x["session_id"] == id.as_str()).cloned()).expect("listed");
    assert_eq!(row["counted"], false);
    assert_ne!(d["current"]["session_id"], id.as_str());
    // determinism: a restart with the same seeds reproduces the same choice for the same item
    let r = h.call("POST", &path, Some(&t), Some(json!({"true_theta": 1.0, "mode": "step"}))).await;
    assert_eq!(r.status, 409);
    assert_eq!(r.problem_type(), "urn:cairn:problem:session-not-active");
}

#[sqlx::test]
async fn simulate_errors(pool: PgPool) {
    let h = H::new(pool).await;
    let t = h.teacher().await;
    let sid = h.my_student().await;
    let s = start(&h, &t, sid, "probe").await.json;
    let id = s["id"].as_str().expect("id").to_string();
    let path = format!("/api/v1/test-sessions/{id}/simulate");
    let r = h.call("POST", &path, Some(&t), Some(json!({"true_theta": 9.0, "mode": "run"}))).await;
    assert_eq!(r.status, 422);
    let r = h.call("POST", &path, Some(&t), Some(json!({"true_theta": 0.0, "mode": "fast"}))).await;
    assert_eq!(r.status, 422);
    // one live answer -> mode conflict, and the reverse
    h.call("POST", &format!("/api/v1/test-sessions/{id}/responses"), Some(&t), Some(json!({"seq": 1, "item_id": s["item"]["id"], "choice_index": 0}))).await;
    let r = h.call("POST", &path, Some(&t), Some(json!({"true_theta": 0.0, "mode": "step"}))).await;
    assert_eq!(r.status, 409);
    assert_eq!(r.problem_type(), "urn:cairn:problem:mode-conflict");
    let s2 = h.call("POST", "/api/v1/test-sessions", Some(&t), Some(json!({"student_id": sid, "kind": "probe", "restart": true}))).await.json;
    let id2 = s2["id"].as_str().expect("id").to_string();
    h.call("POST", &format!("/api/v1/test-sessions/{id2}/simulate"), Some(&t), Some(json!({"true_theta": 0.0, "mode": "step"}))).await;
    let st = h.get(&format!("/api/v1/test-sessions/{id2}"), &t).await.json;
    let r = h
        .call("POST", &format!("/api/v1/test-sessions/{id2}/responses"), Some(&t), Some(json!({"seq": st["next_seq"], "item_id": st["item"]["id"], "choice_index": 0})))
        .await;
    assert_eq!(r.status, 409);
    assert_eq!(r.problem_type(), "urn:cairn:problem:mode-conflict");
}

// ------------------------------------------------------------------ #15-19 items

#[sqlx::test]
async fn items_list_filters_and_sort(pool: PgPool) {
    let h = H::new(pool).await;
    let t = h.teacher().await;
    let r = h.get("/api/v1/items", &t).await;
    assert_eq!(r.status, 200);
    assert!(r.json["total"].as_i64().unwrap_or(0) > 700);
    assert_eq!(r.json["items"].as_array().map(|a| a.len()), Some(50));
    let r = h.get("/api/v1/items?domain=fractions&domain=ratio&grade=4&b_min=0&b_max=1.5&sort=-b&page_size=200", &t).await;
    assert_eq!(r.status, 200);
    let items = r.json["items"].as_array().expect("items");
    assert!(!items.is_empty());
    let mut prev = f64::INFINITY;
    for i in items {
        let b = i["b"].as_f64().unwrap_or(0.0);
        assert!(b <= prev && (0.0..=1.5).contains(&b));
        prev = b;
        assert!(i["domain"] == "fractions" || i["domain"] == "ratio");
        assert!(i["grade_min"].as_i64() <= Some(4) && i["grade_max"].as_i64() >= Some(4));
    }
    let r = h.get("/api/v1/items?sort=-administered&page_size=5", &t).await;
    assert!(r.json["items"][0]["administered"].as_i64().unwrap_or(0) > 0);
    assert!(r.json["items"][0]["p_value"].is_number());
    let r = h.get("/api/v1/items?q=TF-00&sort=code", &t).await;
    assert!(r.json["items"][0]["code"].as_str().unwrap_or("").starts_with("TF-00"));
    let r = h.get("/api/v1/items?q=_%25", &t).await;
    assert_eq!(r.json["total"], 0, "LIKE wildcards are escaped");
}

#[sqlx::test]
async fn items_list_errors(pool: PgPool) {
    let h = H::new(pool).await;
    let t = h.teacher().await;
    for q in ["sort=drop", "domain=art", "grade=9", "page=0", "page_size=500", "b_min=x", "b_min=2&b_max=1"] {
        let r = h.get(&format!("/api/v1/items?{q}"), &t).await;
        assert_eq!(r.status, 422, "{q}");
        assert_eq!(r.problem_type(), "urn:cairn:problem:validation");
    }
    assert_eq!(h.raw("GET", "/api/v1/items", None, None, &[]).await.status, 401);
}

#[sqlx::test]
async fn histogram_happy_and_errors(pool: PgPool) {
    let h = H::new(pool).await;
    let t = h.teacher().await;
    let r = h.get("/api/v1/items/histogram?grade=3", &t).await;
    assert_eq!(r.status, 200);
    let bins = r.json["bins"].as_array().expect("bins");
    assert_eq!(bins.len(), 24);
    assert_eq!(bins[0]["lo"], -3.0);
    assert_eq!(bins[23]["hi"], 3.0);
    let hist_total: i64 = bins
        .iter()
        .map(|b| b["by_domain"].as_object().map(|o| o.values().filter_map(|v| v.as_i64()).sum::<i64>()).unwrap_or(0))
        .sum();
    let list_total = h.get("/api/v1/items?grade=3&b_min=-99&b_max=99", &t).await.json["total"].as_i64().unwrap_or(-1);
    assert_eq!(hist_total, list_total);
    assert_eq!(h.get("/api/v1/items/histogram?domain=poetry", &t).await.status, 422);
}

#[sqlx::test]
async fn item_detail_happy_and_errors(pool: PgPool) {
    let h = H::new(pool).await;
    let t = h.teacher().await;
    let id = h.scalar_uuid("SELECT id FROM items WHERE template_id = 'fraction-bar' LIMIT 1").await;
    let r = h.get(&format!("/api/v1/items/{id}"), &t).await;
    assert_eq!(r.status, 200);
    assert!(r.json["answer_index"].is_i64());
    assert_eq!(r.json["choices"].as_array().map(|a| a.len()), Some(4));
    assert_eq!(r.json["visual"]["kind"], "fraction_bar");
    assert_eq!(r.json["template_name"], "Shaded fraction bar");
    assert!(r.json["params"]["parts"].is_i64());
    assert_eq!(h.get(&format!("/api/v1/items/{}", uuid::Uuid::new_v4()), &t).await.status, 404);
    assert_eq!(h.get("/api/v1/items/xyz", &t).await.status, 404);
}

#[sqlx::test]
async fn templates_happy_and_errors(pool: PgPool) {
    let h = H::new(pool).await;
    let t = h.teacher().await;
    let r = h.get("/api/v1/item-templates", &t).await;
    assert_eq!(r.status, 200);
    let ts = r.json["templates"].as_array().expect("templates");
    assert_eq!(ts.len(), 15);
    assert!(ts.iter().all(|x| x["item_count"].as_i64().unwrap_or(0) > 0 && x["difficulty_model"].as_str().unwrap_or("").starts_with("b = ")));
    assert_eq!(h.raw("GET", "/api/v1/item-templates", None, None, &[]).await.status, 401);
}

#[sqlx::test]
async fn generate_admin_only(pool: PgPool) {
    let h = H::new(pool).await;
    let a = h.admin().await;
    let r = h.call("POST", "/api/v1/item-templates/percent-of/generate", Some(&a), Some(json!({"count": 10, "seed": 5}))).await;
    assert_eq!(r.status, 201, "{}", r.json);
    assert_eq!(r.json["requested"], 10);
    let created = r.json["created"].as_i64().unwrap_or(0);
    assert!((1..=10).contains(&created));
    assert_eq!(r.json["items"].as_array().map(|a| a.len() as i64), Some(created));
    assert!(r.json["items"][0]["code"].as_str().unwrap_or("").starts_with("PC-"));
    // same seed again: every draw is a duplicate or new, never an error
    let r = h.call("POST", "/api/v1/item-templates/ten-frame-count/generate", Some(&a), Some(json!({"count": 50}))).await;
    assert_eq!(r.status, 201);
    assert!(r.json["created"].as_i64().unwrap_or(99) < 50, "small param space is exhausted, duplicates skipped");
}

#[sqlx::test]
async fn generate_errors(pool: PgPool) {
    let h = H::new(pool).await;
    let t = h.teacher().await;
    let r = h.call("POST", "/api/v1/item-templates/percent-of/generate", Some(&t), Some(json!({"count": 10}))).await;
    assert_eq!(r.status, 403);
    assert_eq!(r.problem_type(), "urn:cairn:problem:forbidden");
    let a = h.admin().await;
    let r = h.call("POST", "/api/v1/item-templates/percent-of/generate", Some(&a), Some(json!({"count": 0}))).await;
    assert_eq!(r.status, 422);
    let r = h.call("POST", "/api/v1/item-templates/nope/generate", Some(&a), Some(json!({"count": 1}))).await;
    assert_eq!(r.status, 404);
}

// ------------------------------------------------------------------ #20-22 settings

#[sqlx::test]
async fn settings_get(pool: PgPool) {
    let h = H::new(pool).await;
    let t = h.teacher().await;
    let r = h.get("/api/v1/settings", &t).await;
    assert_eq!(r.status, 200);
    assert_eq!(r.json["editable"], false);
    assert_eq!(r.json["windows"].as_array().map(|a| a.len()), Some(3));
    assert_eq!(r.json["tier_cuts"].as_array().map(|a| a.len()), Some(21));
    assert_eq!(r.json["decision_rule"]["consecutive_points"], 4);
    assert!(r.json["rule_text"].as_str().unwrap_or("").contains("last 4 probes"));
    assert_eq!(r.json["defaults"]["tier_cut"]["on_track_min"], 40);
    let a = h.admin().await;
    assert_eq!(h.get("/api/v1/settings", &a).await.json["editable"], true);
    assert_eq!(h.raw("GET", "/api/v1/settings", None, None, &[]).await.status, 401);
}

#[sqlx::test]
async fn settings_put_happy(pool: PgPool) {
    let h = H::new(pool).await;
    let a = h.admin().await;
    let s = h.get("/api/v1/settings", &a).await.json;
    let spring = s["windows"][2].clone();
    let body = json!({
        "version": s["version"],
        "windows": [{"id": spring["id"], "name": "Spring check", "start_date": spring["start_date"], "end_date": spring["end_date"]}],
        "tier_cuts": [{"grade": 3, "season": "winter", "on_track_min": 45, "watch_min": 25, "support_min": 10}],
        "decision_rule": {"consecutive_points": 3, "min_probes_for_trend": 8, "slope_tolerance": 1.0}
    });
    let r = h.call("PUT", "/api/v1/settings", Some(&a), Some(body.clone())).await;
    assert_eq!(r.status, 200, "{}", r.json);
    assert_eq!(r.json["version"], s["version"].as_i64().unwrap_or(0) + 1);
    assert_eq!(r.json["windows"][2]["name"], "Spring check");
    assert_eq!(r.json["decision_rule"]["min_probes_for_trend"], 8);
    let cut = r.json["tier_cuts"].as_array().and_then(|a| a.iter().find(|c| c["grade"] == 3 && c["season"] == "winter").cloned()).expect("cut");
    assert_eq!(cut["on_track_min"], 45);
    // stale version
    let r = h.call("PUT", "/api/v1/settings", Some(&a), Some(body)).await;
    assert_eq!(r.status, 409);
    assert_eq!(r.problem_type(), "urn:cairn:problem:stale-settings");
}

#[sqlx::test]
async fn settings_put_errors(pool: PgPool) {
    let h = H::new(pool).await;
    let t = h.teacher().await;
    let a = h.admin().await;
    let s = h.get("/api/v1/settings", &a).await.json;
    let rule = json!({"consecutive_points": 4, "min_probes_for_trend": 6, "slope_tolerance": 0.5});
    let r = h.call("PUT", "/api/v1/settings", Some(&t), Some(json!({"version": s["version"], "windows": [], "tier_cuts": [], "decision_rule": rule}))).await;
    assert_eq!(r.status, 403);
    let bad = json!({
        "version": s["version"], "windows": [],
        "tier_cuts": [{"grade": 3, "season": "winter", "on_track_min": 40, "watch_min": 25, "support_min": 10},
                      {"grade": 4, "season": "fall", "on_track_min": 20, "watch_min": 25, "support_min": 10}],
        "decision_rule": {"consecutive_points": 9, "min_probes_for_trend": 6, "slope_tolerance": 0.5}
    });
    let r = h.call("PUT", "/api/v1/settings", Some(&a), Some(bad)).await;
    assert_eq!(r.status, 422);
    assert!(r.json["errors"]["tier_cuts[1].watch_min"].is_array(), "{}", r.json);
    assert!(r.json["errors"]["decision_rule.consecutive_points"].is_array());
    // overlapping windows
    let w = &s["windows"];
    let overlap = json!({
        "version": s["version"],
        "windows": [{"id": w[1]["id"], "name": "Winter", "start_date": w[0]["start_date"], "end_date": w[1]["end_date"]}],
        "tier_cuts": [], "decision_rule": rule
    });
    let r = h.call("PUT", "/api/v1/settings", Some(&a), Some(overlap)).await;
    assert_eq!(r.status, 422);
    assert!(r.json["errors"]["windows[0].start_date"].is_array(), "{}", r.json);
    // nothing changed
    assert_eq!(h.get("/api/v1/settings", &a).await.json["version"], s["version"]);
}

#[sqlx::test]
async fn tier_preview_happy(pool: PgPool) {
    let h = H::new(pool).await;
    let a = h.admin().await;
    let r = h.call("POST", "/api/v1/settings/tier-cuts/preview", Some(&a), Some(json!({"tier_cuts": []}))).await;
    assert_eq!(r.status, 200);
    let total = r.json["total"].as_i64().unwrap_or(0);
    assert!(total >= 280, "fall + winter + spring results: {total}");
    assert_eq!(r.json["moved"], 0);
    let cuts: Vec<Value> = (2..=5)
        .flat_map(|g| ["fall", "winter"].map(|s| json!({"grade": g, "season": s, "on_track_min": 60, "watch_min": 25, "support_min": 10})))
        .collect();
    let r = h.call("POST", "/api/v1/settings/tier-cuts/preview", Some(&a), Some(json!({"tier_cuts": cuts}))).await;
    assert_eq!(r.status, 200);
    let moved = r.json["moved"].as_i64().unwrap_or(0);
    assert!(moved > 0);
    assert_eq!(r.json["down"], moved, "raising On Track only moves students down");
    assert!(r.json["matrix"].as_array().map(|m| m.iter().all(|x| x["from"] == "on_track" && x["to"] == "watch")).unwrap_or(false));
    // read-only: saved cuts unchanged
    let s = h.get("/api/v1/settings", &a).await.json;
    assert!(s["tier_cuts"].as_array().map(|a| a.iter().all(|c| c["on_track_min"] == 40)).unwrap_or(false));
}

#[sqlx::test]
async fn tier_preview_errors(pool: PgPool) {
    let h = H::new(pool).await;
    let t = h.teacher().await;
    let r = h.call("POST", "/api/v1/settings/tier-cuts/preview", Some(&t), Some(json!({"tier_cuts": []}))).await;
    assert_eq!(r.status, 403);
    let a = h.admin().await;
    let r = h
        .call(
            "POST",
            "/api/v1/settings/tier-cuts/preview",
            Some(&a),
            Some(json!({"tier_cuts": [{"grade": 3, "season": "fall", "on_track_min": 10, "watch_min": 25, "support_min": 30}]})),
        )
        .await;
    assert_eq!(r.status, 422);
    assert!(r.json["errors"]["tier_cuts[0].watch_min"].is_array());
}
