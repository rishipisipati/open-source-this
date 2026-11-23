//! Meta, login/logout/session, CSRF, view-as, principals.

use axum::http::{header, Method, StatusCode};
use serde_json::json;
use sqlx::PgPool;

use crate::common::*;

#[sqlx::test(migrations = "./migrations")]
async fn meta_is_public(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.req(Method::GET, "/api/meta", None, None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["public_origin"], ORIGIN);
    assert!(r.json()["demo_email"].is_null());
    assert!(r.headers.contains_key("x-request-id"));
}

#[sqlx::test(migrations = "./migrations")]
async fn unknown_route_is_problem_404(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.req(Method::GET, "/api/nope", None, None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(r.headers[header::CONTENT_TYPE], "application/problem+json");
    assert_eq!(r.code(), "not_found");
    assert!(r.json()["request_id"].as_str().unwrap().starts_with("req_"));
}

#[sqlx::test(migrations = "./migrations")]
async fn login_sets_hardened_cookie_and_session_works(pool: PgPool) {
    let t = setup(pool).await;
    let r = t
        .req_h(Method::POST, "/api/auth/login", None, Some(json!({"email": "ADMIN@test.example", "password": PASSWORD})), &[("origin", ORIGIN)])
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json());
    assert_eq!(r.json()["is_admin"], true);
    let cookie = r.headers[header::SET_COOKIE].to_str().unwrap().to_string();
    assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Lax") && cookie.contains("Path=/"));
    let value = cookie.split(';').next().unwrap().trim_start_matches("coffer_session=").to_string();
    let s = t.get("/api/auth/session", &value).await;
    assert_eq!(s.status, StatusCode::OK);
    assert_eq!(s.json()["user"]["email"], "admin@test.example");
    assert_eq!(t.audit_count("auth.login").await, 1);
    // The DB stores only the hash of the cookie value.
    let raw: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions WHERE token_hash = $1").bind(value.as_bytes()).fetch_one(&t.state.db).await.unwrap();
    assert_eq!(raw, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn login_wrong_password_then_rate_limited(pool: PgPool) {
    let t = setup(pool).await;
    for _ in 0..5 {
        let r = t.req(Method::POST, "/api/auth/login", None, Some(json!({"email": "ann@test.example", "password": "wrong password!!"}))).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED);
        assert_eq!(r.code(), "invalid_credentials");
    }
    // Even the right password is refused while limited.
    let r = t.req(Method::POST, "/api/auth/login", None, Some(json!({"email": "ann@test.example", "password": PASSWORD}))).await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(r.code(), "rate_limited");
    let wait: u64 = r.headers[header::RETRY_AFTER].to_str().unwrap().parse().unwrap();
    assert!(wait > 0 && wait <= 900);
    assert_eq!(t.audit_count("auth.login_failed").await, 5);
    // Unknown emails behave the same as wrong passwords.
    let r = t.req(Method::POST, "/api/auth/login", None, Some(json!({"email": "nobody@test.example", "password": PASSWORD}))).await;
    assert_eq!(r.code(), "invalid_credentials");
}

#[sqlx::test(migrations = "./migrations")]
async fn login_from_foreign_origin_is_csrf(pool: PgPool) {
    let t = setup(pool).await;
    let r = t
        .req_h(Method::POST, "/api/auth/login", None, Some(json!({"email": "admin@test.example", "password": PASSWORD})), &[("origin", "https://evil.example")])
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(r.code(), "csrf_origin_mismatch");
}

#[sqlx::test(migrations = "./migrations")]
async fn cookie_post_without_origin_is_rejected(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.req_h(Method::POST, "/api/auth/logout", Some(&t.admin_c), None, &[("origin", "http://localhost:9999")]).await;
    assert_eq!(r.code(), "csrf_origin_mismatch");
    // Referer fallback works when Origin is absent.
    let req = axum::http::Request::builder()
        .method(Method::POST)
        .uri("/api/auth/logout")
        .header(header::COOKIE, format!("coffer_session={}", t.admin_c))
        .header(header::REFERER, format!("{ORIGIN}/files"))
        .body(axum::body::Body::empty())
        .unwrap();
    assert_eq!(t.send(req).await.status, StatusCode::NO_CONTENT);
}

#[sqlx::test(migrations = "./migrations")]
async fn logout_ends_session(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.req(Method::POST, "/api/auth/logout", Some(&t.ann_c), None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert!(r.headers[header::SET_COOKIE].to_str().unwrap().contains("Max-Age=0"));
    assert_eq!(t.get("/api/auth/session", &t.ann_c).await.status, StatusCode::UNAUTHORIZED);
    let r = t.req(Method::POST, "/api/auth/logout", None, None).await;
    assert_eq!(r.code(), "unauthenticated");
}

#[sqlx::test(migrations = "./migrations")]
async fn session_slides_and_expires(pool: PgPool) {
    let t = setup(pool).await;
    sqlx::query("UPDATE sessions SET last_seen_at = now() - interval '2 minutes'").execute(&t.state.db).await.unwrap();
    let r = t.get("/api/auth/session", &t.ann_c).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.headers.contains_key(header::SET_COOKIE), "sliding expiry re-issues the cookie");
    let r = t.get("/api/auth/session", &t.ann_c).await;
    assert!(!r.headers.contains_key(header::SET_COOKIE), "touched at most once a minute");
    sqlx::query("UPDATE sessions SET last_seen_at = now() - interval '25 hours'").execute(&t.state.db).await.unwrap();
    assert_eq!(t.get("/api/auth/session", &t.ann_c).await.code(), "unauthenticated");
}

#[sqlx::test(migrations = "./migrations")]
async fn view_as_is_admin_only_and_read_only(pool: PgPool) {
    let t = setup(pool).await;
    let g = t.guest.to_string();
    let r = t.req_h(Method::GET, "/api/auth/session", Some(&t.admin_c), None, &[("x-view-as", &g)]).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["viewing_as"]["external"], true);
    assert_eq!(r.json()["viewing_as"]["group_names"][0], "Contractors");
    assert_eq!(r.json()["read_only"], true);
    let r = t.req_h(Method::GET, "/api/auth/session", Some(&t.ann_c), None, &[("x-view-as", &g)]).await;
    assert_eq!(r.code(), "forbidden");
    let r = t.req_h(Method::POST, "/api/items/trash", Some(&t.admin_c), Some(json!({"item_ids": [t.refunds]})), &[("x-view-as", &g)]).await;
    assert_eq!(r.code(), "view_as_read_only");
    // Viewing as the guest computes as the guest: Finance is blocked, so it is not visible.
    let r = t.req_h(Method::GET, &format!("/api/items/{}", t.finance), Some(&t.admin_c), None, &[("x-view-as", &g)]).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = t.req_h(Method::GET, &format!("/api/items/{}", t.refunds), Some(&t.admin_c), None, &[("x-view-as", &g)]).await;
    assert_eq!(r.json()["read_only_reason"], "Read-only while viewing as someone else");
    assert_eq!(r.json()["can"], json!(["preview", "download"]));
}

#[sqlx::test(migrations = "./migrations")]
async fn principals_filter_and_validate(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.get("/api/principals?kind=group", &t.ann_c).await;
    assert_eq!(r.status, StatusCode::OK);
    let p = &r.json()["principals"][0];
    assert_eq!(p["name"], "Contractors");
    assert_eq!(p["member_count"], 2);
    assert_eq!(p["guest_member_count"], 1);
    let r = t.get("/api/principals?kind=guest", &t.ann_c).await;
    assert_eq!(r.json()["principals"].as_array().unwrap().len(), 1);
    let r = t.get("/api/principals?q=hel", &t.ann_c).await;
    assert_eq!(r.json()["principals"][0]["owner"]["name"], "Ann Lee");
    let r = t.get("/api/principals?kind=robot", &t.ann_c).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert_eq!(r.code(), "validation_failed");
    assert_eq!(t.req(Method::GET, "/api/principals", None, None).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(t.get("/api/principals", &t.guest_c).await.code(), "forbidden", "guests cannot enumerate the directory");
}

#[sqlx::test(migrations = "./migrations")]
async fn trusted_proxy_hops_reads_forwarded_ip(pool: PgPool) {
    let t = setup(pool).await;
    let mut cfg = coffer_api::config::Config::for_tests("unused");
    cfg.trusted_proxy_hops = 1;
    let state = coffer_api::state::AppState::new(t.state.db.clone(), cfg);
    let app = coffer_api::router(state);
    for _ in 0..3 {
        let req = axum::http::Request::builder()
            .method(Method::POST)
            .uri("/api/auth/login")
            .header(header::CONTENT_TYPE, "application/json")
            .header("x-forwarded-for", "198.51.100.7, 203.0.113.5")
            .body(axum::body::Body::from(json!({"email": "x@test.example", "password": "nope nope nope"}).to_string()))
            .unwrap();
        tower::ServiceExt::oneshot(app.clone(), req).await.unwrap();
    }
    let ip: String = sqlx::query_scalar("SELECT host(ip) FROM login_attempts LIMIT 1").fetch_one(&t.state.db).await.unwrap();
    assert_eq!(ip, "203.0.113.5");
}
