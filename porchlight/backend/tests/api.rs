use axum::{
    body::Body,
    http::{Request, StatusCode},
    Router,
};
use chrono::NaiveDate;
use http_body_util::BodyExt;
use porchlight_api::{db, router, AppState};
use serde_json::{json, Value};
use tower::ServiceExt;

async fn app() -> Router {
    let pool = db::connect("sqlite::memory:").await.unwrap();
    db::seed(&pool, NaiveDate::from_ymd_opt(2026, 11, 11).unwrap())
        .await
        .unwrap();
    router(AppState { pool })
}

async fn call(app: &Router, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(
            body.map(|b| Body::from(b.to_string()))
                .unwrap_or_else(Body::empty),
        )
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let v = serde_json::from_slice(&bytes)
        .unwrap_or(Value::String(String::from_utf8_lossy(&bytes).into()));
    (status, v)
}

#[tokio::test]
async fn bootstrap_has_seed_data() {
    let app = app().await;
    let (s, v) = call(&app, "GET", "/api/bootstrap", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["properties"].as_array().unwrap().len(), 6);
    assert!(v["reservations"].as_array().unwrap().len() > 30);
    assert!(!v["threads"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn create_validate_conflict_move_delete() {
    let app = app().await;
    // Far future so it can't collide with seed data.
    let body = json!({"property_id":"prop_cdr","guest_name":"Test Guest","channel":"direct","start_date":"2027-06-01","end_date":"2027-06-04","guests":2});
    let (s, created) = call(&app, "POST", "/api/reservations", Some(body)).await;
    assert_eq!(s, StatusCode::CREATED, "{created}");
    assert_eq!(created["total"], 189 * 3);
    let id = created["id"].as_str().unwrap().to_string();

    // Overlap → 409 with the conflicting stay.
    let (s, v) = call(&app, "POST", "/api/reservations", Some(json!({"property_id":"prop_cdr","guest_name":"B","start_date":"2027-06-03","end_date":"2027-06-05","guests":1}))).await;
    assert_eq!(s, StatusCode::CONFLICT);
    assert_eq!(v["conflict"]["id"], id);

    // Same-day turnover is allowed.
    let (s, _) = call(&app, "POST", "/api/reservations", Some(json!({"property_id":"prop_cdr","guest_name":"C","start_date":"2027-06-04","end_date":"2027-06-06","guests":1}))).await;
    assert_eq!(s, StatusCode::CREATED);

    // Validation errors name the field.
    let (s, v) = call(&app, "POST", "/api/reservations", Some(json!({"property_id":"prop_jnp","guest_name":"D","start_date":"2027-07-01","end_date":"2027-07-03","guests":9}))).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(v["field"], "guests");
    let (s, v) = call(&app, "POST", "/api/reservations", Some(json!({"property_id":"prop_jnp","guest_name":"D","start_date":"2027-07-03","end_date":"2027-07-03"}))).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(v["field"], "end_date");

    // Move to another property.
    let (s, v) = call(
        &app,
        "PATCH",
        &format!("/api/reservations/{id}"),
        Some(json!({"property_id":"prop_slt"})),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["property_id"], "prop_slt");

    let (s, _) = call(&app, "DELETE", &format!("/api/reservations/{id}"), None).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (s, _) = call(&app, "DELETE", &format!("/api/reservations/{id}"), None).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn messages_and_ical() {
    let app = app().await;
    let (_, boot) = call(&app, "GET", "/api/bootstrap", None).await;
    let rid = boot["threads"][0]["reservation_id"]
        .as_str()
        .unwrap()
        .to_string();
    let (s, m) = call(
        &app,
        "POST",
        &format!("/api/reservations/{rid}/messages"),
        Some(json!({"body":"  See you soon!  "})),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    assert_eq!(m["body"], "See you soon!");
    let (s, _) = call(
        &app,
        "POST",
        &format!("/api/reservations/{rid}/messages"),
        Some(json!({"body":"   "})),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    let (_, list) = call(
        &app,
        "GET",
        &format!("/api/reservations/{rid}/messages"),
        None,
    )
    .await;
    assert_eq!(
        list.as_array().unwrap().last().unwrap()["body"],
        "See you soon!"
    );

    // Import then re-import (idempotent by UID), and export.
    let ics = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:ext-1\r\nDTSTART;VALUE=DATE:20270901\r\nDTEND;VALUE=DATE:20270905\r\nSUMMARY:Reserved\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    let (s, v) = call(
        &app,
        "POST",
        "/api/properties/prop_drf/ical-import",
        Some(json!({"ics": ics, "channel":"vrbo"})),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["imported"], 1);
    let (_, v) = call(
        &app,
        "POST",
        "/api/properties/prop_drf/ical-import",
        Some(json!({"ics": ics})),
    )
    .await;
    assert_eq!(v["updated"], 1);

    let token = boot["properties"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "prop_drf")
        .unwrap()["ical_token"]
        .as_str()
        .unwrap()
        .to_string();
    let (s, body) = call(&app, "GET", &format!("/ical/{token}.ics"), None).await;
    assert_eq!(s, StatusCode::OK);
    let text = body.as_str().unwrap();
    assert!(text.contains("UID:ext-1"));
    assert!(text.contains("DTSTART;VALUE=DATE:20270901"));
    let (s, _) = call(&app, "GET", "/ical/nope.ics", None).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}
