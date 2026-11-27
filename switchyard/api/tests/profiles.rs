//! Profiles, ingest, catalog and the live runner end to end (ingest -> tick -> enrollment,
//! outbox, live trace), happy + error paths vs the contract.

mod common;

use chrono::Utc;
use common::{expect, TestApp};
use serde_json::{json, Value};
use switchyard_api::runner;

async fn journey_id(app: &TestApp, name: &str) -> i64 {
    let r = app.get("/api/journeys").await;
    r.body.as_array().and_then(|l| l.iter().find(|j| j["name"] == name)).and_then(|j| j["id"].as_i64()).expect("journey")
}

#[tokio::test]
async fn profiles_search_detail_and_trace() {
    let app = TestApp::authed().await;
    let r = app.get("/api/profiles").await;
    expect("GET", "/api/profiles", &r, 200);
    assert_eq!((r.body["total"].as_i64(), r.body["page_size"].as_i64()), (Some(5000), Some(50)));
    let s = app.get("/api/profiles?q=LOVELACE&page=1&page_size=5").await;
    expect("GET", "/api/profiles", &s, 200);
    let items = s.body["items"].as_array().expect("items");
    assert!(!items.is_empty() && items.len() <= 5);
    assert!(items.iter().all(|p| p["name"].as_str().unwrap_or("").contains("Lovelace") || p["email"].as_str().unwrap_or("").contains("lovelace")));
    let none = app.get("/api/profiles?q=%25%25").await;
    expect("GET", "/api/profiles", &none, 200);
    assert_eq!(none.body["total"], 0, "LIKE wildcards are escaped");
    expect("GET", "/api/profiles", &app.get("/api/profiles?page_size=500").await, 422);
    expect("GET", "/api/profiles", &app.get("/api/profiles?page=0").await, 422);

    // A profile with memberships and outbox items from the seeded live journeys.
    let pid: i64 = sqlx::query_scalar("SELECT profile_id FROM outbox WHERE status = 'sent' ORDER BY id LIMIT 1")
        .fetch_one(&app.pool)
        .await
        .expect("seeded outbox");
    let d = app.get(&format!("/api/profiles/{pid}")).await;
    expect("GET", "/api/profiles/{id}", &d, 200);
    assert!(!d.body["memberships"].as_array().expect("m").is_empty());
    assert!(!d.body["outbox"].as_array().expect("o").is_empty());
    assert!(d.body["recent_events"].as_array().map_or(0, Vec::len) <= 20);
    expect("GET", "/api/profiles/{id}", &app.get("/api/profiles/999999").await, 404);

    let jid = d.body["memberships"][0]["journey_id"].as_i64().expect("jid");
    let t = app.get(&format!("/api/profiles/{pid}/trace?journey_id={jid}")).await;
    expect("GET", "/api/profiles/{id}/trace", &t, 200);
    assert_eq!(t.body["source"], "live");
    assert_eq!(t.body["steps"][0]["outcome"], "entered");
    let winback = journey_id(&app, "Win-back").await;
    expect("GET", "/api/profiles/{id}/trace", &app.get(&format!("/api/profiles/{pid}/trace?journey_id={winback}")).await, 404);
    expect("GET", "/api/profiles/{id}/trace", &app.get(&format!("/api/profiles/{pid}/trace")).await, 404);
    expect("GET", "/api/profiles", &TestApp::new().await.get("/api/profiles").await, 401);
}

#[tokio::test]
async fn ingest_validates_and_dedupes() {
    let app = TestApp::authed().await;
    let batch = json!({"events": [
        {"profile": "ext_1", "name": "session_start", "client_id": "c-1", "props": {"platform": "web"}, "traits": {"plan": "free", "first_name": "Eve"}},
        {"profile": "ext_1", "name": "add_to_cart", "client_id": "c-1"},
        {"profile": "ext_2", "name": "session_start"}
    ]});
    let r = app.post("/api/events", batch).await;
    expect("POST", "/api/events", &r, 202);
    assert_eq!(r.body, json!({"accepted": 2, "duplicates": 1, "profiles_created": 2}));
    let again = app.post("/api/events", json!({"events": [{"profile": "ext_1", "name": "session_start", "client_id": "c-1"}]})).await;
    expect("POST", "/api/events", &again, 202);
    assert_eq!(again.body, json!({"accepted": 0, "duplicates": 1, "profiles_created": 0}));
    let bad = app.post("/api/events", json!({"events": [{"profile": "", "name": "Bad Name", "ts": "2001-01-01T00:00:00Z", "traits": {"timezone": "Nowhere/City"}}]})).await;
    expect("POST", "/api/events", &bad, 422);
    for k in ["events.0.profile", "events.0.name", "events.0.ts", "events.0.traits.timezone"] {
        assert!(bad.body["errors"][k].is_array(), "missing {k}: {}", bad.body);
    }
    let many: Vec<Value> = (0..1001).map(|i| json!({"profile": format!("p{i}"), "name": "x"})).collect();
    let big = app.post("/api/events", json!({"events": many})).await;
    expect("POST", "/api/events", &big, 422);
    expect("POST", "/api/events", &TestApp::new().await.post("/api/events", json!({"events": []})).await, 401);
    // Request size cap (1 MiB) rejects oversized bodies before parsing.
    let huge = json!({"events": [{"profile": "p", "name": "x", "props": {"blob": "x".repeat(1_100_000)}}]});
    let r = app.post("/api/events", huge).await;
    assert_eq!(r.status.as_u16(), 400, "template maps body-limit rejections to bad-request");
    assert!(r.body["detail"].as_str().unwrap_or("").contains("length limit"), "{}", r.body);
}

#[tokio::test]
async fn catalog_lists_events_and_attributes() {
    let app = TestApp::authed().await;
    let c = app.get("/api/catalog").await;
    expect("GET", "/api/catalog", &c, 200);
    let events: Vec<&str> = c.body["events"].as_array().expect("events").iter().filter_map(Value::as_str).collect();
    for e in ["add_to_cart", "plan_upgraded", "purchase", "session_start", "signup"] {
        assert!(events.contains(&e), "{e}");
    }
    let attrs = c.body["attributes"].as_array().expect("attrs");
    assert!(attrs.iter().any(|a| a["key"] == "plan" && a["type"] == "string"));
    assert!(attrs.iter().any(|a| a["key"] == "seats" && a["type"] == "number"));
    assert!(attrs.iter().any(|a| a["key"] == "signed_up_at" && a["type"] == "timestamp"));
    expect("GET", "/api/catalog", &TestApp::new().await.get("/api/catalog").await, 401);
}

async fn outbox_count(app: &TestApp, pid: i64) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM outbox WHERE profile_id = $1").bind(pid).fetch_one(&app.pool).await.expect("count")
}

#[tokio::test]
async fn live_runner_enrolls_sends_waits_and_converts() {
    let app = TestApp::authed().await;
    let onboarding = journey_id(&app, "Onboarding").await;
    let cart = journey_id(&app, "Cart abandonment").await;
    let r = app
        .post("/api/events", json!({"events": [{"profile": "live_1", "name": "signup",
            "traits": {"email": "nia@example.com", "first_name": "Nia", "timezone": "Europe/Berlin", "plan": "trial"}}]}))
        .await;
    expect("POST", "/api/events", &r, 202);
    let stats = runner::tick(&app.pool, Utc::now(), false).await.expect("tick");
    assert!(stats.events >= 1, "{stats:?}");
    let pid = app.get("/api/profiles?q=live_1").await.body["items"][0]["id"].as_i64().expect("pid");

    let d = app.get(&format!("/api/profiles/{pid}")).await;
    expect("GET", "/api/profiles/{id}", &d, 200);
    let m = d.body["memberships"].as_array().and_then(|m| m.iter().find(|m| m["journey_id"] == onboarding)).cloned().expect("enrolled");
    let treated = m["holdout_arm"] == "treat";
    if treated {
        assert_eq!((m["status"].as_str(), m["current_node_id"].as_str()), (Some("active"), Some("wait1d")));
        let o = &d.body["outbox"][0];
        assert_eq!((o["template_name"].as_str(), o["status"].as_str()), (Some("Welcome #1"), Some("sent")));
    } else {
        assert_eq!(m["status"], "completed");
    }
    let t = app.get(&format!("/api/profiles/{pid}/trace?journey_id={onboarding}")).await;
    expect("GET", "/api/profiles/{id}/trace", &t, 200);
    let outcomes: Vec<&str> = t.body["steps"].as_array().expect("steps").iter().filter_map(|s| s["outcome"].as_str()).collect();
    assert_eq!(outcomes[..2], ["entered", "branched"]);

    // Idempotent: another tick writes nothing new.
    let before = outbox_count(&app, pid).await;
    runner::tick(&app.pool, Utc::now(), false).await.expect("tick");
    assert_eq!(outbox_count(&app, pid).await, before);

    // Due wake-up: the delay ends, the split runs, the next message is decided.
    if treated {
        sqlx::query("UPDATE enrollments SET wake_at = now() - interval '1 second' WHERE profile_id = $1 AND status = 'active'")
            .bind(pid)
            .execute(&app.pool)
            .await
            .expect("update");
        let s = runner::tick(&app.pool, Utc::now(), false).await.expect("tick");
        assert!(s.woke >= 1);
        // The nudge is a push: sent/suppressed exactly once, or deferred by quiet hours (Europe/Berlin night).
        let deferred: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM enrollments WHERE profile_id = $1 AND node_id = 'nudge' AND wake_at > now())",
        )
        .bind(pid)
        .fetch_one(&app.pool)
        .await
        .expect("deferred");
        assert!(deferred || outbox_count(&app, pid).await == before + 1);
    }

    // Cart abandonment: wait-for-event exits on purchase and converts.
    app.post("/api/events", json!({"events": [{"profile": "live_1", "name": "add_to_cart"}]})).await;
    runner::tick(&app.pool, Utc::now(), false).await.expect("tick");
    let st: (String, Option<String>) =
        sqlx::query_as("SELECT status, waiting_event FROM enrollments WHERE profile_id = $1 AND journey_id = $2")
            .bind(pid)
            .bind(cart)
            .fetch_one(&app.pool)
            .await
            .expect("cart enrollment");
    assert_eq!(st, ("active".to_string(), Some("purchase".to_string())));
    app.post("/api/events", json!({"events": [{"profile": "live_1", "name": "purchase"}]})).await;
    runner::tick(&app.pool, Utc::now(), false).await.expect("tick");
    let done: (String, bool, String) = sqlx::query_as(
        "SELECT status, converted_at IS NOT NULL, node_id FROM enrollments WHERE profile_id = $1 AND journey_id = $2",
    )
    .bind(pid)
    .bind(cart)
    .fetch_one(&app.pool)
    .await
    .expect("cart enrollment");
    assert_eq!(done, ("completed".to_string(), true, "bought".to_string()));
}
