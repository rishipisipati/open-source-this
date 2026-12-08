//! Endpoint tests: a happy path and an error path for every operation, with response
//! bodies checked against the OpenAPI schemas. Each test gets a fresh database.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use axum::http::{Method, StatusCode};
use common::*;
use serde_json::{json, Value};
use sqlx::PgPool;
use std::time::Duration;

const M: &str = "./migrations";

fn problem(r: &Resp, status: u16) {
    assert_eq!(r.status.as_u16(), status, "{:?}", r.body);
    assert_eq!(
        r.headers.get("content-type").and_then(|v| v.to_str().ok()),
        Some("application/problem+json")
    );
    assert_schema("Problem", &r.body);
}

// ------------------------------------------------------------------ system + auth

#[sqlx::test(migrations = "./migrations")]
async fn health_ok_and_demo_flag(pool: PgPool) {
    let (app, state) = app(pool).await;
    let r = send(&app, Method::GET, "/api/health", None, None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_schema("Health", &r.body);
    assert_eq!(r.body["demo"], false);
    login(&app, &state).await;
    let r = send(&app, Method::GET, "/api/health", None, None).await;
    assert_eq!(r.body["demo"], true);
}

#[sqlx::test(migrations = "./migrations")]
async fn health_reports_db_down(pool: PgPool) {
    let (app, state) = app(pool).await;
    state.db.close().await;
    let r = send(&app, Method::GET, "/api/health", None, None).await;
    assert_eq!(r.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_schema("Health", &r.body);
    assert_eq!(r.body["db"], "down");
}

#[sqlx::test(migrations = "./migrations")]
async fn login_happy_and_errors(pool: PgPool) {
    let (app, state) = app(pool).await;
    let cookie = login(&app, &state).await;
    assert_eq!(cookie.len(), 43);
    let r = send(
        &app,
        Method::POST,
        "/api/auth/login",
        None,
        Some(json!({"email": "DEMO@fogline.local", "password": "fogline-demo"})),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_schema("Me", &r.body);
    let set = r
        .headers
        .get("set-cookie")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(
        set.contains("HttpOnly")
            && set.contains("SameSite=Lax")
            && set.contains("Path=/")
            && set.contains("Max-Age=2592000")
    );

    let r = send(
        &app,
        Method::POST,
        "/api/auth/login",
        None,
        Some(json!({"email": "demo@fogline.local", "password": "wrong-password"})),
    )
    .await;
    problem(&r, 401);
    let r = send(
        &app,
        Method::POST,
        "/api/auth/login",
        None,
        Some(json!({"email": "nobody@x.y", "password": "whatever-it-is"})),
    )
    .await;
    problem(&r, 401);
    let r = send(
        &app,
        Method::POST,
        "/api/auth/login",
        None,
        Some(json!({"password": "x"})),
    )
    .await;
    problem(&r, 422);
    assert_eq!(r.body["errors"][0]["field"], "email");
}

#[sqlx::test(migrations = "./migrations")]
async fn login_rate_limit_fails_closed(pool: PgPool) {
    let (app, state) = app(pool).await;
    login(&app, &state).await;
    for _ in 0..5 {
        let r = send(
            &app,
            Method::POST,
            "/api/auth/login",
            None,
            Some(json!({"email": "demo@fogline.local", "password": "bad-password"})),
        )
        .await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    }
    // Even the right password is refused while throttled.
    let r = send(
        &app,
        Method::POST,
        "/api/auth/login",
        None,
        Some(json!({"email": "demo@fogline.local", "password": "fogline-demo"})),
    )
    .await;
    problem(&r, 429);
    let retry: u64 = r
        .headers
        .get("retry-after")
        .unwrap()
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!((1..=30).contains(&retry));
    assert_eq!(r.body["retry_after_s"], retry);
}

#[sqlx::test(migrations = "./migrations")]
async fn proxy_hops_pick_client_ip(pool: PgPool) {
    let (app, state) = app_with(pool, |c| c.trusted_proxy_hops = 1).await;
    login(&app, &state).await;
    let bad = Some(
        json!({"email": "demo@fogline.local", "password": "bad-password"})
            .to_string()
            .into_bytes(),
    );
    for _ in 0..5 {
        send_raw(
            &app,
            Method::POST,
            "/api/auth/login",
            None,
            bad.clone(),
            &[("x-forwarded-for", "203.0.113.7")],
        )
        .await;
    }
    let r = send_raw(
        &app,
        Method::POST,
        "/api/auth/login",
        None,
        bad.clone(),
        &[("x-forwarded-for", "203.0.113.7")],
    )
    .await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
    let r = send_raw(
        &app,
        Method::POST,
        "/api/auth/login",
        None,
        bad,
        &[("x-forwarded-for", "203.0.113.8")],
    )
    .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrations = "./migrations")]
async fn password_minimum_enforced(pool: PgPool) {
    let (_app, state) = app(pool).await;
    let r = fogline_server::auth::set_password(&state.db, "me@example.com", "short").await;
    assert!(matches!(
        r,
        Err(fogline_server::error::ApiError::Validation(_))
    ));
    assert!(
        fogline_server::auth::set_password(&state.db, "me@example.com", "long-enough-pass")
            .await
            .is_ok()
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn logout_and_me(pool: PgPool) {
    let (app, state) = app(pool).await;
    let cookie = login(&app, &state).await;
    let r = send(&app, Method::GET, "/api/auth/me", Some(&cookie), None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_schema("Me", &r.body);
    assert_eq!(r.body["user"]["email"], "demo@fogline.local");
    assert!(r.body["live_match_id"].is_null());

    // CSRF: foreign origin and non-JSON content type are rejected.
    let r = send_raw(
        &app,
        Method::POST,
        "/api/auth/logout",
        Some(&cookie),
        None,
        &[("origin", "http://evil.example")],
    )
    .await;
    problem(&r, 403);
    let req = axum::http::Request::builder()
        .method("POST")
        .uri("/api/auth/logout")
        .header("cookie", format!("fogline_session={cookie}"))
        .header("content-type", "text/plain")
        .body(axum::body::Body::empty())
        .unwrap();
    let res = tower::ServiceExt::oneshot(app.clone(), req).await.unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    let r = send_raw(
        &app,
        Method::POST,
        "/api/auth/logout",
        Some(&cookie),
        None,
        &[("origin", "http://127.0.0.1:7340")],
    )
    .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert!(r
        .headers
        .get("set-cookie")
        .unwrap()
        .to_str()
        .unwrap()
        .contains("Max-Age=0"));
    let r = send(&app, Method::GET, "/api/auth/me", Some(&cookie), None).await;
    problem(&r, 401);
    // Idempotent without a session.
    let r = send(&app, Method::POST, "/api/auth/logout", None, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
}

#[sqlx::test(migrations = "./migrations")]
async fn sliding_session_reissues_cookie(pool: PgPool) {
    let (app, state) = app(pool).await;
    let cookie = login(&app, &state).await;
    let r = send(&app, Method::GET, "/api/auth/me", Some(&cookie), None).await;
    assert!(r.headers.get("set-cookie").is_none());
    sqlx::query("UPDATE sessions SET last_seen_at = now() - interval '2 hours', expires_at = now() + interval '1 day'")
        .execute(&state.db)
        .await
        .unwrap();
    let r = send(&app, Method::GET, "/api/auth/me", Some(&cookie), None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(session_from(&r.headers).as_deref(), Some(cookie.as_str()));
    let days: f64 = sqlx::query_scalar(
        "SELECT extract(epoch FROM expires_at - now())::float8 / 86400 FROM sessions",
    )
    .fetch_one(&state.db)
    .await
    .unwrap();
    assert!(days > 29.0);
    // Expired sessions are rejected.
    sqlx::query("UPDATE sessions SET expires_at = now() - interval '1 second'")
        .execute(&state.db)
        .await
        .unwrap();
    problem(
        &send(&app, Method::GET, "/api/auth/me", Some(&cookie), None).await,
        401,
    );
}

// ------------------------------------------------------------------ GSI + live

/// The CSRF guard covers every mutating cookie route: a foreign Origin is a 403 and nothing changes.
#[sqlx::test(migrations = "./migrations")]
async fn csrf_guard_covers_mutating_routes(pool: PgPool) {
    let (app, state) = app(pool).await;
    let cookie = login(&app, &state).await;
    seed_some(&state, 1).await;
    let id: i64 = sqlx::query_scalar("SELECT id FROM matches")
        .fetch_one(&state.db)
        .await
        .unwrap();
    let before = send(
        &app,
        Method::GET,
        "/api/setup/gsi-config",
        Some(&cookie),
        None,
    )
    .await
    .body;
    let foreign = [("origin", "http://evil.example")];
    let routes = [
        (Method::DELETE, format!("/api/matches/{id}")),
        (Method::POST, "/api/setup/gsi-token/rotate".to_string()),
        (Method::PUT, "/api/setup/thresholds".to_string()),
        (Method::PATCH, "/api/simulator".to_string()),
        (Method::POST, "/api/simulator/start".to_string()),
        (Method::POST, "/api/simulator/stop".to_string()),
    ];
    for (method, path) in routes {
        let r = send_raw(
            &app,
            method.clone(),
            &path,
            Some(&cookie),
            Some(b"{}".to_vec()),
            &foreign,
        )
        .await;
        assert_eq!(r.status, StatusCode::FORBIDDEN, "{method} {path}");
        assert_eq!(
            r.headers.get("content-type").and_then(|v| v.to_str().ok()),
            Some("application/problem+json")
        );
    }
    let matches: i64 = sqlx::query_scalar("SELECT count(*) FROM matches")
        .fetch_one(&state.db)
        .await
        .unwrap();
    assert_eq!(matches, 1);
    let after = send(
        &app,
        Method::GET,
        "/api/setup/gsi-config",
        Some(&cookie),
        None,
    )
    .await
    .body;
    assert_eq!(before["token"], after["token"]);
}

#[sqlx::test(migrations = "./migrations")]
async fn gsi_accepts_and_rejects(pool: PgPool) {
    let (app, state) = app(pool).await;
    let cookie = login(&app, &state).await;
    let tok = token(&app, &cookie).await;
    let mut fixture: Value = serde_json::from_str(include_str!(
        "../../engine/tests/fixtures/gsi_in_progress.json"
    ))
    .unwrap();
    fixture["auth"]["token"] = json!(tok);
    let r = send(&app, Method::POST, "/api/gsi", None, Some(fixture.clone())).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.raw.is_empty());

    fixture["auth"]["token"] = json!("wrong-token-wrong-token-wrong-to");
    problem(
        &send(&app, Method::POST, "/api/gsi", None, Some(fixture.clone())).await,
        401,
    );
    problem(
        &send(
            &app,
            Method::POST,
            "/api/gsi",
            None,
            Some(json!({"map": {}})),
        )
        .await,
        401,
    );
    problem(
        &send_raw(
            &app,
            Method::POST,
            "/api/gsi",
            None,
            Some(b"{nope".to_vec()),
            &[],
        )
        .await,
        400,
    );
    let big = format!(
        "{{\"auth\":{{\"token\":\"{tok}\"}},\"pad\":\"{}\"}}",
        "x".repeat(600 * 1024)
    );
    problem(
        &send_raw(
            &app,
            Method::POST,
            "/api/gsi",
            None,
            Some(big.into_bytes()),
            &[],
        )
        .await,
        413,
    );

    // The accepted packet started a live match (fixture is GAME_IN_PROGRESS with a hero).
    tokio::time::sleep(Duration::from_millis(300)).await;
    let r = send(
        &app,
        Method::GET,
        "/api/setup/connection",
        Some(&cookie),
        None,
    )
    .await;
    assert_schema("Connection", &r.body);
    assert_eq!(r.body["state"], "receiving");
    assert_eq!(r.body["source"], "game");
    assert_eq!(r.body["packets_total"], 1);
    let live_id: Option<i64> = sqlx::query_scalar("SELECT id FROM matches WHERE status = 'live'")
        .fetch_optional(&state.db)
        .await
        .unwrap();
    assert!(live_id.is_some());
    let me = send(&app, Method::GET, "/api/auth/me", Some(&cookie), None).await;
    assert_eq!(me.body["live_match_id"].as_i64(), live_id);
}

#[sqlx::test(migrations = "./migrations")]
async fn live_idle_and_auth(pool: PgPool) {
    let (app, state) = app(pool).await;
    problem(&send(&app, Method::GET, "/api/live", None, None).await, 401);
    problem(
        &send(&app, Method::GET, "/api/live/stream", None, None).await,
        401,
    );
    let cookie = login(&app, &state).await;
    let r = send(&app, Method::GET, "/api/live", Some(&cookie), None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_schema("LiveState", &r.body);
    assert_eq!(r.body["status"], "idle");
}

#[sqlx::test(migrations = "./migrations")]
async fn live_stream_sends_events(pool: PgPool) {
    use futures_util::StreamExt;
    let (app, state) = app(pool).await;
    let cookie = login(&app, &state).await;
    let req = axum::http::Request::builder()
        .uri("/api/live/stream")
        .header("cookie", format!("fogline_session={cookie}"))
        .body(axum::body::Body::empty())
        .unwrap();
    let res = tower::ServiceExt::oneshot(app.clone(), req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert!(res
        .headers()
        .get("content-type")
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("text/event-stream"));
    let mut body = res.into_body().into_data_stream();
    let first = tokio::time::timeout(Duration::from_secs(5), body.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let text = String::from_utf8_lossy(&first).to_string();
    assert!(text.contains("event: connection"), "{text}");
    let data: Value =
        serde_json::from_str(text.lines().find_map(|l| l.strip_prefix("data: ")).unwrap()).unwrap();
    assert_schema("Connection", &data);
}

// ------------------------------------------------------------------ matches

#[sqlx::test(migrations = "./migrations")]
async fn matches_list_detail_series_snapshot_moments(pool: PgPool) {
    let (app, state) = app(pool).await;
    let cookie = login(&app, &state).await;
    seed_some(&state, 4).await;
    let c = Some(cookie.as_str());

    let r = send(
        &app,
        Method::GET,
        "/api/matches?sort=lh10&order=asc&limit=2",
        c,
        None,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_schema("MatchList", &r.body);
    assert_eq!(r.body["total"], 4);
    assert_eq!(r.body["items"].as_array().unwrap().len(), 2);
    let a = r.body["items"][0]["lh10"].as_i64().unwrap();
    let b = r.body["items"][1]["lh10"].as_i64().unwrap();
    assert!(a <= b);
    let r = send(
        &app,
        Method::GET,
        "/api/matches?hero_id=11&result=win&sort=kda",
        c,
        None,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .all(|m| m["result"] == "win"));
    problem(
        &send(&app, Method::GET, "/api/matches?limit=0", c, None).await,
        422,
    );
    problem(
        &send(
            &app,
            Method::GET,
            "/api/matches?sort=bogus&result=draw",
            c,
            None,
        )
        .await,
        422,
    );
    problem(
        &send(&app, Method::GET, "/api/matches", None, None).await,
        401,
    );

    let id: i64 = sqlx::query_scalar("SELECT id FROM matches ORDER BY started_at DESC LIMIT 1")
        .fetch_one(&state.db)
        .await
        .unwrap();
    let r = send(&app, Method::GET, &format!("/api/matches/{id}"), c, None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_schema("MatchDetail", &r.body);
    assert_eq!(r.body["benchmark"]["games"], 3);
    assert!(r.body["benchmark"]["lh10_median"].is_number());
    problem(
        &send(&app, Method::GET, "/api/matches/999999", c, None).await,
        404,
    );
    problem(
        &send(&app, Method::GET, "/api/matches/abc", c, None).await,
        404,
    );

    let r = send(
        &app,
        Method::GET,
        &format!("/api/matches/{id}/series"),
        c,
        None,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_schema("MatchSeries", &r.body);
    let dur = r.body["duration_s"].as_i64().unwrap() as usize;
    assert_eq!(r.body["net_worth"].as_array().unwrap().len(), dur + 1);
    assert_eq!(r.body["lh_per_min"].as_array().unwrap().len(), dur + 1);
    assert!(
        r.body["benchmark"]["band"]["nw_median"]
            .as_array()
            .unwrap()
            .len()
            > 20
    );
    let r = send(
        &app,
        Method::GET,
        &format!("/api/matches/{id}/series?res=minute"),
        c,
        None,
    )
    .await;
    assert_eq!(r.body["step_s"], 60);
    assert_eq!(r.body["net_worth"].as_array().unwrap().len(), dur / 60 + 1);
    problem(
        &send(&app, Method::GET, "/api/matches/999999/series", c, None).await,
        404,
    );

    let r = send(
        &app,
        Method::GET,
        &format!("/api/matches/{id}/snapshot?t=600"),
        c,
        None,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_schema("Snapshot", &r.body);
    assert_eq!(r.body["t"], 600);
    assert_eq!(r.body["exact"], true);
    assert_eq!(r.body["inventory"]["slots"].as_array().unwrap().len(), 6);
    assert_eq!(r.body["inventory"]["backpack"].as_array().unwrap().len(), 3);
    let r = send(
        &app,
        Method::GET,
        &format!("/api/matches/{id}/snapshot?t=14000"),
        c,
        None,
    )
    .await;
    assert_eq!(r.body["t"].as_i64().unwrap() as usize, dur);
    problem(
        &send(
            &app,
            Method::GET,
            &format!("/api/matches/{id}/snapshot"),
            c,
            None,
        )
        .await,
        422,
    );
    problem(
        &send(
            &app,
            Method::GET,
            &format!("/api/matches/{id}/snapshot?t=99999"),
            c,
            None,
        )
        .await,
        422,
    );
    problem(
        &send(
            &app,
            Method::GET,
            "/api/matches/999999/snapshot?t=1",
            c,
            None,
        )
        .await,
        404,
    );

    let r = send(
        &app,
        Method::GET,
        &format!("/api/matches/{id}/moments"),
        c,
        None,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_inline(
        json!({"type": "array", "items": {"$ref": "#/components/schemas/Moment"}}),
        &r.body,
    );
    let moments = r.body.as_array().unwrap();
    let stored: i64 = sqlx::query_scalar("SELECT moments_count::int8 FROM matches WHERE id = $1")
        .bind(id)
        .fetch_one(&state.db)
        .await
        .unwrap();
    assert_eq!(moments.len() as i64, stored);
    assert!(moments
        .windows(2)
        .all(|w| w[0]["start_t"].as_i64() <= w[1]["start_t"].as_i64()));
    problem(
        &send(&app, Method::GET, "/api/matches/999999/moments", c, None).await,
        404,
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn delete_match_paths(pool: PgPool) {
    let (app, state) = app(pool).await;
    let cookie = login(&app, &state).await;
    seed_some(&state, 1).await;
    let c = Some(cookie.as_str());
    let id: i64 = sqlx::query_scalar("SELECT id FROM matches")
        .fetch_one(&state.db)
        .await
        .unwrap();
    let r = send(&app, Method::DELETE, &format!("/api/matches/{id}"), c, None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let ticks: i64 = sqlx::query_scalar("SELECT count(*) FROM ticks")
        .fetch_one(&state.db)
        .await
        .unwrap();
    assert_eq!(ticks, 0);
    problem(
        &send(&app, Method::DELETE, &format!("/api/matches/{id}"), c, None).await,
        404,
    );
    let live: i64 = sqlx::query_scalar(
        "INSERT INTO matches (dota_match_id, hero_id, hero_name, started_at, last_packet_at) VALUES ('x', 11, 'npc_dota_hero_nevermore', now(), now()) RETURNING id",
    )
    .fetch_one(&state.db)
    .await
    .unwrap();
    problem(
        &send(
            &app,
            Method::DELETE,
            &format!("/api/matches/{live}"),
            c,
            None,
        )
        .await,
        409,
    );
    problem(
        &send(
            &app,
            Method::DELETE,
            &format!("/api/matches/{live}"),
            None,
            None,
        )
        .await,
        401,
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn heroes_trends_benchmarks(pool: PgPool) {
    let (app, state) = app(pool).await;
    let cookie = login(&app, &state).await;
    let c = Some(cookie.as_str());
    // Empty database first: no heroes, not enough games.
    let r = send(&app, Method::GET, "/api/trends", c, None).await;
    assert_schema("Trends", &r.body);
    assert_eq!(r.body["enough"], false);
    seed_some(&state, 3).await;

    let r = send(&app, Method::GET, "/api/heroes", c, None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_inline(
        json!({"type": "array", "items": {"$ref": "#/components/schemas/HeroCount"}}),
        &r.body,
    );
    assert_eq!(r.body[0]["display_name"], "Shadow Fiend");
    assert_eq!(r.body[0]["games"], 3);
    problem(
        &send(&app, Method::GET, "/api/heroes", None, None).await,
        401,
    );

    let r = send(&app, Method::GET, "/api/trends?hero_id=11&last=10", c, None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_schema("Trends", &r.body);
    assert_eq!(r.body["games"], 3);
    assert_eq!(r.body["enough"], true);
    let pts = r.body["points"].as_array().unwrap();
    assert!(pts
        .windows(2)
        .all(|w| w[0]["started_at"].as_str() < w[1]["started_at"].as_str()));
    problem(
        &send(&app, Method::GET, "/api/trends?last=7", c, None).await,
        422,
    );

    let r = send(&app, Method::GET, "/api/benchmarks", c, None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_schema("BenchmarkTable", &r.body);
    assert_eq!(r.body["overall"]["games"], 3);
    assert_eq!(r.body["heroes"][0]["enough"], true);
    problem(
        &send(&app, Method::GET, "/api/benchmarks", None, None).await,
        401,
    );
}

// ------------------------------------------------------------------ setup

#[sqlx::test(migrations = "./migrations")]
async fn gsi_config_and_rotate(pool: PgPool) {
    let (app, state) = app(pool).await;
    problem(
        &send(&app, Method::GET, "/api/setup/gsi-config", None, None).await,
        401,
    );
    problem(
        &send(
            &app,
            Method::POST,
            "/api/setup/gsi-token/rotate",
            None,
            None,
        )
        .await,
        401,
    );
    let cookie = login(&app, &state).await;
    let c = Some(cookie.as_str());
    let r = send(&app, Method::GET, "/api/setup/gsi-config", c, None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_schema("GsiConfig", &r.body);
    let old = r.body["token"].as_str().unwrap().to_string();
    assert_eq!(old.len(), 32);
    assert!(r.body["cfg_text"].as_str().unwrap().contains(&old));
    assert_eq!(r.body["uri"], "http://127.0.0.1:7340/api/gsi");
    // DB holds only the hash.
    let stored: Vec<u8> = sqlx::query_scalar("SELECT gsi_token_hash FROM app_settings")
        .fetch_one(&state.db)
        .await
        .unwrap();
    assert_ne!(stored, old.as_bytes());

    let r = send(&app, Method::POST, "/api/setup/gsi-token/rotate", c, None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_schema("GsiConfig", &r.body);
    let new = r.body["token"].as_str().unwrap().to_string();
    assert_ne!(new, old);
    problem(
        &send(
            &app,
            Method::POST,
            "/api/gsi",
            None,
            Some(json!({"auth": {"token": old}})),
        )
        .await,
        401,
    );
    assert_eq!(
        send(
            &app,
            Method::POST,
            "/api/gsi",
            None,
            Some(json!({"auth": {"token": new}}))
        )
        .await
        .status,
        StatusCode::OK
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn connection_status(pool: PgPool) {
    let (app, state) = app(pool).await;
    problem(
        &send(&app, Method::GET, "/api/setup/connection", None, None).await,
        401,
    );
    let cookie = login(&app, &state).await;
    let r = send(
        &app,
        Method::GET,
        "/api/setup/connection",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_schema("Connection", &r.body);
    assert_eq!(r.body["state"], "not_connected");
}

#[sqlx::test(migrations = "./migrations")]
async fn thresholds_get_put(pool: PgPool) {
    let (app, state) = app(pool).await;
    problem(
        &send(&app, Method::GET, "/api/setup/thresholds", None, None).await,
        401,
    );
    let cookie = login(&app, &state).await;
    let c = Some(cookie.as_str());
    let r = send(&app, Method::GET, "/api/setup/thresholds", c, None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_schema("ThresholdsView", &r.body);
    assert_eq!(r.body["limits"].as_object().unwrap().len(), 10);
    let mut v = r.body["defaults"].clone();
    v["unspent_gold_amount"] = json!(2500);
    let r = send(
        &app,
        Method::PUT,
        "/api/setup/thresholds",
        c,
        Some(v.clone()),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_schema("Thresholds", &r.body);
    assert_eq!(r.body["unspent_gold_amount"], 2500);
    let r = send(&app, Method::GET, "/api/setup/thresholds", c, None).await;
    assert_eq!(r.body["values"]["unspent_gold_amount"], 2500);

    v["unspent_gold_amount"] = json!(100);
    v["lh10_delta"] = json!("eight");
    let r = send(&app, Method::PUT, "/api/setup/thresholds", c, Some(v)).await;
    problem(&r, 422);
    let fields: Vec<&str> = r.body["errors"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["field"].as_str())
        .collect();
    assert_eq!(fields, vec!["unspent_gold_amount", "lh10_delta"]);
    problem(
        &send(
            &app,
            Method::PUT,
            "/api/setup/thresholds",
            c,
            Some(json!({"lh10_delta": 5})),
        )
        .await,
        422,
    );
}

// ------------------------------------------------------------------ simulator

#[sqlx::test(migrations = "./migrations")]
async fn simulator_controls(pool: PgPool) {
    // Slow packets so the run is still going while we poke it.
    let (app, state) = app_with(pool, |c| c.sim_packet_interval_ms = 500).await;
    problem(
        &send(&app, Method::GET, "/api/simulator", None, None).await,
        401,
    );
    let cookie = login(&app, &state).await;
    let c = Some(cookie.as_str());
    let r = send(&app, Method::GET, "/api/simulator", c, None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_schema("SimulatorStatus", &r.body);
    assert_eq!(r.body["running"], false);

    problem(
        &send(
            &app,
            Method::PATCH,
            "/api/simulator",
            c,
            Some(json!({"speed": 10})),
        )
        .await,
        409,
    );
    problem(
        &send(
            &app,
            Method::POST,
            "/api/simulator/start",
            c,
            Some(json!({"speed": 3})),
        )
        .await,
        422,
    );
    problem(
        &send(
            &app,
            Method::POST,
            "/api/simulator/start",
            c,
            Some(json!({"speed": 10, "hero_id": 1})),
        )
        .await,
        422,
    );

    let r = send(
        &app,
        Method::POST,
        "/api/simulator/start",
        c,
        Some(json!({"speed": 1, "seed": 424242, "hero_id": 11})),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_schema("SimulatorStatus", &r.body);
    assert_eq!(r.body["running"], true);
    assert_eq!(r.body["seed"], 424242);
    assert_eq!(r.body["hero_id"], 11);
    problem(
        &send(
            &app,
            Method::POST,
            "/api/simulator/start",
            c,
            Some(json!({"speed": 1})),
        )
        .await,
        409,
    );
    problem(
        &send(
            &app,
            Method::PATCH,
            "/api/simulator",
            c,
            Some(json!({"speed": 7})),
        )
        .await,
        422,
    );
    let r = send(
        &app,
        Method::PATCH,
        "/api/simulator",
        c,
        Some(json!({"speed": 20})),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["speed"], 20);

    let r = send(&app, Method::POST, "/api/simulator/stop", c, None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_schema("SimulatorStatus", &r.body);
    assert_eq!(r.body["running"], false);
    // Idempotent, and the short partial match was discarded (< 2 minutes of game time).
    assert_eq!(
        send(&app, Method::POST, "/api/simulator/stop", c, None)
            .await
            .status,
        StatusCode::OK
    );
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM matches")
        .fetch_one(&state.db)
        .await
        .unwrap();
    assert_eq!(n, 0);
    problem(
        &send(&app, Method::POST, "/api/simulator/stop", None, None).await,
        401,
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn simulator_refused_while_real_game_live(pool: PgPool) {
    let (app, state) = app(pool).await;
    let cookie = login(&app, &state).await;
    let tok = token(&app, &cookie).await;
    // A menu heartbeat (no match) must not lock the simulator out.
    send(
        &app,
        Method::POST,
        "/api/gsi",
        None,
        Some(json!({"auth": {"token": tok}})),
    )
    .await;
    assert!(!real_match_live(&app, &cookie).await);
    // A real match in progress does.
    let packet = json!({
        "provider": {"name": "Dota 2", "appid": 570},
        "map": {"matchid": "7700000001", "game_state": "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS", "clock_time": 30, "game_time": 120},
        "player": {"steamid": "1", "name": "me", "team_name": "radiant", "kills": 0, "deaths": 0, "assists": 0, "last_hits": 1, "denies": 0, "gold": 600, "gold_reliable": 0, "gold_unreliable": 600, "gpm": 300, "xpm": 300},
        "hero": {"id": 11, "name": "npc_dota_hero_nevermore", "level": 1, "alive": true},
        "auth": {"token": tok}
    });
    send(&app, Method::POST, "/api/gsi", None, Some(packet)).await;
    let mut live = false;
    for _ in 0..50 {
        if real_match_live(&app, &cookie).await {
            live = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(live, "real match never went live");
    let r = send(
        &app,
        Method::POST,
        "/api/simulator/start",
        Some(&cookie),
        Some(json!({"speed": 10})),
    )
    .await;
    problem(&r, 409);
    assert_eq!(r.body["title"], "A match is in progress");
}

async fn real_match_live(app: &axum::Router, cookie: &str) -> bool {
    let r = send(app, Method::GET, "/api/live", Some(cookie), None).await;
    r.body["status"] == "live" && r.body["match"]["simulated"] == false
}

/// The simulator streams a whole match through the GSI ingest path: it is visible on
/// /api/live and the SSE stream while running and ends up in /api/matches.
#[sqlx::test(migrations = "./migrations")]
async fn simulated_match_end_to_end(pool: PgPool) {
    use futures_util::StreamExt;
    let (app, state) = app_with(pool, |c| c.sim_packet_interval_ms = 1).await;
    let cookie = login(&app, &state).await;
    let c = Some(cookie.as_str());
    let req = axum::http::Request::builder()
        .uri("/api/live/stream")
        .header("cookie", format!("fogline_session={cookie}"))
        .body(axum::body::Body::empty())
        .unwrap();
    let res = tower::ServiceExt::oneshot(app.clone(), req).await.unwrap();
    let mut stream = res.into_body().into_data_stream();

    let r = send(
        &app,
        Method::POST,
        "/api/simulator/start",
        c,
        Some(json!({"speed": 20, "seed": 7, "hero_id": 8})),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
    let duration = r.body["duration_s"].as_i64().unwrap();

    // Live view fills while the match runs.
    let mut saw_live = false;
    for _ in 0..200 {
        let l = send(&app, Method::GET, "/api/live", c, None).await;
        if l.body["status"] == "live" && l.body["latest"]["t"].as_i64().unwrap_or(-1000) > 60 {
            assert_schema("LiveState", &l.body);
            assert_eq!(l.body["match"]["simulated"], true);
            assert_eq!(l.body["connection"]["source"], "simulator");
            saw_live = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(saw_live, "live state never showed the simulated match");

    // SSE carries tick events with the LiveTick shape.
    let mut seen = std::collections::BTreeSet::new();
    let mut buf = String::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    while tokio::time::Instant::now() < deadline
        && !(seen.contains("tick") && seen.contains("item"))
    {
        let Ok(Some(Ok(chunk))) = tokio::time::timeout(Duration::from_secs(5), stream.next()).await
        else {
            break;
        };
        buf.push_str(&String::from_utf8_lossy(&chunk));
        while let Some(end) = buf.find("\n\n") {
            let ev: String = buf.drain(..end + 2).collect();
            let name = ev
                .lines()
                .find_map(|l| l.strip_prefix("event: "))
                .unwrap_or("")
                .to_string();
            let data = ev
                .lines()
                .find_map(|l| l.strip_prefix("data: "))
                .unwrap_or("null");
            let v: Value = serde_json::from_str(data).unwrap_or(Value::Null);
            match name.as_str() {
                "tick" => assert_schema("LiveTick", &v),
                "item" => assert_schema("ItemEvent", &v),
                "moment" => assert_schema("Moment", &v),
                "match" => assert_schema("MatchEvent", &v),
                _ => {}
            }
            seen.insert(name);
        }
    }
    assert!(seen.contains("tick"), "events seen: {seen:?}");
    assert!(seen.contains("item"), "events seen: {seen:?}");

    // It finalizes into the match list.
    let mut done = None;
    for _ in 0..1200 {
        let l = send(&app, Method::GET, "/api/matches", c, None).await;
        if l.body["total"] == 1 {
            done = Some(l.body["items"][0].clone());
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let m = done.expect("simulated match never finalized");
    assert_eq!(m["status"], "complete");
    assert_eq!(m["simulated"], true);
    assert_eq!(m["duration_s"].as_i64().unwrap(), duration);
    assert!(m["result"] == "win" || m["result"] == "loss");
    let l = send(&app, Method::GET, "/api/live", c, None).await;
    assert_eq!(l.body["status"], "ended");
    assert_schema("LiveState", &l.body);
    let s = send(&app, Method::GET, "/api/simulator", c, None).await;
    assert_eq!(s.body["running"], false);
    assert_eq!(s.body["match_id"], m["id"]);
    let ticks: i64 = sqlx::query_scalar("SELECT count(*) FROM ticks WHERE t >= 0")
        .fetch_one(&state.db)
        .await
        .unwrap();
    assert_eq!(ticks, duration + 1);
    let raw: i64 = sqlx::query_scalar("SELECT count(*) FROM gsi_raw")
        .fetch_one(&state.db)
        .await
        .unwrap();
    assert!(raw > duration);
    let _ = M;
}
