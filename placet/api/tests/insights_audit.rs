//! Insights figures and the audit log (filters, keyset pagination, append-only).

mod common;

use common::{expect, TestApp, NURSE};
use serde_json::Value;

#[tokio::test]
async fn insights_windows_and_errors() {
    let app = TestApp::authed().await;
    let r = app.get("/api/insights").await;
    expect("GET", "/api/insights", &r, 200);
    assert_eq!(r.body["days"], 30);
    let r90 = app.get("/api/insights?days=90&top=5").await;
    expect("GET", "/api/insights", &r90, 200);
    let b = &r90.body;
    let decided = b["decided_total"].as_i64().unwrap();
    assert!(decided >= 25, "seeded decisions over 90 days: {decided}");
    assert!(decided >= r.body["decided_total"].as_i64().unwrap());
    assert_eq!(b["sla"]["total"], decided);
    let (met, total) = (b["sla"]["met"].as_i64().unwrap(), b["sla"]["total"].as_i64().unwrap());
    assert_eq!(b["sla"]["rate_bp"].as_i64().unwrap(), (met * 10_000 + total / 2) / total);
    assert!(b["turnaround"]["median_minutes"].as_i64().unwrap() <= b["turnaround"]["p90_minutes"].as_i64().unwrap());
    let series = b["turnaround"]["series"].as_array().unwrap();
    assert_eq!(series.len(), 2);
    let points: i64 = series.iter().flat_map(|s| s["points"].as_array().unwrap()).map(|p| p["count"].as_i64().unwrap()).sum();
    assert_eq!(points, decided);
    let actions: Vec<&str> = b["outcomes"].as_array().unwrap().iter().map(|o| o["action"].as_str().unwrap()).collect();
    assert_eq!(actions, vec!["approve", "deny", "route_to_physician", "request_info"]);
    let rates = b["override_rates"].as_array().unwrap();
    assert!(!rates.is_empty() && rates.len() <= 5);
    let key = |v: &Value| v["rate_bp"].as_i64().unwrap_or(-1);
    assert!(rates.windows(2).all(|w| key(&w[0]) >= key(&w[1])), "rate desc");
    assert!(rates[0]["overridden"].as_i64().unwrap() >= 1, "seed has overrides: {rates:?}");
    assert!(b["ready_on_arrival"]["total"].as_i64().unwrap() >= 60);

    for bad in ["days=7", "top=0", "top=51", "days=abc"] {
        expect("GET", "/api/insights", &app.get(&format!("/api/insights?{bad}")).await, 400);
    }
    let anon = TestApp::new().await;
    expect("GET", "/api/insights", &anon.get("/api/insights").await, 401);
}

#[tokio::test]
async fn audit_filters_pagination_and_append_only() {
    let app = TestApp::authed_as(NURSE).await;
    let r = app.get("/api/audit?limit=20").await;
    expect("GET", "/api/audit", &r, 200);
    let first = r.body["items"].as_array().unwrap().clone();
    assert_eq!(first.len(), 20);
    let ats: Vec<&str> = first.iter().map(|i| i["at"].as_str().unwrap()).collect();
    assert!(ats.windows(2).all(|w| w[0] >= w[1]), "newest first");
    let cursor = r.body["next_cursor"].as_str().unwrap().to_string();
    let r2 = app.get(&format!("/api/audit?limit=20&cursor={cursor}")).await;
    expect("GET", "/api/audit", &r2, 200);
    let second = r2.body["items"].as_array().unwrap();
    let ids1: Vec<i64> = first.iter().map(|i| i["id"].as_i64().unwrap()).collect();
    assert!(second.iter().all(|i| !ids1.contains(&i["id"].as_i64().unwrap())), "no overlap between pages");
    assert!(second[0]["at"].as_str().unwrap() <= ats[19]);

    // walk everything: total == row count
    let mut cursor: Option<String> = None;
    let mut seen = 0;
    loop {
        let url = match &cursor {
            Some(c) => format!("/api/audit?limit=100&cursor={c}"),
            None => "/api/audit?limit=100".to_string(),
        };
        let p = app.get(&url).await;
        seen += p.body["items"].as_array().unwrap().len();
        match p.body["next_cursor"].as_str() {
            Some(c) => cursor = Some(c.to_string()),
            None => break,
        }
    }
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM audit_log").fetch_one(&app.pool).await.unwrap();
    assert_eq!(seen as i64, n);

    let r = app.get("/api/audit?action=denied").await;
    expect("GET", "/api/audit", &r, 200);
    let items = r.body["items"].as_array().unwrap();
    assert!(!items.is_empty() && items.iter().all(|i| i["action"] == "denied" && i["actor"]["role"] != "nurse"));
    assert!(items.iter().all(|i| i["note"].is_string()), "denials carry the rationale");
    let member = items[0]["member_id"].as_str().unwrap().to_string();
    let r = app.get(&format!("/api/audit?member_id={member}")).await;
    expect("GET", "/api/audit", &r, 200);
    assert!(r.body["items"].as_array().unwrap().iter().all(|i| i["member_id"] == member.as_str()));
    let nurse_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE role = 'nurse'").fetch_one(&app.pool).await.unwrap();
    let r = app.get(&format!("/api/audit?actor_id={nurse_id}&action=override_set")).await;
    expect("GET", "/api/audit", &r, 200);
    assert!(r.body["items"].as_array().unwrap().iter().all(|i| i["actor"]["id"] == nurse_id));
    let today = chrono::Utc::now().date_naive();
    let r = app.get(&format!("/api/audit?from={}&to={today}", today - chrono::Duration::days(7))).await;
    expect("GET", "/api/audit", &r, 200);
    let r = app.get("/api/audit?from=2001-01-01&to=2001-01-02").await;
    expect("GET", "/api/audit", &r, 200);
    assert_eq!(r.body["items"], serde_json::json!([]));
    assert!(r.body["next_cursor"].is_null());

    for bad in ["cursor=nope", "limit=101", "action=edited", "member_id=123", "from=2026-13-01", "actor_id=0"] {
        expect("GET", "/api/audit", &app.get(&format!("/api/audit?{bad}")).await, 400);
    }
    let anon = TestApp::new().await;
    expect("GET", "/api/audit", &anon.get("/api/audit").await, 401);

    let err = sqlx::query("DELETE FROM audit_log").execute(&app.pool).await;
    assert!(err.is_err(), "append-only");
    let err = sqlx::query("UPDATE audit_log SET summary = 'x'").execute(&app.pool).await;
    assert!(err.is_err(), "append-only");
}
