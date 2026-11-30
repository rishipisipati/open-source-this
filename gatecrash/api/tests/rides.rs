//! Ride integration tests: start, answer (+ replay idempotency), health end, quit, results, and the
//! guarantee that a presentation never carries the correct answer. Bodies are contract-checked.

mod common;

use axum::http::Method;
use common::{expect, Res, TestApp};
use serde_json::{json, Value};

async fn bank_id(app: &TestApp, name: &str) -> i64 {
    let r = app.get("/api/banks").await;
    r.body["items"]
        .as_array()
        .and_then(|a| a.iter().find(|b| b["name"] == name))
        .and_then(|b| b["id"].as_i64())
        .expect("seeded bank")
}

async fn start(app: &TestApp, bank: i64, pips: i64) -> Res {
    app.post("/api/rides", json!({"bank_id": bank, "pips": pips})).await
}

async fn correct_lane(app: &TestApp, presentation_id: i64) -> i64 {
    let l: i16 = sqlx::query_scalar("SELECT correct_lane FROM presentations WHERE id = $1")
        .bind(presentation_id)
        .fetch_one(&app.pool)
        .await
        .expect("lane");
    i64::from(l)
}

/// A presentation carries exactly the contract keys: no correct lane, b or explanation.
fn assert_no_answer(p: &Value) {
    let mut keys: Vec<&str> = p.as_object().expect("presentation object").keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(
        keys,
        vec!["curve", "difficulty_label", "gate_distance_m", "id", "options", "rematch", "seq", "speed_limit_kmh", "stem", "timeout_ms", "topic"]
    );
}

#[tokio::test]
async fn start_ride_and_errors() {
    let app = TestApp::authed().await;
    let bank = bank_id(&app, "Everyday Science").await;
    let r = start(&app, bank, 5).await;
    expect("POST", "/api/rides", &r, 201);
    assert_eq!(r.body["ride"]["status"], "active");
    assert_eq!((r.body["ride"]["health"].as_i64(), r.body["ride"]["rating"].as_i64()), (Some(5), Some(1000)));
    assert_eq!(r.body["presentation"]["seq"], 1);
    assert_no_answer(&r.body["presentation"]);
    let speed = r.body["presentation"]["speed_limit_kmh"].as_i64().expect("speed");
    assert!((50..=130).contains(&speed) && speed % 10 == 0);
    let first = r.body["ride"]["id"].as_i64().expect("id");

    // default pips, and a new start abandons the active ride
    let r2 = app.post("/api/rides", json!({"bank_id": bank})).await;
    expect("POST", "/api/rides", &r2, 201);
    assert_eq!(r2.body["ride"]["pips"], 5);
    let old = app.get(&format!("/api/rides/{first}")).await;
    assert_eq!((old.body["ride"]["status"].as_str(), old.body["ride"]["end_reason"].as_str()), (Some("ended"), Some("abandoned")));

    expect("POST", "/api/rides", &start(&app, 999_999, 5).await, 404);
    let r = start(&app, bank, 11).await;
    expect("POST", "/api/rides", &r, 422);
    assert!(r.body["errors"]["pips"].is_array());
    expect("POST", "/api/rides", &app.post("/api/rides", json!({"pips": 3})).await, 422);

    // a bank with < 4 items cannot be ridden
    let tiny: i64 = sqlx::query_scalar(
        "WITH b AS (INSERT INTO banks (user_id, name) SELECT id, 'Tiny' FROM users LIMIT 1 RETURNING id)
         INSERT INTO items (bank_id, seq, stem, options, correct, prior_b, b)
         SELECT b.id, g, 'Q' || g, ARRAY['a','b','c','d'], 0, 0, 0 FROM b, generate_series(1, 3) g RETURNING bank_id",
    )
    .fetch_one(&app.pool)
    .await
    .expect("tiny bank");
    let r = start(&app, tiny, 5).await;
    expect("POST", "/api/rides", &r, 409);
    assert!(r.body["type"].as_str().is_some_and(|t| t.ends_with("/bank-too-small")));
    let anon = TestApp::new().await;
    expect("POST", "/api/rides", &start(&anon, bank, 5).await, 401);
}

#[tokio::test]
async fn answering_scores_prefetches_and_never_leaks_the_answer() {
    let app = TestApp::authed().await;
    let bank = bank_id(&app, "World Geography").await;
    let r = start(&app, bank, 10).await;
    let ride = r.body["ride"]["id"].as_i64().expect("ride");
    let mut p = r.body["presentation"].clone();
    let mut seen = std::collections::HashSet::new();
    let mut score = 0;
    for i in 0..12 {
        assert_no_answer(&p);
        let pid = p["id"].as_i64().expect("pid");
        // v2: a missed item comes back as a flagged rematch; everything else never repeats before exhaustion.
        let fresh = seen.insert(p["stem"].as_str().unwrap_or("").to_string());
        assert_eq!(fresh, p["rematch"] == false, "only rematches repeat before exhaustion");
        let cl = correct_lane(&app, pid).await;
        let lane = if i % 3 == 2 { (cl + 1) % 4 } else { cl };
        let res = app
            .post(&format!("/api/rides/{ride}/answers"), json!({"presentation_id": pid, "lane": lane, "commit": "boost", "response_ms": 1500}))
            .await;
        expect("POST", "/api/rides/{ride_id}/answers", &res, 200);
        assert_eq!(res.body["replayed"], false);
        let o = &res.body["outcome"];
        assert_eq!(o["correct"], lane == cl);
        assert_eq!(o["correct_lane"], cl);
        if lane == cl {
            assert!(o["points"].as_i64().unwrap_or(0) >= 100);
        } else {
            assert_eq!(o["points"], 0);
        }
        score += o["points"].as_i64().unwrap_or(0);
        assert_eq!(res.body["ride"]["score"].as_i64(), Some(score));
        assert_eq!(res.body["ride"]["gates"].as_i64(), Some(i + 1));
        assert_eq!(res.body["next"]["seq"].as_i64(), Some(i + 2));
        p = res.body["next"].clone();
    }
    let ride_now = app.get(&format!("/api/rides/{ride}")).await;
    assert_eq!(ride_now.body["ride"]["health"], 6);

    // answering a presentation from another ride -> 404; bad lane -> 422; unknown ride -> 404
    let body = json!({"presentation_id": 1, "lane": 0, "commit": "boost", "response_ms": 0});
    expect("POST", "/api/rides/{ride_id}/answers", &app.post(&format!("/api/rides/{ride}/answers"), body.clone()).await, 404);
    let bad = json!({"presentation_id": p["id"], "lane": 7, "commit": "boost", "response_ms": 0});
    let r = app.post(&format!("/api/rides/{ride}/answers"), bad).await;
    expect("POST", "/api/rides/{ride_id}/answers", &r, 422);
    assert!(r.body["errors"]["lane"].is_array());
    expect("POST", "/api/rides/{ride_id}/answers", &app.post("/api/rides/999999/answers", body).await, 404);
}

#[tokio::test]
async fn replayed_answer_does_not_double_score() {
    let app = TestApp::authed().await;
    let bank = bank_id(&app, "Web & Systems Engineering").await;
    let r = start(&app, bank, 5).await;
    let ride = r.body["ride"]["id"].as_i64().expect("ride");
    let pid = r.body["presentation"]["id"].as_i64().expect("pid");
    let cl = correct_lane(&app, pid).await;
    let item_n = || async {
        sqlx::query_scalar::<_, i32>("SELECT i.n_responses FROM items i JOIN presentations p ON p.item_id = i.id WHERE p.id = $1")
            .bind(pid)
            .fetch_one(&app.pool)
            .await
            .expect("n")
    };
    let before = item_n().await;
    let body = json!({"presentation_id": pid, "lane": cl, "commit": "timeout", "response_ms": 9000});
    let a = app.post(&format!("/api/rides/{ride}/answers"), body.clone()).await;
    expect("POST", "/api/rides/{ride_id}/answers", &a, 200);
    assert_eq!(a.body["outcome"]["early_bonus"], 0, "timeout gets no early bonus");
    // replay with a different lane: stored outcome wins, nothing changes
    let mut again = body.clone();
    again["lane"] = json!((cl + 1) % 4);
    let b = app.post(&format!("/api/rides/{ride}/answers"), again).await;
    expect("POST", "/api/rides/{ride_id}/answers", &b, 200);
    assert_eq!(b.body["replayed"], true);
    assert_eq!(b.body["outcome"], a.body["outcome"]);
    assert_eq!(b.body["ride"]["score"], a.body["ride"]["score"]);
    assert_eq!(b.body["ride"]["gates"], 1);
    assert_eq!(b.body["next"]["id"], a.body["next"]["id"]);
    assert_eq!(item_n().await, before + 1);
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM presentations WHERE ride_id = $1")
        .bind(ride)
        .fetch_one(&app.pool)
        .await
        .expect("count");
    assert_eq!(n, 2, "one answered + one open");

    // concurrent double submit of the next gate: exactly one scores
    let next = a.body["next"]["id"].as_i64().expect("next");
    let body = json!({"presentation_id": next, "lane": 0, "commit": "boost", "response_ms": 100});
    let uri = format!("/api/rides/{ride}/answers");
    let (x, y) = tokio::join!(app.post(&uri, body.clone()), app.post(&uri, body));
    assert_eq!((x.status.as_u16(), y.status.as_u16()), (200, 200));
    assert_ne!(x.body["replayed"], y.body["replayed"]);
    let after = app.get(&format!("/api/rides/{ride}")).await;
    assert_eq!(after.body["ride"]["gates"], 2);
}

#[tokio::test]
async fn health_zero_ends_the_ride() {
    let app = TestApp::authed().await;
    let bank = bank_id(&app, "Everyday Science").await;
    let r = start(&app, bank, 2).await;
    let ride = r.body["ride"]["id"].as_i64().expect("ride");
    let mut p = r.body["presentation"].clone();
    let mut last = Value::Null;
    for _ in 0..2 {
        let pid = p["id"].as_i64().expect("pid");
        let wrong = (correct_lane(&app, pid).await + 1) % 4;
        last = app
            .post(&format!("/api/rides/{ride}/answers"), json!({"presentation_id": pid, "lane": wrong, "commit": "boost", "response_ms": 10}))
            .await
            .body;
        p = last["next"].clone();
    }
    assert_eq!(last["ride"]["status"], "ended");
    assert_eq!(last["ride"]["end_reason"], "health");
    assert_eq!(last["ride"]["health"], 0);
    assert!(last["next"].is_null());
    assert!(last["ride"]["ended_at"].is_string());
    // the ride is over: a new start is possible, and quitting is a no-op
    let q = app.call(Method::POST, &format!("/api/rides/{ride}/quit"), None).await;
    expect("POST", "/api/rides/{ride_id}/quit", &q, 200);
    assert_eq!(q.body["end_reason"], "health");
}

#[tokio::test]
async fn quit_discards_open_gate_and_results_list_answered_only() {
    let app = TestApp::authed().await;
    let bank = bank_id(&app, "World Geography").await;
    let r = start(&app, bank, 5).await;
    let ride = r.body["ride"]["id"].as_i64().expect("ride");
    let pid = r.body["presentation"]["id"].as_i64().expect("pid");
    let cl = correct_lane(&app, pid).await;
    let a = app
        .post(&format!("/api/rides/{ride}/answers"), json!({"presentation_id": pid, "lane": cl, "commit": "boost", "response_ms": 2000}))
        .await;
    let open = a.body["next"]["id"].as_i64().expect("open");

    let live = app.get(&format!("/api/rides/{ride}")).await;
    expect("GET", "/api/rides/{ride_id}", &live, 200);
    assert_eq!(live.body["gates"].as_array().map(Vec::len), Some(1));

    let q = app.call(Method::POST, &format!("/api/rides/{ride}/quit"), None).await;
    expect("POST", "/api/rides/{ride_id}/quit", &q, 200);
    assert_eq!((q.body["status"].as_str(), q.body["end_reason"].as_str()), (Some("ended"), Some("quit")));
    let q2 = app.call(Method::POST, &format!("/api/rides/{ride}/quit"), None).await;
    assert_eq!(q2.body["ended_at"], q.body["ended_at"], "idempotent");
    expect("POST", "/api/rides/{ride_id}/quit", &app.call(Method::POST, "/api/rides/999999/quit", None).await, 404);

    // the discarded open gate can no longer be answered; the answered one still replays
    let r = app
        .post(&format!("/api/rides/{ride}/answers"), json!({"presentation_id": open, "lane": 0, "commit": "boost", "response_ms": 0}))
        .await;
    expect("POST", "/api/rides/{ride_id}/answers", &r, 409);
    assert!(r.body["type"].as_str().is_some_and(|t| t.ends_with("/not-open")));
    let r = app
        .post(&format!("/api/rides/{ride}/answers"), json!({"presentation_id": pid, "lane": cl, "commit": "boost", "response_ms": 0}))
        .await;
    assert_eq!((r.body["replayed"].as_bool(), r.body["next"].is_null()), (Some(true), true));

    let res = app.get(&format!("/api/rides/{ride}")).await;
    expect("GET", "/api/rides/{ride_id}", &res, 200);
    assert_eq!(res.body["gates"].as_array().map(Vec::len), Some(1));
    assert_eq!(res.body["gates"][0]["correct"], true);
    assert_eq!(res.body["trace"][0]["n"], 1);
    assert_eq!(res.body["topics"][0]["n"], 1);
    expect("GET", "/api/rides/{ride_id}", &app.get("/api/rides/999999").await, 404);
    expect("GET", "/api/rides/{ride_id}", &TestApp::new().await.get(&format!("/api/rides/{ride}")).await, 401);
}

#[tokio::test]
async fn seeded_ride_results_are_complete() {
    let app = TestApp::authed().await;
    let last = app.get("/api/banks").await.body["last_ride"].clone();
    let id = last["id"].as_i64().expect("seeded ride");
    let r = app.get(&format!("/api/rides/{id}")).await;
    expect("GET", "/api/rides/{ride_id}", &r, 200);
    let gates = r.body["gates"].as_array().expect("gates");
    assert_eq!(gates.len() as i64, last["gates"].as_i64().unwrap_or(-1));
    let pts: i64 = gates.iter().filter_map(|g| g["points"].as_i64()).sum();
    assert_eq!(Some(pts), last["score"].as_i64());
    let n_topics: i64 = r.body["topics"].as_array().expect("topics").iter().filter_map(|t| t["n"].as_i64()).sum();
    assert_eq!(n_topics, gates.len() as i64);
}
