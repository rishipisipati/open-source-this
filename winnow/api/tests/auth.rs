//! Auth integration tests: happy and error paths for login / me / logout, CSRF, rate limit,
//! trusted proxy hops, sliding sessions, problem+json fallbacks. Every checked response is also
//! validated against handoff/arch/openapi.yaml (`expect`). Copy this file's shape for domain tests.

mod common;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use common::{expect, TestApp, EMAIL, ORIGIN, PASSWORD};
use serde_json::json;

const COOKIE: &str = "winnow_session=";

#[tokio::test]
async fn login_me_logout() {
    let mut app = TestApp::new().await;
    let r = app
        .post(
            "/api/auth/login",
            json!({"email": EMAIL, "password": PASSWORD}),
        )
        .await;
    expect("POST", "/api/auth/login", &r, 200);
    assert_eq!(r.body["email"], EMAIL);
    let cookie = r
        .headers
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    assert!(
        cookie.starts_with(COOKIE)
            && cookie.contains("HttpOnly")
            && cookie.contains("SameSite=Lax"),
        "{cookie}"
    );
    app.cookie = cookie.split(';').next().map(str::to_string);
    let me = app.get("/api/auth/me").await;
    expect("GET", "/api/auth/me", &me, 200);
    assert_eq!(me.body["email"], EMAIL);
    let out = app.call(Method::POST, "/api/auth/logout", None).await;
    expect("POST", "/api/auth/logout", &out, 204);
    let cleared = out
        .headers
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(cleared.contains("Max-Age=0"), "{cleared}");
    let me = app.get("/api/auth/me").await;
    expect("GET", "/api/auth/me", &me, 401);
    let out = app.call(Method::POST, "/api/auth/logout", None).await;
    expect("POST", "/api/auth/logout", &out, 401);
}

#[tokio::test]
async fn login_is_case_insensitive_and_rotates_session() {
    let mut app = TestApp::authed().await;
    let old = app.cookie.clone();
    let r = app
        .post(
            "/api/auth/login",
            json!({"email": EMAIL.to_uppercase(), "password": PASSWORD}),
        )
        .await;
    expect("POST", "/api/auth/login", &r, 200);
    // The old session was deleted on re-login (session fixation).
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sessions")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(n, 1);
    app.cookie = old;
    expect("GET", "/api/auth/me", &app.get("/api/auth/me").await, 401);
}

#[tokio::test]
async fn login_errors_and_rate_limit() {
    let app = TestApp::new().await;
    let r = app
        .post(
            "/api/auth/login",
            json!({"email": EMAIL, "password": "wrong-password!"}),
        )
        .await;
    expect("POST", "/api/auth/login", &r, 401);
    let unknown = app
        .post(
            "/api/auth/login",
            json!({"email": "nobody@example.com", "password": "wrong-password!"}),
        )
        .await;
    expect("POST", "/api/auth/login", &unknown, 401);
    assert_eq!(
        unknown.body["detail"], r.body["detail"],
        "same message for unknown email"
    );
    let r = app
        .post(
            "/api/auth/login",
            json!({"email": "not-an-email", "password": "x"}),
        )
        .await;
    expect("POST", "/api/auth/login", &r, 422);
    assert!(r.body["errors"]["email"].is_array());
    let r = app.post("/api/auth/login", json!({"email": EMAIL})).await;
    expect("POST", "/api/auth/login", &r, 422);
    // wrong content type is a 415 problem
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/auth/login")
        .header(header::ORIGIN, ORIGIN)
        .header(header::CONTENT_TYPE, "text/plain")
        .body(Body::from("{}"))
        .unwrap();
    let r = app.send(req).await;
    assert_eq!(r.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    // 1 failed attempt above for EMAIL + 9 more = 10 per (IP, email) per minute; the 11th is throttled.
    for _ in 0..9 {
        app.post(
            "/api/auth/login",
            json!({"email": EMAIL, "password": "wrong-password!"}),
        )
        .await;
    }
    let r = app
        .post(
            "/api/auth/login",
            json!({"email": EMAIL, "password": PASSWORD}),
        )
        .await;
    expect("POST", "/api/auth/login", &r, 429);
    assert!(r.headers.get(header::RETRY_AFTER).is_some());
}

#[tokio::test]
async fn csrf_origin_required_for_unsafe_methods() {
    let app = TestApp::authed().await;
    let req = |origin: Option<&str>| {
        let mut b = Request::builder()
            .method(Method::POST)
            .uri("/api/auth/logout")
            .header(header::COOKIE, app.cookie.clone().unwrap_or_default());
        if let Some(o) = origin {
            b = b.header(header::ORIGIN, o);
        }
        b.body(Body::empty()).unwrap()
    };
    for origin in [Some("https://evil.example"), None] {
        let r = app.send(req(origin)).await;
        assert_eq!(r.status, StatusCode::FORBIDDEN);
        assert_eq!(
            r.headers.get(header::CONTENT_TYPE).unwrap(),
            "application/problem+json"
        );
    }
    // still signed in: the rejected logouts did nothing
    expect("GET", "/api/auth/me", &app.get("/api/auth/me").await, 200);
    // login is covered too
    let r = app
        .send(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({"email": EMAIL, "password": PASSWORD}).to_string(),
                ))
                .unwrap(),
        )
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn unknown_routes_and_methods_are_problem_json() {
    let app = TestApp::new().await;
    let r = app.get("/api/nope").await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(r.body["status"], 404);
    let r = app.get("/api/auth/login").await;
    assert_eq!(r.status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(
        r.headers.get(header::CONTENT_TYPE).unwrap(),
        "application/problem+json"
    );
    let r = app.get("/healthz").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(
        r.headers.get(header::X_CONTENT_TYPE_OPTIONS).unwrap(),
        "nosniff"
    );
}

#[tokio::test]
async fn trusted_proxy_hops_select_client_ip() {
    // With one trusted hop, attempts from different X-Forwarded-For clients are limited separately.
    let app = TestApp::with_config(|c| c.trusted_proxy_hops = 1).await;
    let attempt = |ip: &'static str| {
        Request::builder()
            .method(Method::POST)
            .uri("/api/auth/login")
            .header(header::ORIGIN, ORIGIN)
            .header(header::CONTENT_TYPE, "application/json")
            .header("x-forwarded-for", ip)
            .body(Body::from(
                json!({"email": EMAIL, "password": "wrong-password!"}).to_string(),
            ))
            .unwrap()
    };
    for _ in 0..10 {
        assert_eq!(
            app.send(attempt("203.0.113.7")).await.status,
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        app.send(attempt("203.0.113.7")).await.status,
        StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(
        app.send(attempt("198.51.100.9")).await.status,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn without_trusted_hops_forwarded_for_is_ignored() {
    let app = TestApp::new().await;
    for i in 0..11 {
        let req = Request::builder()
            .method(Method::POST)
            .uri("/api/auth/login")
            .header(header::ORIGIN, ORIGIN)
            .header(header::CONTENT_TYPE, "application/json")
            .header("x-forwarded-for", format!("203.0.113.{i}"))
            .body(Body::from(
                json!({"email": EMAIL, "password": "wrong-password!"}).to_string(),
            ))
            .unwrap();
        let want = if i < 10 {
            StatusCode::UNAUTHORIZED
        } else {
            StatusCode::TOO_MANY_REQUESTS
        };
        assert_eq!(app.send(req).await.status, want, "attempt {i}");
    }
}

#[tokio::test]
async fn protected_routes_require_session() {
    let mut app = TestApp::new().await;
    expect("GET", "/api/auth/me", &app.get("/api/auth/me").await, 401);
    expect(
        "POST",
        "/api/auth/logout",
        &app.call(Method::POST, "/api/auth/logout", None).await,
        401,
    );
    // a well-formed but unknown token is 401 and clears the cookie
    app.cookie = Some(format!("{COOKIE}{}", "a".repeat(64)));
    let r = app.get("/api/auth/me").await;
    expect("GET", "/api/auth/me", &r, 401);
    let c = r
        .headers
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(c.starts_with(COOKIE) && c.contains("Max-Age=0"), "{c}");
}

#[tokio::test]
async fn sliding_session_reissues_cookie() {
    let app = TestApp::authed().await;
    sqlx::query("UPDATE sessions SET created_at = now() - interval '1 hour', last_seen_at = now() - interval '10 minutes'")
        .execute(&app.pool)
        .await
        .unwrap();
    let r = app.get("/api/auth/me").await;
    assert_eq!(r.status, StatusCode::OK);
    let c = r
        .headers
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(c.starts_with(COOKIE) && c.contains("Max-Age=4"), "{c}");
    let r = app.get("/api/auth/me").await;
    assert!(
        r.headers.get(header::SET_COOKIE).is_none(),
        "refreshed at most once per 5 minutes"
    );
    sqlx::query("UPDATE sessions SET expires_at = now() - interval '1 second'")
        .execute(&app.pool)
        .await
        .unwrap();
    assert_eq!(
        app.get("/api/auth/me").await.status,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn seed_is_idempotent_and_enforces_password_policy() {
    let app = TestApp::new().await;
    let cfg = winnow_api::Config::for_tests("unused");
    winnow_api::seed::ensure_seeded(&app.pool, &cfg)
        .await
        .unwrap();
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(n, 3, "demo admin + two demo reviewers");
    let m: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM matters")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(m, 1, "corpus seeded once");
    let mut weak = cfg.clone();
    weak.demo_admin_email = Some("weak@example.com".into());
    weak.demo_admin_password = Some("short".into());
    assert!(winnow_api::seed::ensure_seeded(&app.pool, &weak)
        .await
        .is_err());
}
