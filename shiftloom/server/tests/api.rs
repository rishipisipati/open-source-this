use axum::{body::Body, http::Request};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use shiftloom_server::{connect, routes};
use tower::ServiceExt;

async fn app() -> axum::Router {
    let db = connect("sqlite::memory:").await.unwrap();
    routes::router(routes::AppState { db })
}

fn doc() -> Value {
    json!({
        "schema": 1, "weekStart": "2026-11-16",
        "location": { "name": "Juniper St. Bakehouse", "open": 360, "close": 1260, "avgTicket": 9.4, "weeklyBudget": 11500 },
        "roles": [{ "id": "bar", "name": "Barista", "perSlot": 24, "min": 1, "color": "bar" }],
        "employees": [{ "id": "e1", "name": "Maya Okafor", "roles": ["bar"] }],
        "shifts": [{ "id": "s1", "employeeId": "e1", "roleId": "bar", "day": 0, "start": 360, "end": 840 }]
    })
}

async fn call(app: &axum::Router, method: &str, uri: &str, body: Option<Value>) -> (u16, String) {
    let req = Request::builder().method(method).uri(uri).header("content-type", "application/json");
    let req = req.body(body.map_or(Body::empty(), |b| Body::from(b.to_string()))).unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status().as_u16();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8(bytes.to_vec()).unwrap())
}

#[tokio::test]
async fn save_conflict_publish_and_feed() {
    let app = app().await;
    assert_eq!(call(&app, "GET", "/api/health", None).await.0, 200);
    assert_eq!(call(&app, "GET", "/api/workspaces/default", None).await.0, 404);

    let (s, b) = call(&app, "PUT", "/api/workspaces/default", Some(json!({ "version": 0, "doc": doc() }))).await;
    assert_eq!(s, 200, "{b}");
    let v: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(v["version"], 1);

    // stale write is rejected
    let (s, _) = call(&app, "PUT", "/api/workspaces/default", Some(json!({ "version": 0, "doc": doc() }))).await;
    assert_eq!(s, 409);
    let (s, _) = call(&app, "PUT", "/api/workspaces/default", Some(json!({ "version": 1, "doc": doc() }))).await;
    assert_eq!(s, 200);

    // invalid document
    let mut bad = doc();
    bad["shifts"][0]["end"] = json!(100);
    let (s, b) = call(&app, "PUT", "/api/workspaces/default", Some(json!({ "version": 2, "doc": bad }))).await;
    assert_eq!(s, 422);
    assert!(b.contains("start before it ends"));

    assert_eq!(call(&app, "GET", "/api/workspaces/default/feeds/e1.ics", None).await.0, 404);
    let (s, b) = call(&app, "POST", "/api/workspaces/default/publish", Some(json!({ "doc": doc() }))).await;
    assert_eq!(s, 201, "{b}");
    let p: Value = serde_json::from_str(&b).unwrap();
    assert_eq!(p["version"], 3, "publishing saves the draft too");
    let (s, cal) = call(&app, "GET", "/api/workspaces/default/feeds/e1.ics", None).await;
    assert_eq!(s, 200);
    assert!(cal.contains("DTSTART:20261116T060000"));
    let (_, list) = call(&app, "GET", "/api/workspaces/default/publications", None).await;
    assert!(list.contains("\"shift_count\":1"));
    assert_eq!(call(&app, "GET", "/api/workspaces/default/feeds/zz.ics", None).await.0, 404);
    assert_eq!(call(&app, "GET", "/api/workspaces/bad%20id", None).await.0, 422);
}
