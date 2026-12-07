//! Endpoint tests: a happy path and error paths for every operation, against a real
//! Postgres database per test (`#[sqlx::test]` needs DATABASE_URL) and the small seed.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use chrono::Utc;
use common::{assert_problem, json_request, TestApp, P, TOKEN};
use serde_json::json;
use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;

const PLAYWRIGHT_XML: &str = include_str!("fixtures/playwright-junit.xml");
const HIDDEN_REGRESSION: &str = "reindexes after schema change";
const EXPIRING_TOMORROW: &str = "applies coupon after cart refresh";
const EXPIRED: &str = "sends digest at midnight UTC";

fn in_days(d: i64) -> String {
    (Utc::now() + chrono::Duration::days(d)).to_rfc3339()
}

async fn quarantine_id(app: &TestApp, test_name: &str) -> i64 {
    sqlx::query_scalar::<_, i64>(
        "SELECT q.id FROM quarantines q JOIN test_cases t ON t.id = q.test_case_id WHERE t.name = $1 AND q.released_at IS NULL",
    )
    .bind(test_name)
    .fetch_one(&app.pool)
    .await
    .unwrap()
}

// ---------- system & auth ----------

#[sqlx::test(migrator = "heisen_api::MIGRATOR")]
async fn health_reports_ok(pool: PgPool) {
    let app = TestApp::empty(pool).await;
    let res = app.get("/api/v1/health").await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(
        res.body,
        json!({"status": "ok", "database": "ok", "version": env!("CARGO_PKG_VERSION")})
    );
    assert!(res.headers.contains_key("x-request-id"));
    assert_eq!(
        res.headers.get("x-content-type-options").unwrap(),
        "nosniff"
    );
    assert_eq!(res.headers.get(header::CACHE_CONTROL).unwrap(), "no-store");
}

#[tokio::test]
async fn health_is_503_without_database() {
    let pool = PgPoolOptions::new()
        .acquire_timeout(Duration::from_millis(300))
        .connect_lazy("postgres://nobody@127.0.0.1:1/none")
        .unwrap();
    let app = TestApp {
        app: common::app_for(pool.clone()),
        pool,
        cookie: None,
    };
    assert_problem(
        &app.get("/api/v1/health").await,
        StatusCode::SERVICE_UNAVAILABLE,
        "unavailable",
    );
}

#[sqlx::test(migrator = "heisen_api::MIGRATOR")]
async fn sign_in_sets_a_hardened_cookie(pool: PgPool) {
    let app = TestApp::empty(pool).await;
    let res = app
        .post(
            "/api/v1/auth/session",
            &json!({"email": "Admin@Heisen.local", "password": "heisen-demo"}),
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    assert_eq!(res.body["user"]["email"], "admin@heisen.local");
    assert_eq!(res.body["projects"], json!([]));
    let cookie = res
        .headers
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(cookie.starts_with("heisen_session="));
    for attr in ["HttpOnly", "SameSite=Lax", "Path=/", "Max-Age=12095"] {
        assert!(cookie.contains(attr), "{cookie} lacks {attr}");
    }
    // The database stores only the hash of the cookie value.
    let value = cookie
        .split(';')
        .next()
        .unwrap()
        .trim_start_matches("heisen_session=");
    let stored: Vec<u8> = sqlx::query_scalar("SELECT token_hash FROM sessions")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_ne!(stored, value.as_bytes());
    assert_eq!(stored.len(), 32);
}

#[sqlx::test(migrator = "heisen_api::MIGRATOR")]
async fn sign_in_errors(pool: PgPool) {
    let app = TestApp::empty(pool).await;
    let wrong = app
        .post(
            "/api/v1/auth/session",
            &json!({"email": "admin@heisen.local", "password": "nope-nope-nope"}),
        )
        .await;
    assert_problem(&wrong, StatusCode::UNAUTHORIZED, "unauthorized");
    let unknown = app
        .post(
            "/api/v1/auth/session",
            &json!({"email": "ghost@heisen.local", "password": "nope-nope-nope"}),
        )
        .await;
    assert_problem(&unknown, StatusCode::UNAUTHORIZED, "unauthorized");
    assert_eq!(
        wrong.body["detail"], unknown.body["detail"],
        "no account enumeration"
    );
    assert_problem(
        &app.post(
            "/api/v1/auth/session",
            &json!({"email": "not-an-email", "password": "x"}),
        )
        .await,
        StatusCode::BAD_REQUEST,
        "bad-request",
    );
    let malformed = app
        .send(json_request(
            Method::POST,
            "/api/v1/auth/session",
            &json!(null),
        ))
        .await;
    assert!(malformed.status.is_client_error());
    let mut req = json_request(
        Method::POST,
        "/api/v1/auth/session",
        &json!({"email": "a@b.c", "password": "x"}),
    );
    req.headers_mut()
        .insert(header::ORIGIN, "https://evil.example".parse().unwrap());
    assert_problem(&app.send(req).await, StatusCode::FORBIDDEN, "forbidden");
}

#[sqlx::test(migrator = "heisen_api::MIGRATOR")]
async fn sign_in_is_rate_limited_per_ip_and_email(pool: PgPool) {
    let app = TestApp::empty(pool).await;
    let body = json!({"email": "admin@heisen.local", "password": "wrong-password"});
    for _ in 0..5 {
        assert_eq!(
            app.post("/api/v1/auth/session", &body).await.status,
            StatusCode::UNAUTHORIZED
        );
    }
    let limited = app.post("/api/v1/auth/session", &body).await;
    assert_problem(&limited, StatusCode::TOO_MANY_REQUESTS, "rate-limited");
    let retry: u64 = limited
        .headers
        .get(header::RETRY_AFTER)
        .unwrap()
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!((1..=60).contains(&retry));
    // Even the right password is refused while limited (fails closed).
    let right = app
        .post(
            "/api/v1/auth/session",
            &json!({"email": "admin@heisen.local", "password": "heisen-demo"}),
        )
        .await;
    assert_eq!(right.status, StatusCode::TOO_MANY_REQUESTS);
}

#[sqlx::test(migrator = "heisen_api::MIGRATOR")]
async fn sign_out_deletes_the_session(pool: PgPool) {
    let mut app = TestApp::empty(pool).await;
    app.sign_in().await;
    let res = app
        .send(json_request(
            Method::DELETE,
            "/api/v1/auth/session",
            &json!({}),
        ))
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    assert!(res
        .headers
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .contains("Max-Age=0"));
    assert_problem(
        &app.get("/api/v1/me").await,
        StatusCode::UNAUTHORIZED,
        "unauthorized",
    );
    let anon = TestApp {
        cookie: None,
        ..app
    };
    assert_problem(
        &anon
            .send(json_request(
                Method::DELETE,
                "/api/v1/auth/session",
                &json!({}),
            ))
            .await,
        StatusCode::UNAUTHORIZED,
        "unauthorized",
    );
}

#[sqlx::test(migrator = "heisen_api::MIGRATOR")]
async fn me_requires_a_live_session_and_slides_it(pool: PgPool) {
    let app = TestApp::seeded(pool).await;
    let res = app.get("/api/v1/me").await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(res.body["user"]["display_name"], "Admin");
    assert_eq!(res.body["projects"][0]["slug"], "acme-monorepo");
    assert!(
        res.headers.get(header::SET_COOKIE).is_none(),
        "fresh session is not re-issued"
    );

    // Sliding: a session last seen minutes ago is extended and the cookie re-issued.
    sqlx::query("UPDATE sessions SET last_seen_at = now() - interval '5 minutes', expires_at = now() + interval '1 day'")
        .execute(&app.pool)
        .await
        .unwrap();
    let res = app.get("/api/v1/me").await;
    assert_eq!(res.status, StatusCode::OK);
    let cookie = res
        .headers
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(cookie.contains("Max-Age=1209"), "{cookie}");

    sqlx::query("UPDATE sessions SET expires_at = now() - interval '1 second'")
        .execute(&app.pool)
        .await
        .unwrap();
    let expired = app.get("/api/v1/me").await;
    assert_problem(&expired, StatusCode::UNAUTHORIZED, "unauthorized");
    assert!(expired.body["detail"].as_str().unwrap().contains("expired"));
    let anon = TestApp {
        cookie: Some("heisen_session=forged".into()),
        ..app
    };
    assert_problem(
        &anon.get("/api/v1/me").await,
        StatusCode::UNAUTHORIZED,
        "unauthorized",
    );
}

// ---------- projects ----------

#[sqlx::test(migrator = "heisen_api::MIGRATOR")]
async fn project_meta(pool: PgPool) {
    let app = TestApp::seeded(pool).await;
    let res = app.get(P).await;
    assert_eq!(res.status, StatusCode::OK);
    assert!(res.body["runs_count"].as_i64().unwrap() > 20);
    assert!(res.body["tests_count"].as_i64().unwrap() > 60);
    assert!(res.body["stats_computed_at"].is_string());
    assert_eq!(res.body["ingest_tokens"][0]["prefix"], "hsn_Test");
    assert!(res.body["ingest_tokens"][0].get("token").is_none());
    assert_problem(
        &app.get("/api/v1/projects/acme-mono").await,
        StatusCode::NOT_FOUND,
        "not-found",
    );
}

#[sqlx::test(migrator = "heisen_api::MIGRATOR")]
async fn ingest_token_is_shown_once_and_works(pool: PgPool) {
    let app = TestApp::seeded(pool).await;
    let res = app.post(&format!("{P}/ingest-tokens"), &json!({})).await;
    assert_eq!(res.status, StatusCode::CREATED, "{}", res.body);
    let token = res.body["token"].as_str().unwrap().to_string();
    assert!(token.starts_with("hsn_") && token.len() == 36);
    assert_eq!(res.body["prefix"].as_str().unwrap(), &token[..8]);
    let req = Request::get(format!("{P}/quarantine"))
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap();
    let anon = TestApp {
        cookie: None,
        app: app.app.clone(),
        pool: app.pool.clone(),
    };
    assert_eq!(anon.send(req).await.status, StatusCode::OK);
    let listed = app.get(P).await;
    assert_eq!(listed.body["ingest_tokens"].as_array().unwrap().len(), 2);

    assert_problem(
        &anon.post(&format!("{P}/ingest-tokens"), &json!({})).await,
        StatusCode::UNAUTHORIZED,
        "unauthorized",
    );
    let mut cross = json_request(Method::POST, &format!("{P}/ingest-tokens"), &json!({}));
    cross
        .headers_mut()
        .insert(header::ORIGIN, "https://evil.example".parse().unwrap());
    assert_problem(&app.send(cross).await, StatusCode::FORBIDDEN, "forbidden");
    let form = Request::post(format!("{P}/ingest-tokens"))
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from("a=b"))
        .unwrap();
    assert_problem(
        &app.send(form).await,
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
        "unsupported-media-type",
    );
}

// ---------- overview & matrix ----------

#[sqlx::test(migrator = "heisen_api::MIGRATOR")]
async fn overview_kpis(pool: PgPool) {
    let app = TestApp::seeded(pool).await;
    let res = app.get(&format!("{P}/overview?window=7")).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    assert_eq!(res.body["window_days"], 7);
    for k in ["flaky_tests", "broken_tests", "reruns_caused", "ci_ms_lost"] {
        let series: Vec<i64> = res.body["kpis"][k]["series"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_i64().unwrap())
            .collect();
        assert_eq!(series.len(), 7, "{k}");
        let value = res.body["kpis"][k]["value"].as_i64().unwrap();
        // States (flaky/broken) end at today's value; costs are daily buckets summing to the window.
        let expected = if k.ends_with("_tests") {
            *series.last().unwrap()
        } else {
            series.iter().sum()
        };
        assert_eq!(expected, value, "{k}");
    }
    assert_eq!(
        res.body["kpis"]["broken_tests"]["value"], 1,
        "the hidden regression"
    );
    let ninety = app.get(&format!("{P}/overview?window=90")).await;
    assert!(
        ninety.body["kpis"]["flaky_tests"]["previous"].is_null(),
        "no 180 days of history"
    );

    assert_problem(
        &app.get(&format!("{P}/overview?window=8")).await,
        StatusCode::BAD_REQUEST,
        "bad-request",
    );
    assert_problem(
        &app.get("/api/v1/projects/nope/overview").await,
        StatusCode::NOT_FOUND,
        "not-found",
    );
}

#[sqlx::test(migrator = "heisen_api::MIGRATOR")]
async fn overview_of_an_empty_project_is_the_empty_state(pool: PgPool) {
    let mut app = TestApp::empty(pool).await;
    sqlx::query("INSERT INTO projects (slug, name) VALUES ('fresh', 'fresh')")
        .execute(&app.pool)
        .await
        .unwrap();
    app.sign_in().await;
    let res = app.get("/api/v1/projects/fresh/overview").await;
    assert_eq!(res.status, StatusCode::OK);
    assert!(res.body["computed_at"].is_null());
    assert_eq!(
        res.body["kpis"]["flaky_tests"]["series"]
            .as_array()
            .unwrap()
            .len(),
        30
    );
    let policy = app.get("/api/v1/projects/fresh/policy").await;
    assert_eq!(
        policy.body,
        json!({"min_flip_rate": 0.1, "min_evidence_pairs": 2, "window_days": 30,
        "expires_in_days": 14, "applied_at": null, "applied_by": null})
    );
}

#[sqlx::test(migrator = "heisen_api::MIGRATOR")]
async fn matrix_rows_worst_first_with_compact_cells(pool: PgPool) {
    let app = TestApp::seeded(pool).await;
    let res = app.get(&format!("{P}/matrix?runs=20&limit=10")).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    let runs = res.body["runs"].as_array().unwrap();
    assert_eq!(runs.len(), 20);
    let started: Vec<&str> = runs
        .iter()
        .map(|r| r["started_at"].as_str().unwrap())
        .collect();
    assert!(started.windows(2).all(|w| w[0] <= w[1]), "oldest first");
    let rows = res.body["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 10);
    assert!(res.body["total_tests"].as_i64().unwrap() > 60);
    let cell_ok = |c: &str| {
        let rest = c.strip_prefix('q').unwrap_or(c);
        rest.chars().all(|ch| "pfsx".contains(ch)) && !(c == "q")
    };
    for row in rows {
        let cells = row["cells"].as_array().unwrap();
        assert_eq!(cells.len(), 20);
        assert!(cells.iter().all(|c| cell_ok(c.as_str().unwrap())), "{row}");
    }
    let worst = &rows[0];
    assert_eq!(worst["name"], HIDDEN_REGRESSION);
    assert_eq!(worst["status"], "broken");
    assert_eq!(worst["quarantined"], true);
    assert!(worst["cells"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c.as_str().unwrap().starts_with("qx")));

    let main_only = app.get(&format!("{P}/matrix?branch=main&runs=10")).await;
    assert!(main_only.body["runs"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["branch"] == "main"));
    assert_problem(
        &app.get(&format!("{P}/matrix?runs=5")).await,
        StatusCode::BAD_REQUEST,
        "bad-request",
    );
    assert_problem(
        &app.get(&format!("{P}/matrix?limit=0")).await,
        StatusCode::BAD_REQUEST,
        "bad-request",
    );
}

// ---------- policy ----------

#[sqlx::test(migrator = "heisen_api::MIGRATOR")]
async fn saved_policy(pool: PgPool) {
    let app = TestApp::seeded(pool).await;
    let res = app.get(&format!("{P}/policy")).await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(res.body["min_flip_rate"], 0.1);
    assert_eq!(res.body["applied_by"]["display_name"], "Admin");
    assert!(res.body["applied_at"].is_string());
    assert_problem(
        &app.get("/api/v1/projects/nope/policy").await,
        StatusCode::NOT_FOUND,
        "not-found",
    );
}

#[sqlx::test(migrator = "heisen_api::MIGRATOR")]
async fn preview_shows_the_risk_of_the_hidden_regression(pool: PgPool) {
    let app = TestApp::seeded(pool).await;
    let draft = json!({"min_flip_rate": 0.12, "min_evidence_pairs": 3, "window_days": 30});
    let res = app.post(&format!("{P}/policy/preview"), &draft).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    assert_eq!(res.body["policy"], draft);
    let impact = &res.body["impact"];
    assert!(impact["risk_hidden_failures"].as_i64().unwrap() > 0);
    assert_eq!(
        impact["delta"].as_i64().unwrap(),
        impact["would_quarantine"].as_i64().unwrap()
            - impact["currently_quarantined"].as_i64().unwrap()
    );
    let first = &res.body["changes"][0];
    assert_eq!(first["name"], HIDDEN_REGRESSION);
    assert_eq!(first["change"], "stay");
    assert!(!first["hidden_failure_run_ids"]
        .as_array()
        .unwrap()
        .is_empty());

    let bad = app
        .post(
            &format!("{P}/policy/preview"),
            &json!({"min_flip_rate": 0.9, "min_evidence_pairs": 3, "window_days": 30}),
        )
        .await;
    assert_problem(&bad, StatusCode::UNPROCESSABLE_ENTITY, "validation");
    assert_eq!(bad.body["errors"][0]["field"], "min_flip_rate");
    let missing = app
        .post(
            &format!("{P}/policy/preview"),
            &json!({"min_flip_rate": 0.1}),
        )
        .await;
    assert_problem(&missing, StatusCode::UNPROCESSABLE_ENTITY, "validation");
    let req = Request::post(format!("{P}/policy/preview"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{not json"))
        .unwrap();
    assert_problem(&app.send(req).await, StatusCode::BAD_REQUEST, "bad-request");
}

#[sqlx::test(migrator = "heisen_api::MIGRATOR")]
async fn apply_quarantines_matches_and_saves_the_policy(pool: PgPool) {
    let app = TestApp::seeded(pool).await;
    let before = app.get(&format!("{P}/quarantines")).await.body["counts"]["active"]
        .as_i64()
        .unwrap();
    let preview = app
        .post(
            &format!("{P}/policy/preview"),
            &json!({"min_flip_rate": 0.05, "min_evidence_pairs": 1, "window_days": 30}),
        )
        .await;
    let ins = preview.body["changes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["change"] == "in")
        .count();
    let outs = preview.body["changes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["change"] == "out")
        .count();
    assert!(ins > 0);
    let res = app
        .post(&format!("{P}/policy/apply"), &json!({"min_flip_rate": 0.05, "min_evidence_pairs": 1, "window_days": 30, "expires_in_days": 7}))
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    assert_eq!(res.body["quarantined"].as_u64().unwrap() as usize, ins);
    assert_eq!(res.body["released"].as_u64().unwrap() as usize, outs);
    let after = app.get(&format!("{P}/quarantines")).await;
    assert_eq!(
        after.body["counts"]["active"].as_i64().unwrap(),
        before + ins as i64 - outs as i64
    );
    let reasons: Vec<&str> = after.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|q| q["reason"].as_str())
        .collect();
    assert!(reasons.contains(&"Policy: flip >= 5%, >= 1 pairs, 30d"));
    let saved = app.get(&format!("{P}/policy")).await;
    assert_eq!(saved.body["min_flip_rate"], 0.05);
    assert_eq!(saved.body["expires_in_days"], 7);
    // Manual quarantines are never touched.
    let manual = quarantine_id(&app, HIDDEN_REGRESSION).await;
    assert!(manual > 0);

    let bad = app
        .post(&format!("{P}/policy/apply"), &json!({"min_flip_rate": 0.05, "min_evidence_pairs": 1, "window_days": 30, "expires_in_days": 0}))
        .await;
    assert_problem(&bad, StatusCode::UNPROCESSABLE_ENTITY, "validation");
    assert_eq!(bad.body["errors"][0]["field"], "expires_in_days");
}

// ---------- tests ----------

#[sqlx::test(migrator = "heisen_api::MIGRATOR")]
async fn tests_table_filters_sorts_and_pages(pool: PgPool) {
    let app = TestApp::seeded(pool).await;
    let all = app.get(&format!("{P}/tests")).await;
    assert_eq!(all.status, StatusCode::OK, "{}", all.body);
    let total = all.body["total"].as_i64().unwrap();
    assert_eq!(all.body["matched"].as_i64().unwrap(), total);
    assert_eq!(all.body["items"][0]["name"], HIDDEN_REGRESSION);

    let broken = app.get(&format!("{P}/tests?status=broken")).await;
    assert_eq!(broken.body["matched"], 1);
    let quarantined = app.get(&format!("{P}/tests?status=quarantined")).await;
    let active = app.get(&format!("{P}/quarantines")).await.body["counts"]["active"].clone();
    assert_eq!(quarantined.body["matched"], active);
    assert!(quarantined.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .all(|t| t["quarantine"]["state"] != "expired"));
    let both = app
        .get(&format!("{P}/tests?status=broken&status=quarantined"))
        .await;
    assert_eq!(
        both.body["matched"], active,
        "the broken test is also quarantined"
    );

    let search = app.get(&format!("{P}/tests?q=COUPON%20after")).await;
    assert!(search.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["name"] == EXPIRING_TOMORROW));
    let unassigned = app
        .get(&format!("{P}/tests?owner=unassigned&limit=200"))
        .await;
    assert!(unassigned.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .all(|t| t["owner"].is_null()));
    let suite = app
        .get(&format!("{P}/tests?suite=checkout%2Fcart.spec.ts"))
        .await;
    assert!(suite.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .all(|t| t["suite"] == "checkout/cart.spec.ts"));

    let page = app.get(&format!("{P}/tests?sort=name&limit=2")).await;
    assert_eq!(page.body["items"].as_array().unwrap().len(), 2);
    assert_eq!(page.body["next_offset"], 2);
    let a = &page.body["items"][0];
    let b = &page.body["items"][1];
    assert!((a["suite"].as_str(), a["name"].as_str()) <= (b["suite"].as_str(), b["name"].as_str()));
    let past = app.get(&format!("{P}/tests?offset=100000")).await;
    assert_eq!(past.body["matched"].as_i64().unwrap(), total);
    assert!(past.body["next_offset"].is_null());

    assert_problem(
        &app.get(&format!("{P}/tests?sort=random")).await,
        StatusCode::BAD_REQUEST,
        "bad-request",
    );
    assert_problem(
        &app.get(&format!("{P}/tests?status=sleepy")).await,
        StatusCode::BAD_REQUEST,
        "bad-request",
    );
    assert_problem(
        &app.get(&format!("{P}/tests?limit=201")).await,
        StatusCode::BAD_REQUEST,
        "bad-request",
    );
}

#[sqlx::test(migrator = "heisen_api::MIGRATOR")]
async fn test_facets(pool: PgPool) {
    let app = TestApp::seeded(pool).await;
    let res = app.get(&format!("{P}/tests/facets?window=30")).await;
    assert_eq!(res.status, StatusCode::OK);
    let statuses: Vec<&str> = res.body["statuses"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["value"].as_str().unwrap())
        .collect();
    assert_eq!(statuses, ["flaky", "broken", "quarantined", "healthy"]);
    assert_eq!(res.body["suites"].as_array().unwrap().len(), 12);
    let owners = res.body["owners"].as_array().unwrap();
    assert!(owners.iter().any(|o| o["value"] == "unassigned"));
    assert!(owners.iter().any(|o| o["value"] == "team-search"));
    assert_problem(
        &app.get("/api/v1/projects/nope/tests/facets").await,
        StatusCode::NOT_FOUND,
        "not-found",
    );
    assert_problem(
        &app.get(&format!("{P}/tests/facets?window=1")).await,
        StatusCode::BAD_REQUEST,
        "bad-request",
    );
}

#[sqlx::test(migrator = "heisen_api::MIGRATOR")]
async fn test_detail_of_the_hidden_regression(pool: PgPool) {
    let app = TestApp::seeded(pool).await;
    let id = app.test_id(HIDDEN_REGRESSION).await;
    let res = app.get(&format!("{P}/tests/{id}")).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    assert_eq!(res.body["status"], "broken");
    assert!(res.body["broken"]["since_sha"].as_str().unwrap().len() == 40);
    assert!(res.body["broken"]["consecutive_failures"].as_i64().unwrap() >= 3);
    assert_eq!(res.body["quarantine"]["source"], "manual");
    assert_eq!(res.body["quarantine"]["owner"], "team-search");
    let history = res.body["history"].as_array().unwrap();
    assert!(!history.is_empty() && history.len() <= 60);
    assert!(history.last().unwrap()["cell"]
        .as_str()
        .unwrap()
        .starts_with("qx"));
    assert!(
        res.body["stats"]["flip_ci_low"].as_f64().unwrap()
            <= res.body["stats"]["flip_rate"].as_f64().unwrap()
    );

    assert_problem(
        &app.get(&format!("{P}/tests/999999")).await,
        StatusCode::NOT_FOUND,
        "not-found",
    );
    assert_problem(
        &app.get(&format!("{P}/tests/abc")).await,
        StatusCode::BAD_REQUEST,
        "bad-request",
    );
}

#[sqlx::test(migrator = "heisen_api::MIGRATOR")]
async fn owner_can_be_set_and_cleared(pool: PgPool) {
    let app = TestApp::seeded(pool).await;
    let id = app.test_id(EXPIRING_TOMORROW).await;
    let res = app
        .patch(
            &format!("{P}/tests/{id}"),
            &json!({"owner": "  team-payments "}),
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    assert_eq!(res.body, json!({"owner": "team-payments"}));
    let res = app
        .patch(&format!("{P}/tests/{id}"), &json!({"owner": null}))
        .await;
    assert_eq!(res.body, json!({"owner": null}));
    assert!(app.get(&format!("{P}/tests/{id}")).await.body["owner"].is_null());

    let long = app
        .patch(
            &format!("{P}/tests/{id}"),
            &json!({"owner": "x".repeat(65)}),
        )
        .await;
    assert_problem(&long, StatusCode::UNPROCESSABLE_ENTITY, "validation");
    let missing = app.patch(&format!("{P}/tests/{id}"), &json!({})).await;
    assert_problem(&missing, StatusCode::UNPROCESSABLE_ENTITY, "validation");
    assert_problem(
        &app.patch(&format!("{P}/tests/999999"), &json!({"owner": "x"}))
            .await,
        StatusCode::NOT_FOUND,
        "not-found",
    );
}

#[sqlx::test(migrator = "heisen_api::MIGRATOR")]
async fn evidence_pairs_share_a_sha(pool: PgPool) {
    let app = TestApp::seeded(pool).await;
    let id: i64 = sqlx::query_scalar(
        "SELECT test_case_id FROM test_stats WHERE window_days = 30 AND status = 'flaky' ORDER BY evidence_pairs DESC LIMIT 1",
    )
    .fetch_one(&app.pool)
    .await
    .unwrap();
    let expected: i32 = sqlx::query_scalar(
        "SELECT evidence_pairs FROM test_stats WHERE window_days = 30 AND test_case_id = $1",
    )
    .bind(id)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    let res = app.get(&format!("{P}/tests/{id}/evidence?window=30")).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    assert_eq!(res.body["total"].as_i64().unwrap(), i64::from(expected));
    for pair in res.body["items"].as_array().unwrap() {
        for side in ["pass", "fail"] {
            let run = pair[side]["run_id"].as_i64().unwrap();
            let sha: String = sqlx::query_scalar("SELECT sha FROM runs WHERE id = $1")
                .bind(run)
                .fetch_one(&app.pool)
                .await
                .unwrap();
            assert_eq!(pair["sha"].as_str().unwrap(), sha);
        }
        assert!(pair["attempts"].as_i64().unwrap() >= 2);
    }
    assert_problem(
        &app.get(&format!("{P}/tests/999999/evidence")).await,
        StatusCode::NOT_FOUND,
        "not-found",
    );
}

#[sqlx::test(migrator = "heisen_api::MIGRATOR")]
async fn failure_groups_are_normalized(pool: PgPool) {
    let app = TestApp::seeded(pool).await;
    let id = app.test_id(HIDDEN_REGRESSION).await;
    let res = app
        .get(&format!("{P}/tests/{id}/failure-groups?window=30"))
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    let items = res.body["items"].as_array().unwrap();
    assert!(items
        .iter()
        .any(|g| g["normalized"].as_str().unwrap().contains("products_<hex>")));
    let counts: Vec<i64> = items.iter().map(|g| g["count"].as_i64().unwrap()).collect();
    assert!(
        counts.windows(2).all(|w| w[0] >= w[1]),
        "most frequent first"
    );
    assert_problem(
        &app.get(&format!("{P}/tests/999999/failure-groups")).await,
        StatusCode::NOT_FOUND,
        "not-found",
    );
}

// ---------- runs & ingest ----------

#[sqlx::test(migrator = "heisen_api::MIGRATOR")]
async fn runs_list_pages_newest_first(pool: PgPool) {
    let app = TestApp::seeded(pool).await;
    let res = app.get(&format!("{P}/runs?limit=5")).await;
    assert_eq!(res.status, StatusCode::OK);
    let items = res.body["items"].as_array().unwrap();
    assert_eq!(items.len(), 5);
    assert_eq!(res.body["next_offset"], 5);
    assert!(items[0]["started_at"].as_str() >= items[4]["started_at"].as_str());
    let main = app.get(&format!("{P}/runs?branch=main&limit=200")).await;
    assert!(main.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["branch"] == "main"));
    assert_problem(
        &app.get(&format!("{P}/runs?limit=0")).await,
        StatusCode::BAD_REQUEST,
        "bad-request",
    );
    assert_problem(
        &app.get("/api/v1/projects/nope/runs").await,
        StatusCode::NOT_FOUND,
        "not-found",
    );
}

#[sqlx::test(migrator = "heisen_api::MIGRATOR")]
async fn ingest_playwright_report_then_retry(pool: PgPool) {
    let app = TestApp::seeded(pool).await;
    let res = app
        .ingest(PLAYWRIGHT_XML, "a41f9c2e0b7d4c1f", "9900001", 1)
        .await;
    assert_eq!(res.status, StatusCode::CREATED, "{}", res.body);
    assert_eq!(res.body["tests"], 5);
    assert_eq!(res.body["failures"], 1);
    assert_eq!(res.body["skipped"], 1);
    assert_eq!(
        res.body["new_tests"], 3,
        "two titles already exist in the seed"
    );
    let run_id = res.body["run_id"].as_i64().unwrap();

    // Re-upload of the same attempt is idempotent.
    let again = app
        .ingest(PLAYWRIGHT_XML, "a41f9c2e0b7d4c1f", "9900001", 1)
        .await;
    assert_eq!(again.body["run_id"], run_id);
    assert_eq!(again.body["new_tests"], 0);
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM results WHERE run_id = $1")
        .bind(run_id)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(rows, 5);

    // Attempt 2 passes: the run becomes pass_on_retry and the failure is retry-passed.
    let passing = PLAYWRIGHT_XML
        .replace("<failure", "<!--")
        .replace("</failure>", "-->");
    let retry = app.ingest(&passing, "a41f9c2e0b7d4c1f", "9900001", 2).await;
    assert_eq!(retry.status, StatusCode::CREATED, "{}", retry.body);
    assert_eq!(retry.body["attempt"], 2);
    let run = app.get(&format!("{P}/runs/{run_id}")).await;
    assert_eq!(run.status, StatusCode::OK, "{}", run.body);
    assert_eq!(run.body["status"], "pass_on_retry");
    assert_eq!(run.body["attempts"], 2);
    assert_eq!(run.body["retries"], 1);
    let first = &run.body["attempt_details"][0];
    assert_eq!(first["failures"], 1);
    let failed = &first["failed_tests"][0];
    assert_eq!(failed["name"], EXPIRING_TOMORROW);
    assert_eq!(failed["retry_passed"], true);
    assert_eq!(
        failed["quarantined"], true,
        "quarantined when the result arrived"
    );
    assert_eq!(
        failed["message"],
        "TimeoutError: locator.waitFor: Timeout <num>ms exceeded."
    );
    assert_eq!(run.body["attempt_details"][1]["failed_tests"], json!([]));
    // Same-SHA pass + fail is now evidence for that test.
    let id = failed["test_id"].as_i64().unwrap();
    let ev = app.get(&format!("{P}/tests/{id}/evidence?window=7")).await;
    assert!(ev.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["sha"] == "a41f9c2e0b7d4c1f"));
}

#[sqlx::test(migrator = "heisen_api::MIGRATOR")]
async fn ingest_rejects_bad_requests(pool: PgPool) {
    let app = TestApp::seeded(pool).await;
    let send = |token: Option<&str>, ct: &str, sha: &str, body: Vec<u8>, slug: &str| {
        let mut b = Request::post(format!("/api/v1/projects/{slug}/runs"))
            .header(header::CONTENT_TYPE, ct)
            .header("x-heisen-sha", sha)
            .header("x-heisen-branch", "main")
            .header("x-heisen-run-id", "42");
        if let Some(t) = token {
            b = b.header(header::AUTHORIZATION, format!("Bearer {t}"));
        }
        b.body(Body::from(body)).unwrap()
    };
    let xml = PLAYWRIGHT_XML.as_bytes().to_vec();
    let anon = TestApp {
        cookie: None,
        app: app.app.clone(),
        pool: app.pool.clone(),
    };
    let r = anon
        .send(send(
            None,
            "application/xml",
            "abcdef1",
            xml.clone(),
            "acme-monorepo",
        ))
        .await;
    assert_problem(&r, StatusCode::UNAUTHORIZED, "unauthorized");
    let r = anon
        .send(send(
            Some("hsn_00000000000000000000000000000000"),
            "application/xml",
            "abcdef1",
            xml.clone(),
            "acme-monorepo",
        ))
        .await;
    assert_problem(&r, StatusCode::UNAUTHORIZED, "unauthorized");
    sqlx::query("INSERT INTO projects (slug, name) VALUES ('other', 'other')")
        .execute(&app.pool)
        .await
        .unwrap();
    let r = anon
        .send(send(
            Some(TOKEN),
            "application/xml",
            "abcdef1",
            xml.clone(),
            "other",
        ))
        .await;
    assert_problem(&r, StatusCode::NOT_FOUND, "not-found");
    let r = anon
        .send(send(
            Some(TOKEN),
            "text/plain",
            "abcdef1",
            xml.clone(),
            "acme-monorepo",
        ))
        .await;
    assert_problem(
        &r,
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
        "unsupported-media-type",
    );
    let r = anon
        .send(send(
            Some(TOKEN),
            "application/xml",
            "XYZ",
            xml.clone(),
            "acme-monorepo",
        ))
        .await;
    assert_problem(&r, StatusCode::BAD_REQUEST, "bad-request");
    assert!(r.body["detail"].as_str().unwrap().contains("X-Heisen-Sha"));
    let r = anon
        .send(send(
            Some(TOKEN),
            "application/xml",
            "abcdef1",
            b"<testsuites/>".to_vec(),
            "acme-monorepo",
        ))
        .await;
    assert_problem(&r, StatusCode::UNPROCESSABLE_ENTITY, "validation");
    let r = anon
        .send(send(
            Some(TOKEN),
            "text/xml",
            "abcdef1",
            b"<testsuite><testcase>".to_vec(),
            "acme-monorepo",
        ))
        .await;
    assert_problem(&r, StatusCode::BAD_REQUEST, "bad-request");
    let huge = vec![b' '; 10 * 1024 * 1024 + 1];
    let r = anon
        .send(send(
            Some(TOKEN),
            "application/xml",
            "abcdef1",
            huge,
            "acme-monorepo",
        ))
        .await;
    assert_problem(&r, StatusCode::PAYLOAD_TOO_LARGE, "too-large");
    let mut req = send(
        Some(TOKEN),
        "application/xml",
        "abcdef1",
        xml,
        "acme-monorepo",
    );
    req.headers_mut()
        .insert("x-heisen-attempt", "0".parse().unwrap());
    assert_problem(
        &anon.send(req).await,
        StatusCode::BAD_REQUEST,
        "bad-request",
    );
}

#[sqlx::test(migrator = "heisen_api::MIGRATOR")]
async fn run_detail_errors(pool: PgPool) {
    let app = TestApp::seeded(pool).await;
    let run_id: i64 =
        sqlx::query_scalar("SELECT id FROM runs WHERE status = 'pass_on_retry' LIMIT 1")
            .fetch_one(&app.pool)
            .await
            .unwrap();
    let res = app.get(&format!("{P}/runs/{run_id}")).await;
    assert_eq!(res.status, StatusCode::OK);
    let details = res.body["attempt_details"].as_array().unwrap();
    assert!(details.len() >= 2);
    assert!(details[0]["failed_tests"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["retry_passed"] == true));
    assert_problem(
        &app.get(&format!("{P}/runs/999999")).await,
        StatusCode::NOT_FOUND,
        "not-found",
    );
}

// ---------- quarantines ----------

#[sqlx::test(migrator = "heisen_api::MIGRATOR")]
async fn quarantine_tabs(pool: PgPool) {
    let app = TestApp::seeded(pool).await;
    let res = app.get(&format!("{P}/quarantines")).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    assert_eq!(
        res.body["counts"],
        json!({"active": 6, "expiring": 1, "expired": 1})
    );
    let items = res.body["items"].as_array().unwrap();
    assert_eq!(items.len(), 6);
    assert!(
        items[0]["owner"].is_null(),
        "unowned (policy) quarantines first"
    );
    let expiring = app.get(&format!("{P}/quarantines?state=expiring")).await;
    assert_eq!(expiring.body["items"][0]["test"]["name"], EXPIRING_TOMORROW);
    assert_eq!(expiring.body["items"][0]["state"], "expiring");
    let expired = app.get(&format!("{P}/quarantines?state=expired")).await;
    assert_eq!(expired.body["items"][0]["test"]["name"], EXPIRED);
    assert_eq!(
        expired.body["items"][0]["created_by"]["display_name"],
        "Jonas Weber"
    );
    assert_problem(
        &app.get(&format!("{P}/quarantines?state=forever")).await,
        StatusCode::BAD_REQUEST,
        "bad-request",
    );
}

#[sqlx::test(migrator = "heisen_api::MIGRATOR")]
async fn create_quarantine_and_conflicts(pool: PgPool) {
    let app = TestApp::seeded(pool).await;
    let free: i64 = sqlx::query_scalar(
        "SELECT t.id FROM test_cases t WHERE NOT EXISTS (SELECT 1 FROM quarantines q WHERE q.test_case_id = t.id) ORDER BY t.id LIMIT 1",
    )
    .fetch_one(&app.pool)
    .await
    .unwrap();
    let body = json!({"test_ids": [free], "owner": "maya", "reason": "Flaky on CI only.", "expires_at": in_days(14)});
    let res = app.post(&format!("{P}/quarantines"), &body).await;
    assert_eq!(res.status, StatusCode::CREATED, "{}", res.body);
    let item = &res.body["items"][0];
    assert_eq!(item["test"]["id"], free);
    assert_eq!(
        (item["source"].as_str(), item["state"].as_str()),
        (Some("manual"), Some("active"))
    );
    assert_eq!(item["created_by"]["display_name"], "Admin");

    assert_problem(
        &app.post(&format!("{P}/quarantines"), &body).await,
        StatusCode::CONFLICT,
        "already-quarantined",
    );
    let far =
        json!({"test_ids": [free], "owner": "maya", "reason": "x", "expires_at": in_days(91)});
    let r = app.post(&format!("{P}/quarantines"), &far).await;
    assert_problem(&r, StatusCode::UNPROCESSABLE_ENTITY, "validation");
    assert_eq!(r.body["errors"][0]["field"], "expires_at");
    let no_owner =
        json!({"test_ids": [free], "owner": " ", "reason": "x", "expires_at": in_days(3)});
    assert_problem(
        &app.post(&format!("{P}/quarantines"), &no_owner).await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation",
    );
    let unknown =
        json!({"test_ids": [999999], "owner": "maya", "reason": "x", "expires_at": in_days(3)});
    assert_problem(
        &app.post(&format!("{P}/quarantines"), &unknown).await,
        StatusCode::NOT_FOUND,
        "not-found",
    );
}

#[sqlx::test(migrator = "heisen_api::MIGRATOR")]
async fn extend_revives_an_expired_quarantine(pool: PgPool) {
    let app = TestApp::seeded(pool).await;
    let id = quarantine_id(&app, EXPIRED).await;
    let res = app
        .post(
            &format!("{P}/quarantines/extend"),
            &json!({"ids": [id], "expires_at": in_days(7), "reason": "Fix slipped (NOTIF-41)."}),
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    assert_eq!(res.body["items"][0]["state"], "active");
    assert_eq!(res.body["items"][0]["reason"], "Fix slipped (NOTIF-41).");
    let counts = app.get(&format!("{P}/quarantines")).await.body["counts"].clone();
    assert_eq!(counts["expired"], 0);

    assert_problem(
        &app.post(
            &format!("{P}/quarantines/extend"),
            &json!({"ids": [999999], "expires_at": in_days(7)}),
        )
        .await,
        StatusCode::NOT_FOUND,
        "not-found",
    );
    assert_problem(
        &app.post(
            &format!("{P}/quarantines/extend"),
            &json!({"ids": [id], "expires_at": in_days(120)}),
        )
        .await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation",
    );
    assert_problem(
        &app.post(
            &format!("{P}/quarantines/extend"),
            &json!({"ids": [], "expires_at": in_days(7)}),
        )
        .await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation",
    );
}

#[sqlx::test(migrator = "heisen_api::MIGRATOR")]
async fn release_is_idempotent(pool: PgPool) {
    let app = TestApp::seeded(pool).await;
    let id = quarantine_id(&app, EXPIRING_TOMORROW).await;
    let res = app
        .post(&format!("{P}/quarantines/release"), &json!({"ids": [id]}))
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    assert_eq!(res.body, json!({"released": 1}));
    let again = app
        .post(&format!("{P}/quarantines/release"), &json!({"ids": [id]}))
        .await;
    assert_eq!(again.body, json!({"released": 0}));
    let ci = app.get(&format!("{P}/quarantine")).await;
    assert!(ci.body["tests"]
        .as_array()
        .unwrap()
        .iter()
        .all(|t| t["name"] != EXPIRING_TOMORROW));
    assert_problem(
        &app.post(
            &format!("{P}/quarantines/release"),
            &json!({"ids": [999999]}),
        )
        .await,
        StatusCode::NOT_FOUND,
        "not-found",
    );
    assert_problem(
        &app.post(&format!("{P}/quarantines/release"), &json!({"ids": "x"}))
            .await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation",
    );
}

#[sqlx::test(migrator = "heisen_api::MIGRATOR")]
async fn ci_quarantine_list_excludes_expired(pool: PgPool) {
    let app = TestApp::seeded(pool).await;
    let anon = TestApp {
        cookie: None,
        app: app.app.clone(),
        pool: app.pool.clone(),
    };
    let req = |token: &str| {
        Request::get(format!("{P}/quarantine"))
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .body(Body::empty())
            .unwrap()
    };
    let res = anon.send(req(TOKEN)).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    assert_eq!(res.body["project"], "acme-monorepo");
    let names: Vec<&str> = res.body["tests"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(names.len(), 6);
    assert!(names.contains(&EXPIRING_TOMORROW) && names.contains(&HIDDEN_REGRESSION));
    assert!(
        !names.contains(&EXPIRED),
        "expired quarantines are back on the critical path"
    );
    // A signed-in user may read it too.
    assert_eq!(
        app.get(&format!("{P}/quarantine")).await.status,
        StatusCode::OK
    );

    assert_problem(
        &anon.get(&format!("{P}/quarantine")).await,
        StatusCode::UNAUTHORIZED,
        "unauthorized",
    );
    assert_problem(
        &anon.send(req("hsn_nope")).await,
        StatusCode::UNAUTHORIZED,
        "unauthorized",
    );
}
