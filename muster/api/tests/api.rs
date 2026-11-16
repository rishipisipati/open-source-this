//! Endpoint tests: a happy path and an error path for every endpoint, plus the domain flows
//! (hysteresis, run execution, rollout circuit breaker, ticker, simulator, SSE).

mod common;

use std::collections::HashMap;
use std::time::Duration;

use axum::http::{header, Method, StatusCode};
use common::{assert_problem, random_id, TestApp, DEMO_TOKEN, PASSWORD};
use http_body_util::BodyExt;
use muster_api::models::{CheckinMetrics, CheckinRequest, CheckinResult, JobKind, JobStatus};
use muster_api::{ingest, patches, ticker, MIGRATOR};
use serde_json::{json, Value};
use sqlx::PgPool;
use uuid::Uuid;

fn checkin(cpu: f32, mem: f32, disk_free: f32, results: Vec<CheckinResult>) -> CheckinRequest {
    CheckinRequest {
        agent_version: "test-1.0".into(),
        uptime_seconds: 1000,
        metrics: CheckinMetrics { cpu, mem, disk_free },
        pending_patches: vec![],
        results,
    }
}

// ------------------------------------------------------------------ auth

#[sqlx::test(migrator = "MIGRATOR")]
async fn login_sets_secure_session_cookie(pool: PgPool) {
    let mut app = TestApp::new(pool).await;
    let r = app.login("Admin@Muster.Local", PASSWORD).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["user"]["display_name"], "Demo Admin");
    let cookie = r.headers.get(header::SET_COOKIE).and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
    assert!(cookie.starts_with("muster_session="));
    assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Lax") && cookie.contains("Path=/"));
    let me = app.get("/api/auth/me").await;
    assert_eq!(me.status, StatusCode::OK);
    assert_eq!(me.json["user"]["email"], "admin@muster.local");
    // Session token is stored hashed, never raw.
    let raw = app.cookie.clone().unwrap_or_default().replace("muster_session=", "");
    let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions WHERE token_hash = $1")
        .bind(raw.as_bytes())
        .fetch_one(&app.state.db)
        .await
        .unwrap();
    assert_eq!(stored, 0);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn login_errors(pool: PgPool) {
    let mut app = TestApp::new(pool).await;
    let r = app.login("admin@muster.local", "wrong-password").await;
    assert_problem(&r, StatusCode::UNAUTHORIZED, "invalid_credentials");
    let r = app.login("", "").await;
    assert_problem(&r, StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let body = json!({"email": "admin@muster.local", "password": PASSWORD});
    let r = app.send(Method::POST, "/api/auth/login", Some(body.clone()), false).await;
    assert_problem(&r, StatusCode::FORBIDDEN, "bad_origin");
    // No socket address -> the limiter cannot key the attempt -> fail closed.
    let mut req = app.request(Method::POST, "/api/auth/login", Some(body), true);
    req.extensions_mut().clear();
    let r = app.call(req).await;
    assert_problem(&r, StatusCode::TOO_MANY_REQUESTS, "rate_limited");
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn login_locks_after_five_failures(pool: PgPool) {
    let mut app = TestApp::new(pool).await;
    for email in ["admin@muster.local", "nobody@muster.local"] {
        for _ in 0..5 {
            let r = app.login(email, "nope-nope-nope").await;
            assert_eq!(r.status, StatusCode::UNAUTHORIZED);
        }
        let r = app.login(email, PASSWORD).await;
        assert_problem(&r, StatusCode::TOO_MANY_REQUESTS, "rate_limited");
        let retry: u64 = r.headers.get(header::RETRY_AFTER).and_then(|v| v.to_str().ok()?.parse().ok()).unwrap_or(0);
        assert!((1..=60).contains(&retry), "retry-after {retry}");
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn me_and_logout(pool: PgPool) {
    let mut app = TestApp::new(pool).await;
    assert_problem(&app.get("/api/auth/me").await, StatusCode::UNAUTHORIZED, "unauthorized");
    assert_problem(&app.post_empty("/api/auth/logout").await, StatusCode::UNAUTHORIZED, "unauthorized");
    app.login("admin@muster.local", PASSWORD).await;
    let r = app.send(Method::POST, "/api/auth/logout", None, false).await;
    assert_problem(&r, StatusCode::FORBIDDEN, "bad_origin");
    let r = app.post_empty("/api/auth/logout").await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let cookie = r.headers.get(header::SET_COOKIE).and_then(|v| v.to_str().ok()).unwrap_or_default();
    assert!(cookie.contains("Max-Age=0"));
    assert_problem(&app.get("/api/auth/me").await, StatusCode::UNAUTHORIZED, "unauthorized");
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn session_slides_and_reissues_cookie(pool: PgPool) {
    let app = TestApp::signed_in(pool).await;
    let r = app.get("/api/auth/me").await;
    assert!(r.headers.get(header::SET_COOKIE).is_none(), "no re-issue within a minute");
    sqlx::query(
        "UPDATE sessions SET last_seen_at = now() - interval '5 minutes', expires_at = now() + interval '1 hour'",
    )
    .execute(&app.state.db)
    .await
    .unwrap();
    let r = app.get("/api/auth/me").await;
    assert_eq!(r.status, StatusCode::OK);
    let cookie = r.headers.get(header::SET_COOKIE).and_then(|v| v.to_str().ok()).unwrap_or_default();
    assert!(cookie.starts_with("muster_session=") && cookie.contains("Max-Age=4"), "{cookie}");
    let left: f64 = sqlx::query_scalar("SELECT extract(epoch FROM expires_at - now())::float8 FROM sessions")
        .fetch_one(&app.state.db)
        .await
        .unwrap();
    assert!(left > 11.0 * 3600.0, "expiry slid to ~12 h, got {left}");
    // Expired sessions are rejected.
    sqlx::query("UPDATE sessions SET expires_at = now() - interval '1 second'").execute(&app.state.db).await.unwrap();
    assert_problem(&app.get("/api/auth/me").await, StatusCode::UNAUTHORIZED, "unauthorized");
}

// ------------------------------------------------------------------ fleet

#[sqlx::test(migrator = "MIGRATOR")]
async fn fleet_snapshot(pool: PgPool) {
    let mut app = TestApp::new(pool).await;
    assert_problem(&app.get("/api/fleet").await, StatusCode::UNAUTHORIZED, "unauthorized");
    app.login("admin@muster.local", PASSWORD).await;
    let r = app.get("/api/fleet").await;
    assert_eq!(r.status, StatusCode::OK);
    let devices = r.json["devices"].as_array().cloned().unwrap_or_default();
    assert_eq!(devices.len(), 240);
    assert_eq!(r.json["summary"]["total"], 240);
    assert_eq!(r.json["sample_interval_seconds"], 30);
    assert!(r.json["tags"].as_array().is_some_and(|t| t.iter().any(|x| x == "sql")));
    let db = devices.iter().find(|d| d["hostname"] == "nw-db-01").cloned().unwrap_or_default();
    assert_eq!(db["status"], "degraded");
    assert_eq!(db["worst_severity"], "warning");
    assert!(db["health"].as_u64().is_some_and(|h| h >= 3));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn fleet_stream_emits_hello_and_events(pool: PgPool) {
    let mut app = TestApp::new(pool).await;
    assert_problem(&app.get("/api/fleet/stream").await, StatusCode::UNAUTHORIZED, "unauthorized");
    app.login("admin@muster.local", PASSWORD).await;
    let resp =
        tower::ServiceExt::oneshot(app.router.clone(), app.request(Method::GET, "/api/fleet/stream", None, false))
            .await
            .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(resp.headers()[header::CONTENT_TYPE].to_str().unwrap_or_default().starts_with("text/event-stream"));
    let mut body = resp.into_body();
    let mut text = String::new();
    // hello first
    while !text.contains("\n\n") {
        let frame = tokio::time::timeout(Duration::from_secs(5), body.frame()).await.unwrap().unwrap().unwrap();
        text.push_str(&String::from_utf8_lossy(frame.data_ref().map(|b| b.as_ref()).unwrap_or_default()));
    }
    assert!(text.starts_with("event: hello"), "{text}");
    // a check-in + ticker pass produces a fleet.delta
    let dev = app.device_id("HD-OP-03").await;
    ingest::checkin(&app.state, dev, checkin(12.0, 40.0, 60.0, vec![])).await.unwrap();
    muster_api::fleet::emit_delta(&app.state).await.unwrap();
    while !text.contains("fleet.delta") {
        let frame = tokio::time::timeout(Duration::from_secs(5), body.frame()).await.unwrap().unwrap().unwrap();
        text.push_str(&String::from_utf8_lossy(frame.data_ref().map(|b| b.as_ref()).unwrap_or_default()));
    }
    assert!(text.contains(&dev.to_string()));

    // Reconnect with a stale Last-Event-ID -> resync(gap) after hello.
    let mut req = app.request(Method::GET, "/api/fleet/stream", None, false);
    req.headers_mut().insert("last-event-id", "0".parse().unwrap());
    let mut body = tower::ServiceExt::oneshot(app.router.clone(), req).await.unwrap().into_body();
    let mut text = String::new();
    while !text.contains("resync") {
        let frame = tokio::time::timeout(Duration::from_secs(5), body.frame()).await.unwrap().unwrap().unwrap();
        text.push_str(&String::from_utf8_lossy(frame.data_ref().map(|b| b.as_ref()).unwrap_or_default()));
    }
    assert!(text.contains("\"reason\":\"gap\""));
}

// ------------------------------------------------------------------ clients and devices

#[sqlx::test(migrator = "MIGRATOR")]
async fn clients_list(pool: PgPool) {
    let mut app = TestApp::new(pool).await;
    assert_problem(&app.get("/api/clients").await, StatusCode::UNAUTHORIZED, "unauthorized");
    app.login("admin@muster.local", PASSWORD).await;
    let r = app.get("/api/clients").await;
    assert_eq!(r.status, StatusCode::OK);
    let items = r.json["items"].as_array().cloned().unwrap_or_default();
    assert_eq!(items.len(), 6);
    let total: u64 = items.iter().filter_map(|c| c["device_count"].as_u64()).sum();
    assert_eq!(total, 240);
    let nw = items.iter().find(|c| c["slug"] == "northwind-logistics").cloned().unwrap_or_default();
    assert!(nw["tally"]["open_alerts"].as_u64().is_some_and(|n| n >= 1));
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn devices_search_and_paginate(pool: PgPool) {
    let app = TestApp::signed_in(pool).await;
    let r = app.get("/api/devices?q=hd-op&limit=5").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["total"], 16);
    let first: Vec<String> =
        r.json["items"].as_array().unwrap().iter().map(|d| d["hostname"].as_str().unwrap().into()).collect();
    assert_eq!(first[0], "HD-OP-01");
    let cursor = r.json["next_cursor"].as_str().unwrap().to_string();
    let r2 = app.get(&format!("/api/devices?q=hd-op&limit=5&cursor={cursor}")).await;
    assert_eq!(r2.json["items"][0]["hostname"], "HD-OP-06");
    let r = app.get("/api/devices?tag=sql&os=linux").await;
    assert_eq!(r.json["total"], 2);
    let r = app.get("/api/devices?status=degraded").await;
    assert!(r.json["items"].as_array().unwrap().iter().all(|d| d["status"] == "degraded"));
    // LIKE wildcards are literal.
    assert_eq!(app.get("/api/devices?q=%25").await.json["total"], 0);
    assert_problem(&app.get("/api/devices?limit=0").await, StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_problem(&app.get("/api/devices?os=beos").await, StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_problem(
        &app.get("/api/devices?cursor=garbage").await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn device_detail(pool: PgPool) {
    let app = TestApp::signed_in(pool).await;
    let id = app.device_id("HD-FRONTDESK-02").await;
    let r = app.get(&format!("/api/devices/{id}")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["client_name"], "Harbor Dental");
    assert_eq!(r.json["agent_version"], "sim-1.0.0");
    assert!(!r.json["recent_runs"].as_array().unwrap().is_empty(), "seeded run history");
    assert!(r.json["pending_patches"].is_array());
    let db = app.device_id("nw-db-01").await;
    let r = app.get(&format!("/api/devices/{db}")).await;
    assert_eq!(r.json["open_alerts"][0]["monitor_name"], "Disk low");
    assert_problem(&app.get(&format!("/api/devices/{}", random_id())).await, StatusCode::NOT_FOUND, "not_found");
    assert_problem(&app.get("/api/devices/not-a-uuid").await, StatusCode::NOT_FOUND, "not_found");
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn device_samples(pool: PgPool) {
    let app = TestApp::signed_in(pool).await;
    let id = app.device_id("nw-db-01").await;
    let r = app.get(&format!("/api/devices/{id}/samples?window=1h&points=60")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["bucket_seconds"], 60);
    let pts = r.json["points"].as_array().unwrap();
    assert!(pts.len() >= 50 && pts.len() <= 61, "{}", pts.len());
    assert!(r.json["thresholds"].as_array().unwrap().iter().any(|t| t["metric"] == "disk_free"));
    let r = app.get(&format!("/api/devices/{id}/samples")).await;
    assert_eq!(r.json["bucket_seconds"], 300);
    assert_problem(
        &app.get(&format!("/api/devices/{}/samples", random_id())).await,
        StatusCode::NOT_FOUND,
        "not_found",
    );
}

// ------------------------------------------------------------------ alerts

async fn alert_id(app: &TestApp, query: &str) -> String {
    let r = app.get(&format!("/api/alerts?{query}")).await;
    r.json["items"][0]["id"].as_str().unwrap_or_default().to_string()
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn alerts_list_and_filters(pool: PgPool) {
    let mut app = TestApp::new(pool).await;
    assert_problem(&app.get("/api/alerts").await, StatusCode::UNAUTHORIZED, "unauthorized");
    app.login("admin@muster.local", PASSWORD).await;
    let r = app.get("/api/alerts").await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.json["items"].as_array().unwrap().iter().all(|a| a["state"] == "open"));
    let all = app.get("/api/alerts?state=open&state=acknowledged&state=resolved&limit=500").await;
    let n = all.json["total"].as_i64().unwrap();
    assert!(n >= 25, "~30 seeded alerts, got {n}");
    // Sorted severity then opened_at desc; keyset pages cover everything exactly once.
    let mut seen = Vec::new();
    let mut cursor = String::new();
    loop {
        let r = app.get(&format!("/api/alerts?state=open&state=acknowledged&state=resolved&limit=7{cursor}")).await;
        for a in r.json["items"].as_array().unwrap() {
            seen.push((a["severity"].as_str().unwrap().to_string(), a["id"].as_str().unwrap().to_string()));
        }
        match r.json["next_cursor"].as_str() {
            Some(c) => cursor = format!("&cursor={c}"),
            None => break,
        }
    }
    assert_eq!(seen.len() as i64, n);
    let rank = |s: &str| ["critical", "warning", "info"].iter().position(|x| *x == s).unwrap();
    assert!(seen.windows(2).all(|w| rank(&w[0].0) <= rank(&w[1].0)));
    let r = app.get("/api/alerts?state=resolved&severity=critical&q=").await;
    assert!(r.json["items"]
        .as_array()
        .unwrap()
        .iter()
        .all(|a| a["severity"] == "critical" && a["state"] == "resolved"));
    let r = app.get("/api/alerts?state=open&q=nw-db").await;
    assert_eq!(r.json["items"][0]["hostname"], "nw-db-01");
    assert_problem(&app.get("/api/alerts?severity=loud").await, StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn alert_detail_explains(pool: PgPool) {
    let app = TestApp::signed_in(pool).await;
    let id = alert_id(&app, "state=open&q=nw-db").await;
    let r = app.get(&format!("/api/alerts/{id}")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["rule"]["text"], "Free disk below 15% for 2 consecutive samples");
    assert!(r.json["hysteresis"]["text"]
        .as_str()
        .unwrap()
        .starts_with("Opens after 2 breaches. Auto-resolves after 4 healthy samples."));
    let ev = r.json["evidence"].as_array().unwrap();
    assert_eq!(ev.len(), 12);
    assert_eq!(ev.iter().filter(|e| e["breached"] == true).count(), 2);
    assert_eq!(r.json["timeline"][0]["kind"], "opened");
    assert_eq!(r.json["timeline"][0]["actor"], "auto");
    assert_problem(&app.get(&format!("/api/alerts/{}", random_id())).await, StatusCode::NOT_FOUND, "not_found");
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn alert_ack_resolve_reopen(pool: PgPool) {
    let app = TestApp::signed_in(pool).await;
    let id = alert_id(&app, "state=open&q=nw-db").await;
    let mut rx = app.state.events.subscribe();
    // ack
    let r = app.send(Method::POST, &format!("/api/alerts/{id}/ack"), None, false).await;
    assert_problem(&r, StatusCode::FORBIDDEN, "bad_origin");
    let r = app.post_empty(&format!("/api/alerts/{id}/ack")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["state"], "acknowledged");
    assert!(r.json["acknowledged_at"].is_string());
    assert_eq!(app.post_empty(&format!("/api/alerts/{id}/ack")).await.status, StatusCode::OK, "idempotent");
    let ev = rx.recv().await.unwrap();
    assert_eq!(ev.event, "alert.updated");
    // undo ack
    let r = app.post_empty(&format!("/api/alerts/{id}/reopen")).await;
    assert_eq!(r.json["state"], "open");
    assert!(r.json["acknowledged_at"].is_null());
    // resolve
    let r = app.post_empty(&format!("/api/alerts/{id}/resolve")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["resolved_by"], "user");
    assert_problem(&app.post_empty(&format!("/api/alerts/{id}/resolve")).await, StatusCode::CONFLICT, "invalid_state");
    assert_problem(&app.post_empty(&format!("/api/alerts/{id}/ack")).await, StatusCode::CONFLICT, "invalid_state");
    let status: String = sqlx::query_scalar("SELECT status FROM devices WHERE hostname = 'nw-db-01'")
        .fetch_one(&app.state.db)
        .await
        .unwrap();
    assert_eq!(status, "online", "no open warning/critical left");
    let detail = app.get(&format!("/api/alerts/{id}")).await;
    assert!(detail.json["hysteresis"]["text"].as_str().unwrap().contains("Resolved manually by Demo Admin."));
    // undo resolve
    let r = app.post_empty(&format!("/api/alerts/{id}/reopen")).await;
    assert_eq!(r.json["state"], "open");
    assert!(r.json["resolved_by"].is_null());
    let kinds: Vec<String> = app.get(&format!("/api/alerts/{id}")).await.json["timeline"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["kind"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(kinds, ["opened", "acknowledged", "reopened", "resolved", "reopened"]);
    // auto-resolved alerts can't be reopened
    let auto: Uuid = sqlx::query_scalar("SELECT id FROM alerts WHERE resolved_by = 'auto' LIMIT 1")
        .fetch_one(&app.state.db)
        .await
        .unwrap();
    assert_problem(&app.post_empty(&format!("/api/alerts/{auto}/reopen")).await, StatusCode::CONFLICT, "invalid_state");
    for action in ["ack", "resolve", "reopen"] {
        let r = app.post_empty(&format!("/api/alerts/{}/{action}", random_id())).await;
        assert_problem(&r, StatusCode::NOT_FOUND, "not_found");
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn reopen_conflicts_with_newer_alert(pool: PgPool) {
    let app = TestApp::signed_in(pool).await;
    let id = alert_id(&app, "state=open&q=nw-db").await;
    app.post_empty(&format!("/api/alerts/{id}/resolve")).await;
    // Device keeps breaching: a new alert opens for the same device + monitor.
    let dev = app.device_id("nw-db-01").await;
    for _ in 0..2 {
        ingest::checkin(&app.state, dev, checkin(20.0, 50.0, 12.0, vec![])).await.unwrap();
    }
    let open: i64 = sqlx::query_scalar("SELECT count(*) FROM alerts WHERE device_id = $1 AND state = 'open'")
        .bind(dev)
        .fetch_one(&app.state.db)
        .await
        .unwrap();
    assert_eq!(open, 1);
    assert_problem(&app.post_empty(&format!("/api/alerts/{id}/reopen")).await, StatusCode::CONFLICT, "invalid_state");
}

// ------------------------------------------------------------------ monitors

fn monitor_body(name: &str) -> Value {
    json!({"name": name, "metric": "disk_free", "comparator": "lt", "threshold": 10, "breach_count": 2,
           "clear_count": 5, "severity": "critical", "scope": "tag", "scope_client_id": null,
           "scope_tag": "sql", "enabled": true})
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn monitors_list_create_update(pool: PgPool) {
    let mut app = TestApp::new(pool).await;
    assert_problem(&app.get("/api/monitors").await, StatusCode::UNAUTHORIZED, "unauthorized");
    app.login("admin@muster.local", PASSWORD).await;
    let r = app.get("/api/monitors").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["items"].as_array().unwrap().len(), 8);
    assert_eq!(r.json["sample_interval_seconds"], 30);
    let r = app.post("/api/monitors", monitor_body("SQL disk")).await;
    assert_eq!(r.status, StatusCode::CREATED);
    assert_eq!(r.json["rule_text"], "Free disk below 10% for 2 consecutive samples");
    assert_eq!(app.state.monitors.get().len(), 9, "cache reloaded");
    let id = r.json["id"].as_str().unwrap().to_string();
    let mut body = monitor_body("SQL disk");
    body["threshold"] = json!(12.5);
    let r = app.put(&format!("/api/monitors/{id}"), body.clone()).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["rule_text"], "Free disk below 12.5% for 2 consecutive samples");
    assert_problem(&app.put(&format!("/api/monitors/{}", random_id()), body).await, StatusCode::NOT_FOUND, "not_found");
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn monitor_validation(pool: PgPool) {
    let app = TestApp::signed_in(pool).await;
    let mut b = monitor_body("Bad");
    b["threshold"] = json!(150);
    b["breach_count"] = json!(0);
    b["scope"] = json!("client");
    let r = app.post("/api/monitors", b).await;
    assert_problem(&r, StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let fields: Vec<&str> = r.json["errors"].as_array().unwrap().iter().filter_map(|e| e["field"].as_str()).collect();
    assert!(fields.contains(&"threshold") && fields.contains(&"breach_count") && fields.contains(&"scope_client_id"));
    let r = app.post("/api/monitors", monitor_body("CPU high")).await;
    assert_problem(&r, StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let r = app.send(Method::POST, "/api/monitors", Some(monitor_body("x")), false).await;
    assert_problem(&r, StatusCode::FORBIDDEN, "bad_origin");
    let r = app.post("/api/monitors", json!({"name": "incomplete"})).await;
    assert_problem(&r, StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
}

// ------------------------------------------------------------------ scripts

fn script_body(name: &str) -> Value {
    json!({"name": name, "language": "powershell", "description": "Restarts the Spooler service.",
           "body": "Restart-Service -Name Spooler -Force; Get-Service Spooler"})
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn scripts_crud(pool: PgPool) {
    let mut app = TestApp::new(pool).await;
    assert_problem(&app.get("/api/scripts").await, StatusCode::UNAUTHORIZED, "unauthorized");
    app.login("admin@muster.local", PASSWORD).await;
    let r = app.get("/api/scripts").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["items"].as_array().unwrap().len(), 8);
    let r = app.post("/api/scripts", script_body("Spooler kick")).await;
    assert_eq!(r.status, StatusCode::CREATED);
    let id = r.json["id"].as_str().unwrap().to_string();
    assert_problem(
        &app.post("/api/scripts", script_body("Clear temp files")).await,
        StatusCode::CONFLICT,
        "name_taken",
    );
    let mut empty = script_body("Empty");
    empty["body"] = json!("   ");
    assert_problem(&app.post("/api/scripts", empty).await, StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let mut b = script_body("Spooler kick v2");
    b["language"] = json!("bash");
    let r = app.put(&format!("/api/scripts/{id}"), b.clone()).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["language"], "bash");
    assert_problem(
        &app.put(&format!("/api/scripts/{id}"), script_body("Disk usage report")).await,
        StatusCode::CONFLICT,
        "name_taken",
    );
    assert_problem(&app.put(&format!("/api/scripts/{}", random_id()), b).await, StatusCode::NOT_FOUND, "not_found");
    let r = app.send(Method::PUT, &format!("/api/scripts/{id}"), Some(script_body("x")), false).await;
    assert_problem(&r, StatusCode::FORBIDDEN, "bad_origin");
}

// ------------------------------------------------------------------ runs + agent jobs

async fn script_id(app: &TestApp, name: &str) -> String {
    let r = app.get("/api/scripts").await;
    r.json["items"].as_array().unwrap().iter().find(|s| s["name"] == name).unwrap()["id"].as_str().unwrap().to_string()
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn runs_create_execute_and_read(pool: PgPool) {
    let app = TestApp::signed_in(pool).await;
    let sid = script_id(&app, "Clear temp files").await;
    let a = app.device_id("HD-OP-01").await;
    let b = app.device_id("HD-OP-02").await;
    let r = app.post("/api/runs", json!({"script_id": sid, "device_ids": [a, b]})).await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.json);
    assert_eq!(r.json["target_count"], 2);
    assert_eq!(r.json["status_counts"]["queued"], 2);
    assert_eq!(r.json["finished"], false);
    let run_id = r.json["id"].as_str().unwrap().to_string();
    assert!(app.state.take_nudges().contains(&a), "simulator nudged");

    // Device a checks in: gets the job, comes back sooner, then reports.
    let resp = ingest::checkin(&app.state, a, checkin(10.0, 40.0, 50.0, vec![])).await.unwrap();
    assert_eq!(resp.jobs.len(), 1);
    assert_eq!(resp.jobs[0].kind, JobKind::Script);
    assert!(resp.jobs[0].body.as_deref().unwrap_or_default().contains("Remove-Item"));
    assert_eq!(resp.next_checkin_seconds, 5);
    let job = resp.jobs[0].job_id;
    let big = "x".repeat(70 * 1024);
    let result = CheckinResult {
        job_id: job,
        status: JobStatus::Failed,
        exit_code: Some(1),
        stdout: big,
        stderr: "Access denied".into(),
    };
    let resp = ingest::checkin(&app.state, a, checkin(10.0, 40.0, 50.0, vec![result])).await.unwrap();
    assert_eq!(resp.next_checkin_seconds, 30);

    let r = app.get(&format!("/api/runs/{run_id}")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["language"], "powershell");
    assert_eq!(r.json["status_counts"]["failed"], 1);
    assert_eq!(r.json["status_counts"]["queued"], 1);
    let res_a = r.json["results"].as_array().unwrap().iter().find(|x| x["hostname"] == "HD-OP-01").cloned().unwrap();
    assert_eq!(res_a["stderr_tail"], "Access denied");
    assert!(res_a["duration_ms"].is_i64());

    let r = app.get(&format!("/api/runs/{run_id}/results/{a}")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["truncated"], true);
    assert_eq!(r.json["stdout"].as_str().unwrap().len(), 64 * 1024);
    assert_problem(
        &app.get(&format!("/api/runs/{run_id}/results/{}", random_id())).await,
        StatusCode::NOT_FOUND,
        "not_found",
    );
    assert_problem(&app.get(&format!("/api/runs/{}", random_id())).await, StatusCode::NOT_FOUND, "not_found");

    let r = app.get("/api/runs?limit=1").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["total"], 3, "2 seeded + 1");
    assert_eq!(r.json["items"][0]["id"], run_id.as_str());
    let c = r.json["next_cursor"].as_str().unwrap().to_string();
    let r2 = app.get(&format!("/api/runs?limit=5&cursor={c}")).await;
    assert_eq!(r2.json["items"].as_array().unwrap().len(), 2);
    assert!(r2.json["next_cursor"].is_null());
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn runs_errors(pool: PgPool) {
    let mut app = TestApp::new(pool).await;
    assert_problem(&app.get("/api/runs").await, StatusCode::UNAUTHORIZED, "unauthorized");
    app.login("admin@muster.local", PASSWORD).await;
    let sid = script_id(&app, "Flush DNS cache").await;
    let a = app.device_id("HD-OP-01").await;
    assert_problem(
        &app.post("/api/runs", json!({"script_id": sid, "device_ids": []})).await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    assert_problem(
        &app.post("/api/runs", json!({"script_id": sid, "device_ids": [a, a]})).await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    assert_problem(
        &app.post("/api/runs", json!({"script_id": random_id(), "device_ids": [a]})).await,
        StatusCode::NOT_FOUND,
        "not_found",
    );
    assert_problem(
        &app.post("/api/runs", json!({"script_id": sid, "device_ids": [a, random_id()]})).await,
        StatusCode::NOT_FOUND,
        "not_found",
    );
    let r = app.send(Method::POST, "/api/runs", Some(json!({"script_id": sid, "device_ids": [a]})), false).await;
    assert_problem(&r, StatusCode::FORBIDDEN, "bad_origin");
}

// ------------------------------------------------------------------ agent check-in

#[sqlx::test(migrator = "MIGRATOR")]
async fn agent_checkin_http(pool: PgPool) {
    let app = TestApp::new(pool).await;
    let body = json!({"agent_version": "1.0.0", "uptime_seconds": 412380,
                      "metrics": {"cpu": 42.46, "mem": 71.4, "disk_free": 38.0},
                      "pending_patches": ["KB5041-3", "KB-UNKNOWN"], "results": []});
    let send = |token: &'static str, body: Value| {
        let mut req = app.request(Method::POST, "/api/agent/checkin", Some(body), false);
        req.headers_mut().insert(header::AUTHORIZATION, format!("Bearer {token}").parse().unwrap());
        app.call(req)
    };
    let r = send(DEMO_TOKEN, body.clone()).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.json);
    assert_eq!(r.json["next_checkin_seconds"], 30);
    assert!(r.json["jobs"].as_array().unwrap().is_empty());
    let (cpu, patches): (f32, i64) = sqlx::query_as(
        "SELECT d.cpu, (SELECT count(*) FROM device_patches dp WHERE dp.device_id = d.id) FROM devices d WHERE hostname = 'HD-FRONTDESK-01'",
    )
    .fetch_one(&app.state.db)
    .await
    .unwrap();
    assert_eq!(cpu, 42.5, "rounded to one decimal");
    assert_eq!(patches, 1, "pending set replaced; unknown KBs ignored");
    assert_problem(&send("wrong-token", body.clone()).await, StatusCode::UNAUTHORIZED, "unauthorized");
    let mut bad = body;
    bad["metrics"]["cpu"] = json!(150);
    assert_problem(&send(DEMO_TOKEN, bad).await, StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_problem(&send(DEMO_TOKEN, json!({"nope": 1})).await, StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn hysteresis_opens_after_n_and_resolves_after_m(pool: PgPool) {
    let app = TestApp::new(pool).await;
    let dev = app.device_id("HD-OP-07").await;
    let mut rx = app.state.events.subscribe();
    let count_open = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM alerts WHERE device_id = $1 AND monitor_name = 'CPU high' AND state = 'open'",
        )
        .bind(dev)
        .fetch_one(&app.state.db)
        .await
        .unwrap()
    };
    // Breach, recover, breach twice: no alert (needs 3 in a row).
    for cpu in [99.0, 20.0, 99.0, 99.0] {
        ingest::checkin(&app.state, dev, checkin(cpu, 40.0, 60.0, vec![])).await.unwrap();
    }
    assert_eq!(count_open().await, 0);
    ingest::checkin(&app.state, dev, checkin(97.0, 40.0, 60.0, vec![])).await.unwrap();
    assert_eq!(count_open().await, 1);
    let ev = rx.recv().await.unwrap();
    assert_eq!(ev.event, "alert.opened");
    assert!(ev.data.contains("CPU high"));
    let (id, status): (Uuid, String) = sqlx::query_as(
        "SELECT a.id, d.status FROM alerts a JOIN devices d ON d.id = a.device_id WHERE a.device_id = $1 AND a.state = 'open'",
    )
    .bind(dev)
    .fetch_one(&app.state.db)
    .await
    .unwrap();
    assert_eq!(status, "degraded");
    let app2 = app;
    // 4 healthy + 1 breach + 5 healthy: resolves only after 5 healthy in a row.
    for cpu in [30.0, 30.0, 30.0, 30.0, 95.0, 30.0, 30.0, 30.0, 30.0] {
        ingest::checkin(&app2.state, dev, checkin(cpu, 40.0, 60.0, vec![])).await.unwrap();
    }
    let state: String =
        sqlx::query_scalar("SELECT state FROM alerts WHERE id = $1").bind(id).fetch_one(&app2.state.db).await.unwrap();
    assert_eq!(state, "open");
    ingest::checkin(&app2.state, dev, checkin(30.0, 40.0, 60.0, vec![])).await.unwrap();
    let (state, by, evidence): (String, String, i64) = sqlx::query_as(
        "SELECT state, resolved_by, (SELECT count(*) FROM alert_evidence WHERE alert_id = $1) FROM alerts WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&app2.state.db)
    .await
    .unwrap();
    assert_eq!((state.as_str(), by.as_str()), ("resolved", "auto"));
    assert!(evidence >= 3 + 5, "breach + clearing samples kept, got {evidence}");
}

// ------------------------------------------------------------------ patches and rollouts

async fn patch_id(app: &TestApp, kb: &str) -> String {
    let r = app.get("/api/patches").await;
    r.json["items"].as_array().unwrap().iter().find(|p| p["kb"] == kb).unwrap()["id"].as_str().unwrap().to_string()
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn patches_and_rollout_lists(pool: PgPool) {
    let mut app = TestApp::new(pool).await;
    assert_problem(&app.get("/api/patches").await, StatusCode::UNAUTHORIZED, "unauthorized");
    assert_problem(&app.get("/api/rollouts").await, StatusCode::UNAUTHORIZED, "unauthorized");
    app.login("admin@muster.local", PASSWORD).await;
    let r = app.get("/api/patches").await;
    assert_eq!(r.status, StatusCode::OK);
    let items = r.json["items"].as_array().unwrap();
    assert_eq!(items.len(), 12);
    assert_eq!(items[0]["severity"], "critical");
    let halted = items.iter().find(|p| p["kb"] == "KB5041-3").unwrap();
    assert_eq!(halted["status"], "in_rollout");
    let r = app.get("/api/rollouts").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["total"], 2);
    let states: Vec<&str> = r.json["items"].as_array().unwrap().iter().map(|x| x["state"].as_str().unwrap()).collect();
    assert_eq!(states, ["halted", "completed"]);
    let h = &r.json["items"][0];
    assert!(h["halt_reason"].as_str().unwrap().starts_with("Rollout halted at Early:"));
    assert_eq!(h["rings"].as_array().unwrap().len(), 3);
    let r = app.get("/api/rollouts?limit=1").await;
    assert!(r.json["next_cursor"].is_string());
    let hid = h["id"].as_str().unwrap();
    let r = app.get(&format!("/api/rollouts/{hid}")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(!r.json["failed_devices"].as_array().unwrap().is_empty());
    assert_problem(&app.get(&format!("/api/rollouts/{}", random_id())).await, StatusCode::NOT_FOUND, "not_found");
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn rollout_lifecycle_and_errors(pool: PgPool) {
    let app = TestApp::signed_in(pool).await;
    let pid = patch_id(&app, "KB5038-5").await;
    let needing = app.get("/api/patches").await.json["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == pid.as_str())
        .unwrap()["devices_needing"]
        .as_i64()
        .unwrap();
    let r = app.post("/api/rollouts", json!({"patch_id": pid})).await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.json);
    assert_eq!(r.json["state"], "draft");
    let total: i64 = r.json["rings"].as_array().unwrap().iter().map(|x| x["device_count"].as_i64().unwrap()).sum();
    assert_eq!(total, needing);
    assert!(r.json["rings"][0]["device_count"].as_i64().unwrap() >= 1);
    let id = r.json["id"].as_str().unwrap().to_string();
    assert_problem(&app.post("/api/rollouts", json!({"patch_id": pid})).await, StatusCode::CONFLICT, "invalid_state");
    assert_problem(
        &app.post("/api/rollouts", json!({"patch_id": random_id()})).await,
        StatusCode::NOT_FOUND,
        "not_found",
    );
    assert_problem(
        &app.post("/api/rollouts", json!({"patch": 1})).await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );

    let r = app
        .patch(&format!("/api/rollouts/{id}"), json!({"rings": [{"ring": "early", "failure_threshold_pct": 15}]}))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["rings"][1]["failure_threshold_pct"], 15.0);
    assert_problem(
        &app.patch(&format!("/api/rollouts/{id}"), json!({"rings": [{"ring": "early", "failure_threshold_pct": 150}]}))
            .await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    assert_problem(
        &app.patch(
            &format!("/api/rollouts/{}", random_id()),
            json!({"rings": [{"ring": "early", "failure_threshold_pct": 5}]}),
        )
        .await,
        StatusCode::NOT_FOUND,
        "not_found",
    );

    assert_problem(&app.post_empty(&format!("/api/rollouts/{id}/pause")).await, StatusCode::CONFLICT, "invalid_state");
    assert_problem(&app.post_empty(&format!("/api/rollouts/{id}/resume")).await, StatusCode::CONFLICT, "invalid_state");
    let r = app.post_empty(&format!("/api/rollouts/{id}/start")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["state"], "running");
    assert_eq!(r.json["current_ring"], "canary");
    assert_problem(&app.post_empty(&format!("/api/rollouts/{id}/start")).await, StatusCode::CONFLICT, "invalid_state");
    assert_problem(
        &app.patch(&format!("/api/rollouts/{id}"), json!({"rings": [{"ring": "early", "failure_threshold_pct": 5}]}))
            .await,
        StatusCode::CONFLICT,
        "invalid_state",
    );
    assert_problem(&app.post_empty(&format!("/api/rollouts/{id}/cancel")).await, StatusCode::CONFLICT, "invalid_state");
    let r = app.post_empty(&format!("/api/rollouts/{id}/pause")).await;
    assert_eq!(r.json["state"], "paused");
    let r = app.post_empty(&format!("/api/rollouts/{id}/resume")).await;
    assert_eq!(r.json["state"], "running");
    app.post_empty(&format!("/api/rollouts/{id}/pause")).await;
    let r = app.post_empty(&format!("/api/rollouts/{id}/cancel")).await;
    assert_eq!(r.json["state"], "cancelled");
    assert_problem(&app.post_empty(&format!("/api/rollouts/{id}/cancel")).await, StatusCode::CONFLICT, "invalid_state");
    for action in ["start", "pause", "resume", "cancel"] {
        let r = app.post_empty(&format!("/api/rollouts/{}/{action}", random_id())).await;
        assert_problem(&r, StatusCode::NOT_FOUND, "not_found");
        let r = app.send(Method::POST, &format!("/api/rollouts/{id}/{action}"), None, false).await;
        assert_problem(&r, StatusCode::FORBIDDEN, "bad_origin");
    }
    // A new approval is allowed once the old one is cancelled.
    assert_eq!(app.post("/api/rollouts", json!({"patch_id": pid})).await.status, StatusCode::CREATED);
}

/// Drive a rollout through the ticker: release Canary, devices report, breaker halts on failures,
/// resume re-baselines so only new failures count.
#[sqlx::test(migrator = "MIGRATOR")]
async fn rollout_circuit_breaker_via_ticker(pool: PgPool) {
    let app = TestApp::signed_in(pool).await;
    let pid = patch_id(&app, "KB5042-2").await;
    let r = app.post("/api/rollouts", json!({"patch_id": pid})).await;
    let id = r.json["id"].as_str().unwrap().to_string();
    let canary_n = r.json["rings"][0]["device_count"].as_i64().unwrap();
    assert!(canary_n >= 2, "need at least 2 canary devices, got {canary_n}");
    app.post_empty(&format!("/api/rollouts/{id}/start")).await;
    let mut last = HashMap::new();
    let mut rx = app.state.events.subscribe();
    patches::advance_rollouts(&app.state, &mut last).await.unwrap();
    let ev = rx.recv().await.unwrap();
    assert_eq!(ev.event, "rollout.progress");

    let canary: Vec<Uuid> = sqlx::query_scalar(
        "SELECT device_id FROM rollout_targets WHERE rollout_id = $1::uuid AND ring = 'canary' AND status = 'queued'",
    )
    .bind(&id)
    .fetch_all(&app.state.db)
    .await
    .unwrap();
    assert_eq!(canary.len() as i64, canary_n);
    // First canary device fails the install.
    let dev = canary[0];
    let resp = ingest::checkin(&app.state, dev, checkin(10.0, 40.0, 50.0, vec![])).await.unwrap();
    let job = resp.jobs.iter().find(|j| j.kind == JobKind::Patch).unwrap();
    assert_eq!(job.patch_kb.as_deref(), Some("KB5042-2"));
    let failed = CheckinResult {
        job_id: job.job_id,
        status: JobStatus::Failed,
        exit_code: Some(1),
        stdout: String::new(),
        stderr: "Install failed: 0x800f0922".into(),
    };
    ingest::checkin(&app.state, dev, checkin(10.0, 40.0, 50.0, vec![failed])).await.unwrap();
    patches::advance_rollouts(&app.state, &mut last).await.unwrap();
    let r = app.get(&format!("/api/rollouts/{id}")).await;
    assert_eq!(r.json["state"], "halted", "{}", r.json);
    assert!(r.json["halt_reason"]
        .as_str()
        .unwrap()
        .starts_with(&format!("Rollout halted at Canary: 1 of {canary_n} devices failed")));
    assert_eq!(r.json["halt_count"], 1);
    assert_eq!(r.json["failed_devices"][0]["error"], "Install failed: 0x800f0922");

    // Resume: the earlier failure no longer counts; the rest of Canary installs fine.
    let r = app.post_empty(&format!("/api/rollouts/{id}/resume")).await;
    assert_eq!(r.json["state"], "running");
    patches::advance_rollouts(&app.state, &mut last).await.unwrap();
    for dev in &canary[1..] {
        let resp = ingest::checkin(&app.state, *dev, checkin(10.0, 40.0, 50.0, vec![])).await.unwrap();
        let job = resp.jobs.iter().find(|j| j.kind == JobKind::Patch).unwrap().job_id;
        let ok = CheckinResult {
            job_id: job,
            status: JobStatus::Succeeded,
            exit_code: Some(0),
            stdout: "ok".into(),
            stderr: String::new(),
        };
        ingest::checkin(&app.state, *dev, checkin(10.0, 40.0, 50.0, vec![ok])).await.unwrap();
    }
    patches::advance_rollouts(&app.state, &mut last).await.unwrap();
    let r = app.get(&format!("/api/rollouts/{id}")).await;
    assert_eq!(r.json["state"], "running");
    assert_eq!(r.json["current_ring"], "early");
    assert_eq!(r.json["rings"][0]["state"], "completed");
    assert_eq!(r.json["rings"][0]["failed"], 1, "totals still show all failures");
    assert_eq!(r.json["rings"][1]["state"], "running");
    // Installed devices no longer need the patch.
    let needs: i64 = sqlx::query_scalar("SELECT count(*) FROM device_patches dp JOIN patches p ON p.id = dp.patch_id WHERE p.kb = 'KB5042-2' AND dp.device_id = $1")
        .bind(canary[1])
        .fetch_one(&app.state.db)
        .await
        .unwrap();
    assert_eq!(needs, 0);
}

// ------------------------------------------------------------------ ticker, simulator, misc

#[sqlx::test(migrator = "MIGRATOR")]
async fn ticker_marks_offline_fails_stale_runs_and_prunes(pool: PgPool) {
    let app = TestApp::signed_in(pool).await;
    let dev = app.device_id("PV-EXAM-02").await;
    sqlx::query("UPDATE devices SET last_seen = now() - interval '2 minutes' WHERE id = $1")
        .bind(dev)
        .execute(&app.state.db)
        .await
        .unwrap();
    let sid = script_id(&app, "Flush DNS cache").await;
    let run = app.post("/api/runs", json!({"script_id": sid, "device_ids": [dev]})).await;
    sqlx::query("UPDATE run_results SET queued_at = now() - interval '11 minutes' WHERE device_id = $1")
        .bind(dev)
        .execute(&app.state.db)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO samples (device_id, ts, cpu, mem, disk_free) VALUES ($1, now() - interval '25 hours', 1, 1, 1)",
    )
    .bind(dev)
    .execute(&app.state.db)
    .await
    .unwrap();
    let mut ctx = ticker::TickerState::default();
    ticker::tick(&app.state, &mut ctx).await.unwrap();
    let status: String = sqlx::query_scalar("SELECT status FROM devices WHERE id = $1")
        .bind(dev)
        .fetch_one(&app.state.db)
        .await
        .unwrap();
    assert_eq!(status, "offline");
    let r = app.get(&format!("/api/runs/{}", run.json["id"].as_str().unwrap())).await;
    assert_eq!(r.json["status_counts"]["failed"], 1);
    assert!(r.json["results"][0]["stderr_tail"].as_str().unwrap().contains("device offline"));
    let old: i64 = sqlx::query_scalar("SELECT count(*) FROM samples WHERE ts < now() - interval '24 hours'")
        .fetch_one(&app.state.db)
        .await
        .unwrap();
    assert_eq!(old, 0);
    // Checking in brings it back online.
    ingest::checkin(&app.state, dev, checkin(10.0, 40.0, 50.0, vec![])).await.unwrap();
    let status: String = sqlx::query_scalar("SELECT status FROM devices WHERE id = $1")
        .bind(dev)
        .fetch_one(&app.state.db)
        .await
        .unwrap();
    assert_eq!(status, "online");
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn simulator_checks_in_through_ingest(pool: PgPool) {
    let app = TestApp::new(pool).await;
    let before: i64 = sqlx::query_scalar("SELECT count(*) FROM samples").fetch_one(&app.state.db).await.unwrap();
    let mut sim = muster_api::simulator::Simulator::load(&app.state).await.unwrap();
    sim.tick(&app.state).await;
    let after: i64 = sqlx::query_scalar("SELECT count(*) FROM samples").fetch_one(&app.state.db).await.unwrap();
    assert_eq!(after - before, 16, "first slot of 240 devices staggered over 15 ticks");
    let mut rx = app.state.events.subscribe();
    muster_api::fleet::emit_delta(&app.state).await.unwrap();
    let ev = rx.recv().await.unwrap();
    assert_eq!(ev.event, "fleet.delta");
    let v: Value = serde_json::from_str(&ev.data).unwrap();
    assert_eq!(v["devices"].as_array().unwrap().len(), 16);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn unknown_route_and_agent_tokens_hashed(pool: PgPool) {
    let app = TestApp::signed_in(pool).await;
    assert_problem(&app.get("/api/nope").await, StatusCode::NOT_FOUND, "not_found");
    let raw: i64 = sqlx::query_scalar("SELECT count(*) FROM devices WHERE agent_token_hash = convert_to($1, 'UTF8')")
        .bind(DEMO_TOKEN)
        .fetch_one(&app.state.db)
        .await
        .unwrap();
    assert_eq!(raw, 0, "agent tokens are stored as sha256, not raw");
    let len: i32 =
        sqlx::query_scalar("SELECT max(length(agent_token_hash)) FROM devices").fetch_one(&app.state.db).await.unwrap();
    assert_eq!(len, 32);
}
