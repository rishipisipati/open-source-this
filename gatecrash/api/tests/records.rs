//! v2 integration tests: Speedrun (server timing, penalties, rematches, finish, splits, run card),
//! Classic finish line + pip regen, records (courses, ghost, trophies), fluency, garage streak (tz-aware).
//! Bodies are contract-checked with `expect`.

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

/// A fresh bank of `n` items ("Question k" + 4 one-word options = 6 words -> item par 3.4 s) owned by the demo admin.
async fn small_bank(app: &TestApp, name: &str, n: i32) -> i64 {
    sqlx::query_scalar(
        "WITH b AS (INSERT INTO banks (user_id, name) SELECT id, $1 FROM users LIMIT 1 RETURNING id)
         INSERT INTO items (bank_id, seq, stem, options, correct, prior_b, b)
         SELECT b.id, g, 'Question ' || g, ARRAY['a','b','c','d'], 1, 0, 0 FROM b, generate_series(1, $2) g
         RETURNING bank_id",
    )
    .bind(name)
    .bind(n)
    .fetch_one(&app.pool)
    .await
    .expect("small bank")
}

async fn correct_lane(app: &TestApp, presentation_id: i64) -> i64 {
    let l: i16 = sqlx::query_scalar("SELECT correct_lane FROM presentations WHERE id = $1")
        .bind(presentation_id)
        .fetch_one(&app.pool)
        .await
        .expect("lane");
    i64::from(l)
}

/// The presentation never carries the correct lane, b or explanation (v2 keys included).
fn assert_no_answer(p: &Value) {
    let mut keys: Vec<&str> = p.as_object().expect("presentation object").keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(
        keys,
        vec!["curve", "difficulty_label", "gate_distance_m", "id", "options", "rematch", "seq", "speed_limit_kmh", "stem", "timeout_ms", "topic"]
    );
    let c = p["curve"].as_f64().expect("curve");
    assert!((-1.0..=1.0).contains(&c));
}

/// Answer the open gate right or wrong.
async fn answer(app: &TestApp, ride: i64, p: &Value, right: bool, paused_ms: i64) -> Res {
    assert_no_answer(p);
    let pid = p["id"].as_i64().expect("pid");
    let cl = correct_lane(app, pid).await;
    let lane = if right { cl } else { (cl + 1) % 4 };
    let body = json!({"presentation_id": pid, "lane": lane, "commit": "boost", "response_ms": 9000, "paused_ms": paused_ms});
    let r = app.post(&format!("/api/rides/{ride}/answers"), body).await;
    expect("POST", "/api/rides/{ride_id}/answers", &r, 200);
    r
}

async fn start_speedrun(app: &TestApp, bank: i64) -> (i64, Value, Res) {
    let r = app.post("/api/rides", json!({"bank_id": bank, "mode": "speedrun", "tz": "Europe/Berlin"})).await;
    expect("POST", "/api/rides", &r, 201);
    (r.body["ride"]["id"].as_i64().expect("ride"), r.body["presentation"].clone(), r)
}

#[tokio::test]
async fn speedrun_start_and_validation() {
    let app = TestApp::authed().await;
    let bank = bank_id(&app, "Everyday Science").await;
    let (_, p, r) = start_speedrun(&app, bank).await;
    let ride = &r.body["ride"];
    assert_eq!((ride["mode"].as_str(), ride["pips"].is_null(), ride["health"].is_null()), (Some("speedrun"), true, true));
    assert_eq!(ride["course"]["seed"], 1);
    assert_eq!(ride["course"]["size"], 40);
    assert_eq!(ride["course"]["is_default"], true);
    assert_eq!(ride["target_count"], 40);
    assert!(ride["course"]["par_ms"].as_i64().unwrap_or(0) > 40_000);
    assert_no_answer(&p);
    assert_eq!(p["rematch"], false);

    // same course -> same first item (fixed order); new course -> a server-picked seed >= 2
    let (_, p2, _) = start_speedrun(&app, bank).await;
    assert_eq!(p2["stem"], p["stem"]);
    let r = app.post("/api/rides", json!({"bank_id": bank, "mode": "speedrun", "new_course": true})).await;
    expect("POST", "/api/rides", &r, 201);
    assert!(r.body["ride"]["course"]["seed"].as_i64().is_some_and(|s| (2..=999_999).contains(&s)));
    let r = app.post("/api/rides", json!({"bank_id": bank, "mode": "speedrun", "seed": 4242})).await;
    assert_eq!(r.body["ride"]["course"]["is_default"], false);

    // 422s: unknown tz, seed together with new_course, seed out of range, bad mode
    let r = app.post("/api/rides", json!({"bank_id": bank, "tz": "Mars/Olympus_Mons"})).await;
    expect("POST", "/api/rides", &r, 422);
    assert!(r.body["errors"]["tz"].is_array());
    let r = app.post("/api/rides", json!({"bank_id": bank, "tz": "'; DROP TABLE rides; --"})).await;
    expect("POST", "/api/rides", &r, 422);
    let r = app.post("/api/rides", json!({"bank_id": bank, "mode": "speedrun", "seed": 3, "new_course": true})).await;
    expect("POST", "/api/rides", &r, 422);
    assert!(r.body["errors"]["seed"].is_array());
    let r = app.post("/api/rides", json!({"bank_id": bank, "mode": "speedrun", "seed": 0})).await;
    expect("POST", "/api/rides", &r, 422);
    let r = app.post("/api/rides", json!({"bank_id": bank, "mode": "turbo"})).await;
    expect("POST", "/api/rides", &r, 422);
    // pips are ignored in Speedrun
    let r = app.post("/api/rides", json!({"bank_id": bank, "mode": "speedrun", "pips": 99})).await;
    expect("POST", "/api/rides", &r, 201);
}

#[tokio::test]
async fn speedrun_official_time_is_server_gate_time_plus_penalties() {
    let app = TestApp::authed().await;
    let bank = bank_id(&app, "Everyday Science").await;
    let (ride, p, _) = start_speedrun(&app, bank).await;
    // The gate was served 5 s ago: timing starts 1 s later (the lead), minus 1 s reported pause.
    let pid = p["id"].as_i64().expect("pid");
    sqlx::query("UPDATE presentations SET served_at = now() - interval '5 s', opened_at = now() - interval '4 s' WHERE id = $1")
        .bind(pid)
        .execute(&app.pool)
        .await
        .expect("backdate");
    let a = answer(&app, ride, &p, true, 1_000).await;
    let g1 = a.body["outcome"]["gate_ms"].as_i64().expect("gate_ms");
    assert!((3_000..3_500).contains(&g1), "gate_ms {g1}: client response_ms (9000) must not count");
    assert_eq!(a.body["outcome"]["penalty_ms"], 0);
    assert_eq!(a.body["ride"]["official_ms"].as_i64(), Some(g1));
    // The prefetched next gate was served by that answer; answering it at once is inside the lead -> 300.
    let next = a.body["next"].clone();
    let b = answer(&app, ride, &next, false, 0).await;
    assert_eq!(b.body["outcome"]["gate_ms"], 300, "prefetch time does not count");
    assert_eq!(b.body["outcome"]["penalty_ms"], 5_000);
    let rin = b.body["outcome"]["rematch_in"].as_i64().expect("rematch_in");
    assert!((3..=5).contains(&rin));
    assert_eq!(b.body["ride"]["official_ms"].as_i64(), Some(g1 + 300 + 5_000));
    assert_eq!(b.body["ride"]["penalty_ms"], 5_000);
    assert_eq!(b.body["ride"]["health"], Value::Null);
    let res = app.get(&format!("/api/rides/{ride}")).await;
    expect("GET", "/api/rides/{ride_id}", &res, 200);
    let sum: i64 = res.body["gates"]
        .as_array()
        .expect("gates")
        .iter()
        .map(|g| g["gate_ms"].as_i64().unwrap_or(0) + g["penalty_ms"].as_i64().unwrap_or(0))
        .sum();
    assert_eq!(Some(sum), res.body["ride"]["official_ms"].as_i64());
    // replay: stored outcome, empty events
    let again = app
        .post(&format!("/api/rides/{ride}/answers"), json!({"presentation_id": pid, "lane": 0, "commit": "boost", "response_ms": 0}))
        .await;
    expect("POST", "/api/rides/{ride_id}/answers", &again, 200);
    assert_eq!(again.body["replayed"], true);
    assert_eq!(again.body["outcome"]["gate_ms"].as_i64(), Some(g1));
    assert_eq!(again.body["events"], json!({"pip_restored": false, "finish_line": false, "split": null, "fluency": null, "freeze_earned": false}));
    let r = app
        .post(&format!("/api/rides/{ride}/answers"), json!({"presentation_id": pid, "lane": 0, "commit": "boost", "response_ms": 0, "paused_ms": -1}))
        .await;
    expect("POST", "/api/rides/{ride_id}/answers", &r, 422);
    assert!(r.body["errors"]["paused_ms"].is_array());
}

#[tokio::test]
async fn speedrun_rematch_finish_records_and_ghost() {
    let app = TestApp::authed().await;
    let bank = small_bank(&app, "Six Pack", 6).await;
    expect("GET", "/api/banks/{bank_id}/courses/{seed}/ghost", &app.get(&format!("/api/banks/{bank}/courses/1/ghost")).await, 200);

    // Run 1: miss the first gate; it must come back as a rematch 3-5 gates later; finish needs it cleared.
    let (ride, mut p, _) = start_speedrun(&app, bank).await;
    let missed = p["stem"].clone();
    let a = answer(&app, ride, &p, false, 0).await;
    let due = 1 + a.body["outcome"]["rematch_in"].as_i64().expect("rematch_in");
    p = a.body["next"].clone();
    let mut last = a;
    let mut splits = 0;
    let mut rematch_seen = false;
    for _ in 0..10 {
        if p.is_null() {
            break;
        }
        if p["rematch"] == true {
            assert_eq!(p["stem"], missed);
            assert_eq!(p["seq"].as_i64(), Some(due), "rematch returns rematch_in gates later");
            rematch_seen = true;
        } else {
            assert_ne!(p["stem"], missed);
        }
        last = answer(&app, ride, &p, true, 0).await;
        splits += i32::from(!last.body["events"]["split"].is_null());
        if last.body["ride"]["status"] == "active" {
            assert_eq!(last.body["events"]["finish_line"], false);
        }
        p = last.body["next"].clone();
    }
    assert!(rematch_seen);
    let ride_body = &last.body["ride"];
    assert_eq!((ride_body["status"].as_str(), ride_body["end_reason"].as_str()), (Some("ended"), Some("finished")));
    assert_eq!((ride_body["gates"].as_i64(), ride_body["cleared_count"].as_i64()), (Some(7), Some(6)));
    assert_eq!(last.body["events"]["finish_line"], true);
    assert_eq!(last.body["events"]["freeze_earned"], true, "first medal = step-up");
    assert!(last.body["next"].is_null());
    assert_eq!((splits, ride_body["split_ms"].as_array().map(Vec::len)), (3, Some(3)), "n=6 -> splits at 2, 4, 6");
    let run1_ms = ride_body["official_ms"].as_i64().expect("official");
    assert_eq!(run1_ms, 7 * 300 + 5_000);
    assert!(!ride_body["titles"].as_array().expect("titles").contains(&json!("clean_run")));

    let card = app.get(&format!("/api/rides/{ride}")).await;
    expect("GET", "/api/rides/{ride_id}", &card, 200);
    let run = &card.body["run"];
    assert_eq!((run["attempt"].as_i64(), run["is_pb"].as_bool(), run["medal"].as_str()), (Some(1), Some(true), Some("diamond")));
    assert_eq!(run["splits"].as_array().map(Vec::len), Some(3));
    assert!(card.body["gates"].as_array().expect("gates").iter().any(|g| g["rematch"] == true));

    // Run 2: clean and faster -> PB, ghost follows it.
    let (ride2, mut p, _) = start_speedrun(&app, bank).await;
    let mut last = Value::Null;
    while !p.is_null() {
        let r = answer(&app, ride2, &p, true, 0).await;
        if !r.body["events"]["split"].is_null() {
            assert!(r.body["events"]["split"]["pb_delta_ms"].as_i64().is_some(), "delta vs the PB's split");
        }
        p = r.body["next"].clone();
        last = r.body;
    }
    assert_eq!(last["ride"]["official_ms"], 1_800);
    assert_eq!(last["events"]["freeze_earned"], false, "same medal: no step-up");
    let titles = last["ride"]["titles"].as_array().expect("titles").clone();
    assert!(titles.contains(&json!("clean_run")) && titles.contains(&json!("blitz")));
    let card = app.get(&format!("/api/rides/{ride2}")).await;
    let run = &card.body["run"];
    assert_eq!((run["attempt"].as_i64(), run["is_pb"].as_bool()), (Some(2), Some(true)));
    assert_eq!((run["pb_before_ms"].as_i64(), run["pb_delta_ms"].as_i64()), (Some(run1_ms), Some(1_800 - run1_ms)));

    let g = app.get(&format!("/api/banks/{bank}/courses/1/ghost")).await;
    expect("GET", "/api/banks/{bank_id}/courses/{seed}/ghost", &g, 200);
    assert_eq!(g.body["pb"]["ride_id"].as_i64(), Some(ride2));
    let gates = g.body["pb"]["gates"].as_array().expect("ghost gates");
    let t: Vec<i64> = gates.iter().filter_map(|x| x["t_ms"].as_i64()).collect();
    assert_eq!(t, vec![300, 600, 900, 1_200, 1_500, 1_800]);
    assert_eq!(g.body["pb"]["split_ms"], json!([600, 1_200, 1_800]));
    // an abandoned run never reaches records
    let _ = start_speedrun(&app, bank).await;
    let _ = start_speedrun(&app, bank).await;

    let c = app.get(&format!("/api/banks/{bank}/courses")).await;
    expect("GET", "/api/banks/{bank_id}/courses", &c, 200);
    let course = &c.body["items"][0];
    assert_eq!((course["seed"].as_i64(), course["is_default"].as_bool()), (Some(1), Some(true)));
    assert_eq!(course["par_ms"], 20_400, "6 items x (6 words / 2.5 + 1 s)");
    assert_eq!(course["medal_ms"], json!({"diamond": 20_400, "gold": 24_480, "silver": 30_600, "bronze": 40_800}));
    let rec = &course["record"];
    assert_eq!((rec["attempts"].as_i64(), rec["pb_ms"].as_i64(), rec["medal"].as_str()), (Some(2), Some(1_800), Some("diamond")));
    assert_eq!(rec["sum_of_best_ms"], 1_800);
    assert!(course["next_medal"].is_null(), "diamond has no next medal");
    assert_eq!(course["runs"].as_array().map(Vec::len), Some(2));

    // errors
    expect("GET", "/api/banks/{bank_id}/courses", &app.get("/api/banks/999999/courses").await, 404);
    expect("GET", "/api/banks/{bank_id}/courses/{seed}/ghost", &app.get("/api/banks/999999/courses/1/ghost").await, 404);
    expect("GET", "/api/banks/{bank_id}/courses/{seed}/ghost", &app.get(&format!("/api/banks/{bank}/courses/0/ghost")).await, 404);
    let anon = TestApp::new().await;
    expect("GET", "/api/banks/{bank_id}/courses", &anon.get(&format!("/api/banks/{bank}/courses")).await, 401);
    expect("GET", "/api/banks/{bank_id}/courses/{seed}/ghost", &anon.get(&format!("/api/banks/{bank}/courses/1/ghost")).await, 401);
}

#[tokio::test]
async fn classic_pip_regen_finish_line_and_finish() {
    let app = TestApp::authed().await;
    let bank = small_bank(&app, "Four Square", 4).await;
    let r = app.post("/api/rides", json!({"bank_id": bank, "pips": 3})).await;
    expect("POST", "/api/rides", &r, 201);
    assert_eq!((r.body["ride"]["mode"].as_str(), r.body["ride"]["course"].is_null()), (Some("classic"), true));
    let ride = r.body["ride"]["id"].as_i64().expect("ride");
    let mut p = r.body["presentation"].clone();
    let w = answer(&app, ride, &p, false, 0).await;
    assert_eq!((w.body["ride"]["health"].as_i64(), w.body["outcome"]["penalty_ms"].as_i64()), (Some(2), Some(0)));
    p = w.body["next"].clone();
    let mut regen = Vec::new();
    let mut finish_at = None;
    for i in 0..6 {
        let a = answer(&app, ride, &p, true, 0).await;
        regen.push(a.body["events"]["pip_restored"] == true);
        if a.body["events"]["finish_line"] == true {
            finish_at = Some(i);
            assert_eq!(a.body["events"]["freeze_earned"], true, "bank cleared earns a freeze");
            assert!(a.body["ride"]["cleared_at"].is_string());
        }
        assert_eq!(a.body["ride"]["status"], "active", "Classic keeps riding (review) after the finish line");
        p = a.body["next"].clone();
    }
    assert_eq!(regen, vec![false, false, true, false, false, false], "3-streak restores a pip once health < pips");
    assert!(finish_at.is_some());
    let q = app.call(Method::POST, &format!("/api/rides/{ride}/quit"), None).await;
    expect("POST", "/api/rides/{ride_id}/quit", &q, 200);
    assert_eq!((q.body["end_reason"].as_str(), q.body["health"].as_i64()), (Some("finished"), Some(3)));
    let card = app.get(&format!("/api/rides/{ride}")).await;
    expect("GET", "/api/rides/{ride_id}", &card, 200);
    assert!(card.body["run"]["medal"].is_null() && card.body["run"]["attempt"].is_null());
    assert_eq!(card.body["run"]["fluency"]["learned"], 4);
}

#[tokio::test]
async fn garage_streak_with_freeze_across_missed_day_tz_aware() {
    let app = TestApp::authed().await;
    let tz = "Pacific/Kiritimati"; // UTC+14: its local date differs from UTC most of the day
    let today: chrono::NaiveDate = sqlx::query_scalar("SELECT (now() AT TIME ZONE $1)::date")
        .bind(tz)
        .fetch_one(&app.pool)
        .await
        .expect("today");
    // 4-day streak whose last ride was the day before yesterday (local), one freeze in hand.
    sqlx::query(
        "UPDATE player_streaks SET tz = $1, current_days = 4, best_days = 4, freezes = 1, last_day = $2
         WHERE user_id = (SELECT id FROM users LIMIT 1)",
    )
    .bind(tz)
    .bind(today - chrono::Duration::days(2))
    .execute(&app.pool)
    .await
    .expect("streak");
    let g = app.get("/api/garage").await;
    expect("GET", "/api/garage", &g, 200);
    let s = &g.body["streak"];
    assert_eq!((s["tz"].as_str(), s["local_date"].as_str()), (Some(tz), Some(today.to_string().as_str())));
    assert_eq!((s["current_days"].as_i64(), s["freezes"].as_i64()), (Some(4), Some(0)), "the freeze covers yesterday");
    assert_eq!((s["at_risk"].as_bool(), s["today_done"].as_bool()), (Some(true), Some(false)));
    assert!(g.body["nudge"]["text"].as_str().is_some_and(|t| !t.is_empty()));

    // 5 gates today (local) keep it going.
    let bank = bank_id(&app, "Everyday Science").await;
    let r = app.post("/api/rides", json!({"bank_id": bank, "pips": 10, "tz": tz})).await;
    let ride = r.body["ride"]["id"].as_i64().expect("ride");
    let mut p = r.body["presentation"].clone();
    for _ in 0..5 {
        p = answer(&app, ride, &p, true, 0).await.body["next"].clone();
    }
    let g = app.get(&format!("/api/garage?tz={tz}")).await;
    expect("GET", "/api/garage", &g, 200);
    let s = &g.body["streak"];
    assert_eq!((s["current_days"].as_i64(), s["best_days"].as_i64(), s["freezes"].as_i64()), (Some(5), Some(5), Some(0)));
    assert_eq!((s["today_done"].as_bool(), s["at_risk"].as_bool()), (Some(true), Some(false)));
    // A zone 26 h behind sees another local date.
    let g = app.get("/api/garage?tz=Etc/GMT%2B12").await;
    expect("GET", "/api/garage", &g, 200);
    assert_ne!(g.body["streak"]["local_date"].as_str(), Some(today.to_string().as_str()));

    let r = app.get("/api/garage?tz=Not/AZone").await;
    expect("GET", "/api/garage", &r, 422);
    assert!(r.body["errors"]["tz"].is_array());
    expect("GET", "/api/garage", &TestApp::new().await.get("/api/garage").await, 401);
}

#[tokio::test]
async fn seeded_records_trophies_fluency() {
    let app = TestApp::authed().await;
    let bank = bank_id(&app, "Web & Systems Engineering").await;
    let c = app.get(&format!("/api/banks/{bank}/courses")).await;
    expect("GET", "/api/banks/{bank_id}/courses", &c, 200);
    let course = &c.body["items"][0];
    let par = course["par_ms"].as_i64().expect("par");
    let m = &course["medal_ms"];
    assert_eq!((m["diamond"].as_i64(), m["gold"].as_i64(), m["silver"].as_i64(), m["bronze"].as_i64()), (Some(par), Some(par * 6 / 5), Some(par * 3 / 2), Some(par * 2)));
    let rec = &course["record"];
    assert_eq!(rec["attempts"], 4);
    let runs = course["runs"].as_array().expect("runs");
    let times: Vec<i64> = runs.iter().filter_map(|r| r["official_ms"].as_i64()).collect();
    assert!(times.windows(2).all(|w| w[1] < w[0]), "seeded runs improve: {times:?}");
    assert_eq!(rec["pb_ms"].as_i64(), times.last().copied());
    assert!(rec["sum_of_best_ms"].as_i64().is_some_and(|s| s <= times[3]));

    let g = app.get(&format!("/api/banks/{bank}/courses/1/ghost")).await;
    expect("GET", "/api/banks/{bank_id}/courses/{seed}/ghost", &g, 200);
    let gates = g.body["pb"]["gates"].as_array().expect("ghost");
    assert!(gates.len() >= 40);
    assert_eq!(gates.last().and_then(|x| x["t_ms"].as_i64()), rec["pb_ms"].as_i64());

    let t = app.get("/api/trophies").await;
    expect("GET", "/api/trophies", &t, 200);
    let medals = &t.body["medals"];
    let n: i64 = ["diamond", "gold", "silver", "bronze"].iter().filter_map(|k| medals[k].as_i64()).sum();
    assert_eq!(n, 2, "two seeded courses with a medal");
    assert!(!t.body["titles"].as_array().expect("titles").is_empty());
    assert_eq!(t.body["banks"].as_array().map(Vec::len), Some(3));
    expect("GET", "/api/trophies", &TestApp::new().await.get("/api/trophies").await, 401);

    // fluency on banks and items
    let b = app.get(&format!("/api/banks/{bank}")).await;
    expect("GET", "/api/banks/{bank_id}", &b, 200);
    let f = &b.body["fluency"];
    let total: i64 = ["new", "learned", "fluent", "locked"].iter().filter_map(|k| f[k].as_i64()).sum();
    assert_eq!(total, 40);
    assert!(f["fluent"].as_i64().unwrap_or(0) + f["locked"].as_i64().unwrap_or(0) > 0, "{f}");
    let it = app.get(&format!("/api/banks/{bank}/items?sort=fluency&order=desc&limit=200")).await;
    expect("GET", "/api/banks/{bank_id}/items", &it, 200);
    let rank = |l: &str| ["new", "learned", "fluent", "locked"].iter().position(|x| *x == l).unwrap_or(9);
    let levels: Vec<usize> = it.body["items"].as_array().expect("items").iter().filter_map(|i| i["fluency"].as_str()).map(rank).collect();
    assert_eq!(levels.len(), 40);
    assert!(levels.windows(2).all(|w| w[0] >= w[1]));
}
