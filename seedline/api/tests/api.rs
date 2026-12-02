//! Endpoint integration tests against a real Postgres (one fresh database per test).

mod common;

use axum::http::{header, Method, StatusCode};
use common::{assert_problem, empty, seeded, ORIGIN};
use serde_json::{json, Value};
use sqlx::PgPool;

fn ids(v: &Value) -> Vec<i64> {
    v["items"].as_array().map(|a| a.iter().filter_map(|i| i["id"].as_i64()).collect()).unwrap_or_default()
}

// ---- infra / auth ------------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn healthz_ok(pool: PgPool) {
    let app = empty(pool).await;
    let r = app.send(Method::GET, "/healthz", None, None, false).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["status"], "ok");
}

#[sqlx::test(migrations = "./migrations")]
async fn login_sets_hardened_cookie_and_me_works(pool: PgPool) {
    let mut app = empty(pool).await;
    let r = app.post("/api/v1/auth/login", json!({"email": "DEMO@seedline.dev", "password": "seedline-demo"})).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["user"]["email"], "demo@seedline.dev");
    assert_eq!(r.body["shop_name"], "Glowhaus Beauty");
    let c = r.headers.get(header::SET_COOKIE).and_then(|v| v.to_str().ok()).unwrap_or_default();
    assert!(c.starts_with("seedline_session=") && c.contains("HttpOnly") && c.contains("SameSite=Lax"), "{c}");
    // the DB stores only the SHA-256 of the token
    let token = c.split(';').next().unwrap_or_default().trim_start_matches("seedline_session=").to_string();
    let stored: Vec<u8> = sqlx::query_scalar("SELECT token_hash FROM sessions").fetch_one(&app.pool).await.unwrap();
    assert_eq!(stored, seedline::app::auth::token_hash(&token, None).to_vec());
    app.login().await;
    let me = app.get("/api/v1/auth/me").await;
    assert_eq!(me.status, StatusCode::OK);
    assert_eq!(me.body["user"]["display_name"], "Demo Admin");
    assert!(me.body["pending_requests"].is_number());
}

#[sqlx::test(migrations = "./migrations")]
async fn login_errors(pool: PgPool) {
    let app = empty(pool).await;
    let r = app.post("/api/v1/auth/login", json!({"email": "demo@seedline.dev", "password": "wrong-password"})).await;
    assert_problem(&r, 401, "unauthorized");
    let r = app.post("/api/v1/auth/login", json!({"email": "nobody@seedline.dev", "password": "wrong-password"})).await;
    assert_problem(&r, 401, "unauthorized");
    let r = app.post("/api/v1/auth/login", json!({"email": "not-an-email", "password": ""})).await;
    assert_problem(&r, 422, "validation");
    assert_eq!(r.body["errors"].as_array().map(Vec::len), Some(2));
    let r = app.post("/api/v1/auth/login", json!({"email": 5})).await;
    assert_problem(&r, 422, "validation");
    let r = app
        .send(
            Method::POST,
            "/api/v1/auth/login",
            Some(json!({"email": "a@b.c", "password": "x"})),
            Some("https://evil.example"),
            false,
        )
        .await;
    assert_problem(&r, 403, "bad-origin");
    let r = app.send(Method::POST, "/api/v1/auth/login", Some(json!({"email": "a@b.c", "password": "x"})), None, false).await;
    assert_problem(&r, 403, "bad-origin");
}

#[sqlx::test(migrations = "./migrations")]
async fn login_rate_limit_per_email(pool: PgPool) {
    let app = empty(pool).await;
    for _ in 0..5 {
        let r = app.post("/api/v1/auth/login", json!({"email": "demo@seedline.dev", "password": "nope-nope-nope"})).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    }
    // even the right password is refused while limited
    let r = app.post("/api/v1/auth/login", json!({"email": "demo@seedline.dev", "password": "seedline-demo"})).await;
    assert_problem(&r, 429, "rate-limited");
    let retry: u64 = r.headers.get(header::RETRY_AFTER).and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()).unwrap_or(0);
    assert!((1..=900).contains(&retry));
}

#[sqlx::test(migrations = "./migrations")]
async fn logout_and_unauthenticated(pool: PgPool) {
    let mut app = empty(pool).await;
    assert_problem(&app.get("/api/v1/auth/me").await, 401, "unauthorized");
    assert_problem(&app.post_empty("/api/v1/auth/logout").await, 401, "unauthorized");
    app.login().await;
    let r = app.send(Method::POST, "/api/v1/auth/logout", None, None, true).await;
    assert_problem(&r, 403, "bad-origin");
    let r = app.post_empty("/api/v1/auth/logout").await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let c = r.headers.get(header::SET_COOKIE).and_then(|v| v.to_str().ok()).unwrap_or_default();
    assert!(c.contains("Max-Age=0"));
    assert_problem(&app.get("/api/v1/auth/me").await, 401, "unauthorized");
}

#[sqlx::test(migrations = "./migrations")]
async fn sliding_session_reissues_cookie(pool: PgPool) {
    let mut app = empty(pool).await;
    app.login().await;
    sqlx::query("UPDATE sessions SET last_seen_at = now() - interval '2 days'").execute(&app.pool).await.unwrap();
    let r = app.get("/api/v1/auth/me").await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.headers.get(header::SET_COOKIE).is_some());
    let r = app.get("/api/v1/auth/me").await;
    assert!(r.headers.get(header::SET_COOKIE).is_none());
    sqlx::query("UPDATE sessions SET expires_at = now() - interval '1 second'").execute(&app.pool).await.unwrap();
    assert_problem(&app.get("/api/v1/auth/me").await, 401, "unauthorized");
}

#[sqlx::test(migrations = "./migrations")]
async fn unknown_route_and_media_type(pool: PgPool) {
    let mut app = empty(pool).await;
    app.login().await;
    assert_problem(&app.get("/api/v1/nope").await, 404, "not-found");
    let r = app.router.clone().oneshot_text("/api/v1/sim/advance", app.cookie.clone().unwrap_or_default()).await;
    assert_eq!(r, StatusCode::UNSUPPORTED_MEDIA_TYPE);
}

trait OneshotText {
    async fn oneshot_text(self, uri: &str, cookie: String) -> StatusCode;
}

impl OneshotText for axum::Router {
    async fn oneshot_text(self, uri: &str, cookie: String) -> StatusCode {
        use tower::ServiceExt;
        let req = axum::http::Request::builder()
            .method(Method::POST)
            .uri(uri)
            .header(header::ORIGIN, ORIGIN)
            .header(header::COOKIE, cookie)
            .header(header::CONTENT_TYPE, "text/plain")
            .body(axum::body::Body::from("days=1"))
            .unwrap();
        self.oneshot(req).await.unwrap().status()
    }
}

// ---- simulator & overview ----------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn sim_advance(pool: PgPool) {
    let app = seeded(pool).await;
    let before = app.get("/api/v1/auth/me").await.body["sim_day"].as_i64().unwrap_or(0);
    let r = app.post("/api/v1/sim/advance", json!({"days": 2})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(r.body["sim_day"].as_i64(), Some(before + 2));
    for k in ["new_requests", "auto_approved", "auto_rejected", "samples_shipped", "new_videos", "new_orders", "invites_sent"] {
        assert!(r.body[k].as_i64().is_some_and(|v| v >= 0), "{k}");
    }
    assert_problem(&app.post("/api/v1/sim/advance", json!({"days": 0})).await, 422, "validation");
    let r = app.post("/api/v1/sim/advance", json!({"days": 31})).await;
    assert_eq!(r.body["errors"][0]["pointer"], "/days");
    // a concurrent advance gets 409
    let _guard = app.state.advance_lock.lock().await;
    assert_problem(&app.post("/api/v1/sim/advance", json!({"days": 1})).await, 409, "conflict");
}

#[sqlx::test(migrations = "./migrations")]
async fn overview(pool: PgPool) {
    let app = seeded(pool).await;
    let r = app.get("/api/v1/overview?days=90").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(r.body["gmv_by_day"].as_array().map(Vec::len), Some(90));
    assert_eq!(r.body["kpis"]["gmv_30d_cents"]["sparkline"].as_array().map(Vec::len), Some(7));
    assert_eq!(r.body["funnel"][0]["stage"], "invited");
    assert!(r.body["funnel"][0]["conversion_bps"].is_null());
    assert!(r.body["top_creators"].as_array().is_some_and(|a| a.len() <= 5));
    assert_eq!(app.get("/api/v1/overview").await.body["gmv_by_day"].as_array().map(Vec::len), Some(30));
    assert_problem(&app.get("/api/v1/overview?days=7").await, 422, "validation");
    assert_problem(&app.get("/api/v1/overview?days=abc").await, 422, "validation");
}

// ---- requests ----------------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn requests_list_paging_and_filters(pool: PgPool) {
    let app = seeded(pool).await;
    let all = app.get("/api/v1/requests?limit=200").await;
    assert_eq!(all.status, StatusCode::OK);
    let total = all.body["total"].as_i64().unwrap_or(0);
    assert!(total > 10, "{total}");
    let p1 = app.get("/api/v1/requests?limit=5").await;
    assert_eq!(ids(&p1.body).len(), 5);
    let cursor = p1.body["next_cursor"].as_str().unwrap_or_default().to_string();
    let p2 = app.get(&format!("/api/v1/requests?limit=5&cursor={cursor}")).await;
    let mut both = ids(&p1.body);
    both.extend(ids(&p2.body));
    assert_eq!(both, ids(&all.body)[..10].to_vec());
    let pending = app.get("/api/v1/requests?status=pending").await;
    assert!(pending.body["items"]
        .as_array()
        .is_some_and(|a| a.iter().all(|i| i["status"] == "pending" && i["decided_by"].is_null())));
    let rev = app.get("/api/v1/requests?verdict=send_to_review&status=pending").await;
    assert!(rev.body["items"].as_array().is_some_and(|a| a.iter().all(|i| i["verdict"]["action"] == "send_to_review")));
    assert_eq!(rev.body["total"], pending.body["total"]);
    let decided = app.get("/api/v1/requests?status=shipped&limit=1").await;
    assert!(decided.body["items"][0]["decided_by"]["kind"].is_string());
    assert_problem(&app.get("/api/v1/requests?limit=0").await, 422, "validation");
    assert_problem(&app.get("/api/v1/requests?status=lost").await, 422, "validation");
    assert_problem(&app.get("/api/v1/requests?cursor=zzz").await, 422, "validation");
}

async fn first_pending(app: &common::TestApp) -> i64 {
    app.get("/api/v1/requests?status=pending&limit=1").await.body["items"][0]["id"].as_i64().expect("a pending request")
}

#[sqlx::test(migrations = "./migrations")]
async fn request_explanation(pool: PgPool) {
    let app = seeded(pool).await;
    let id = first_pending(&app).await;
    let r = app.get(&format!("/api/v1/requests/{id}/explanation")).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(r.body["request_id"], id);
    assert_eq!(r.body["rules"].as_array().map(Vec::len), Some(4));
    assert_eq!(r.body["rule_set_version"], 1);
    assert_problem(&app.get("/api/v1/requests/999999/explanation").await, 404, "not-found");
    assert_problem(&app.get("/api/v1/requests/abc/explanation").await, 404, "not-found");
}

#[sqlx::test(migrations = "./migrations")]
async fn request_decision_flow(pool: PgPool) {
    let app = seeded(pool).await;
    let id = first_pending(&app).await;
    let stock = |app: &common::TestApp| {
        let pool = app.pool.clone();
        async move {
            sqlx::query_scalar::<_, i32>(
                "SELECT p.sample_stock FROM products p JOIN sample_requests r ON r.product_id = p.id WHERE r.id = $1",
            )
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    let s0 = stock(&app).await;
    let r = app.post(&format!("/api/v1/requests/{id}/decision"), json!({"decision": "approve"})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(r.body["status"], "approved");
    assert_eq!(r.body["decided_by"]["kind"], "user");
    assert_eq!(r.body["decided_by"]["user_display_name"], "Demo Admin");
    assert_eq!(stock(&app).await, s0 - 1);
    assert_problem(&app.post(&format!("/api/v1/requests/{id}/decision"), json!({"decision": "approve"})).await, 409, "conflict");
    let r = app.post(&format!("/api/v1/requests/{id}/decision"), json!({"decision": "revert"})).await;
    assert_eq!(r.body["status"], "pending");
    assert_eq!(stock(&app).await, s0);
    assert_problem(&app.post(&format!("/api/v1/requests/{id}/decision"), json!({"decision": "revert"})).await, 409, "conflict");
    assert_problem(&app.post(&format!("/api/v1/requests/{id}/decision"), json!({"decision": "maybe"})).await, 422, "validation");
    assert_problem(&app.post("/api/v1/requests/999999/decision", json!({"decision": "reject"})).await, 404, "not-found");
    // shipped requests are immutable
    let shipped = app.get("/api/v1/requests?status=shipped&limit=1").await.body["items"][0]["id"].as_i64().unwrap_or(0);
    let r = app.post(&format!("/api/v1/requests/{shipped}/decision"), json!({"decision": "revert"})).await;
    assert_problem(&r, 409, "conflict");
    // out of stock
    sqlx::query("UPDATE products SET sample_stock = 0").execute(&app.pool).await.unwrap();
    assert_problem(&app.post(&format!("/api/v1/requests/{id}/decision"), json!({"decision": "approve"})).await, 409, "conflict");
}

#[sqlx::test(migrations = "./migrations")]
async fn bulk_decision(pool: PgPool) {
    let app = seeded(pool).await;
    let pending = ids(&app.get("/api/v1/requests?status=pending&limit=3").await.body);
    let shipped = ids(&app.get("/api/v1/requests?status=shipped&limit=1").await.body);
    let mut all = pending.clone();
    all.extend(&shipped);
    all.push(999_999);
    let r = app.post("/api/v1/requests/bulk-decision", json!({"ids": all, "decision": "reject"})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(r.body["succeeded"].as_i64(), Some(pending.len() as i64));
    assert_eq!(r.body["failed"], 2);
    let res = r.body["results"].as_array().cloned().unwrap_or_default();
    assert_eq!(res[pending.len()]["status"], "shipped");
    assert_eq!(res[pending.len()]["ok"], false);
    assert!(res[pending.len() + 1]["status"].is_null());
    assert_problem(
        &app.post("/api/v1/requests/bulk-decision", json!({"ids": [], "decision": "reject"})).await,
        422,
        "validation",
    );
    assert_problem(
        &app.post("/api/v1/requests/bulk-decision", json!({"ids": [1, 1], "decision": "reject"})).await,
        422,
        "validation",
    );
}

// ---- rules ---------------------------------------------------------------------------------------

fn draft_rules(min_followers: i64) -> Value {
    json!([
        {"id": "r_block_tiny", "name": "Block tiny accounts", "action": "auto_reject",
         "conditions": [{"field": "followers", "op": "lte", "value": 1500}]},
        {"id": "r_reach", "name": "Reach", "action": "auto_approve",
         "conditions": [{"field": "followers", "op": "gte", "value": min_followers},
                        {"field": "category_match", "op": "eq", "value": true}]}
    ])
}

#[sqlx::test(migrations = "./migrations")]
async fn rules_draft_publish_history(pool: PgPool) {
    let app = seeded(pool).await;
    let r = app.get("/api/v1/rules").await;
    assert_eq!(r.body["live"]["version"], 1);
    assert_eq!(r.body["live"]["fallthrough"], "send_to_review");
    assert!(r.body["draft"].is_null());
    let d = app.put("/api/v1/rules/draft", json!({"rules": draft_rules(5000)})).await;
    assert_eq!(d.status, StatusCode::OK, "{}", d.body);
    assert_eq!(d.body["status"], "draft");
    assert_eq!(d.body["version"], 2);
    assert_eq!(d.body["revision"], 1);
    assert_eq!(d.body["base_version"], 1);
    let d2 = app.put("/api/v1/rules/draft", json!({"revision": 1, "rules": draft_rules(6000)})).await;
    assert_eq!(d2.body["revision"], 2);
    assert_problem(&app.put("/api/v1/rules/draft", json!({"revision": 1, "rules": []})).await, 409, "conflict");
    assert_problem(&app.put("/api/v1/rules/draft", json!({"rules": []})).await, 409, "conflict");
    let bad = app
        .put(
            "/api/v1/rules/draft",
            json!({"revision": 2, "rules": [{"id": "Bad", "name": "x", "action": "auto_approve", "conditions": []}]}),
        )
        .await;
    assert_problem(&bad, 422, "validation");
    assert_eq!(bad.body["errors"][0]["pointer"], "/rules/0/id");
    assert_problem(&app.post("/api/v1/rules/publish", json!({"revision": 1, "note": "stale"})).await, 409, "conflict");
    assert_problem(&app.post("/api/v1/rules/publish", json!({"revision": 2, "note": ""})).await, 422, "validation");
    let p = app.post("/api/v1/rules/publish", json!({"revision": 2, "note": "Wider reach"})).await;
    assert_eq!(p.status, StatusCode::OK, "{}", p.body);
    assert_eq!(p.body["status"], "live");
    assert_eq!(p.body["version"], 2);
    assert_eq!(p.body["note"], "Wider reach");
    assert_problem(&app.post("/api/v1/rules/publish", json!({"revision": 2, "note": "again"})).await, 409, "conflict");
    let v = app.get("/api/v1/rules/versions").await;
    assert_eq!(v.body["items"][0]["version"], 2);
    assert_eq!(v.body["items"][1]["status"], "archived");
    assert_eq!(v.body["items"][0]["rule_count"], 2);
    let one = app.get("/api/v1/rules/versions/1").await;
    assert_eq!(one.body["status"], "archived");
    assert_problem(&app.get("/api/v1/rules/versions/99").await, 404, "not-found");
    assert_problem(&app.get("/api/v1/rules/versions/x").await, 404, "not-found");
    // discard
    app.put("/api/v1/rules/draft", json!({"rules": draft_rules(1)})).await;
    assert_eq!(app.delete("/api/v1/rules/draft").await.status, StatusCode::NO_CONTENT);
    assert!(app.get("/api/v1/rules").await.body["draft"].is_null());
    assert_eq!(app.delete("/api/v1/rules/draft").await.status, StatusCode::NO_CONTENT);
    assert_problem(&app.send(Method::DELETE, "/api/v1/rules/draft", None, None, true).await, 403, "bad-origin");
}

#[sqlx::test(migrations = "./migrations")]
async fn rules_replay(pool: PgPool) {
    let app = seeded(pool).await;
    let live = app.get("/api/v1/rules").await.body["live"]["rules"].clone();
    let same = app.post("/api/v1/rules/replay", json!({"rules": live})).await;
    assert_eq!(same.status, StatusCode::OK, "{}", same.body);
    assert_eq!(same.body["before"], same.body["after"]);
    assert_eq!(same.body["flips"]["total"], 0);
    assert_eq!(same.body["window_days"], 90);
    assert_eq!(same.body["baseline_version"], 1);
    let n = same.body["request_count"].as_i64().unwrap_or(0);
    let matched: i64 =
        same.body["rule_matches"].as_array().map(|a| a.iter().filter_map(|m| m["matched"].as_i64()).sum()).unwrap_or(0);
    assert_eq!(matched + same.body["fallthrough_matched"].as_i64().unwrap_or(0), n);

    let all = app
        .post(
            "/api/v1/rules/replay",
            json!({"rules": [{"id": "all", "name": "Approve all", "action": "auto_approve", "conditions": []}], "flip_limit": 3}),
        )
        .await;
    assert_eq!(all.body["after"]["approved"].as_i64(), Some(n));
    assert!(all.body["flips"]["total"].as_i64().unwrap_or(0) > 0);
    assert!(all.body["flips"]["items"].as_array().is_some_and(|a| a.len() <= 3));
    let flip = &all.body["flips"]["items"][0];
    assert_eq!(flip["to"], "approved");
    assert_eq!(flip["trace"]["matched_rule_id"], "all");
    assert!(flip["trace"]["rule_set_version"].is_null());
    let sell = app
        .post(
            "/api/v1/rules/replay",
            json!({"rules": [{"id": "all", "name": "Approve all", "action": "auto_approve", "conditions": []}], "flip_filter": "would_sell"}),
        )
        .await;
    assert!(sell.body["flips"]["items"]
        .as_array()
        .is_some_and(|a| a.iter().all(|f| f["outcome"]["sold_gmv_cents"].as_i64() > Some(0))));
    let bad = app
        .post(
            "/api/v1/rules/replay",
            json!({"rules": [{"id": "a", "name": "a", "action": "auto_approve",
            "conditions": [{"field": "category_match", "op": "gte", "value": true}]}]}),
        )
        .await;
    assert_problem(&bad, 422, "validation");
    assert_eq!(bad.body["errors"][0]["pointer"], "/rules/0/conditions/0/op");
    assert_problem(&app.post("/api/v1/rules/replay", json!({"rules": [], "flip_limit": 500})).await, 422, "validation");
    assert_problem(&app.post("/api/v1/rules/replay", json!({"rules": [{"id": "a"}]})).await, 422, "validation");
}

// ---- creators & products -----------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn creators_list(pool: PgPool) {
    let app = seeded(pool).await;
    let r = app.get("/api/v1/creators?page_size=200").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["total"], 80);
    // default sort roi_bps desc, nulls last
    let rois: Vec<Option<i64>> = r.body["items"].as_array().unwrap().iter().map(|i| i["roi_bps"].as_i64()).collect();
    let first_null = rois.iter().position(Option::is_none).unwrap_or(rois.len());
    assert!(rois[first_null..].iter().all(Option::is_none));
    assert!(rois[..first_null].windows(2).all(|w| w[0] >= w[1]));
    let micro = app.get("/api/v1/creators?tier=micro&tier=mid&sort=followers&order=asc").await;
    let f: Vec<i64> = micro.body["items"].as_array().unwrap().iter().filter_map(|i| i["followers"].as_i64()).collect();
    assert!(f.windows(2).all(|w| w[0] <= w[1]) && f.iter().all(|x| *x >= 10_000 && *x < 500_000));
    let page2 = app.get("/api/v1/creators?page=2&page_size=10&sort=handle").await;
    assert_eq!(page2.body["items"].as_array().map(Vec::len), Some(10));
    assert_eq!(page2.body["page"], 2);
    let roi = app.get("/api/v1/creators?roi_min_bps=10000").await;
    assert!(roi.body["items"].as_array().unwrap().iter().all(|i| i["roi_bps"].as_i64() >= Some(10_000)));
    assert_problem(&app.get("/api/v1/creators?sort=nope").await, 422, "validation");
    assert_problem(&app.get("/api/v1/creators?page_size=500").await, 422, "validation");
}

#[sqlx::test(migrations = "./migrations")]
async fn creator_detail_patch_orders(pool: PgPool) {
    let app = seeded(pool).await;
    let top = app.get("/api/v1/creators?page_size=1").await.body["items"][0]["id"].as_i64().unwrap();
    let d = app.get(&format!("/api/v1/creators/{top}")).await;
    assert_eq!(d.status, StatusCode::OK, "{}", d.body);
    let roi = &d.body["roi"];
    assert_eq!(
        roi["sample_cogs_cents"].as_i64().unwrap()
            + roi["shipping_cents"].as_i64().unwrap()
            + roi["commission_cents"].as_i64().unwrap(),
        d.body["cost_cents"].as_i64().unwrap()
    );
    assert!(d.body["timeline"].as_array().is_some_and(|t| !t.is_empty()));
    assert_problem(&app.get("/api/v1/creators/999999").await, 404, "not-found");

    let p = app
        .patch(&format!("/api/v1/creators/{top}"), json!({"notes": "Great fit", "tags": ["vip", "q4-push"], "stage": "ghosted"}))
        .await;
    assert_eq!(p.status, StatusCode::OK, "{}", p.body);
    assert_eq!(p.body["notes"], "Great fit");
    assert_eq!(p.body["stage"], "ghosted");
    let last = p.body["timeline"].as_array().and_then(|t| t.last().cloned()).unwrap_or_default();
    assert_eq!(last["stage"], "ghosted");
    assert_eq!(last["actor"], "Demo Admin");
    assert_problem(&app.patch(&format!("/api/v1/creators/{top}"), json!({"tags": ["Bad Tag"]})).await, 422, "validation");
    assert_problem(&app.patch(&format!("/api/v1/creators/{top}"), json!({})).await, 422, "validation");
    assert_problem(&app.patch(&format!("/api/v1/creators/{top}"), json!({"stage": "famous"})).await, 422, "validation");
    assert_problem(&app.patch("/api/v1/creators/999999", json!({"notes": "x"})).await, 404, "not-found");

    let o = app.get(&format!("/api/v1/creators/{top}/orders?limit=2")).await;
    assert_eq!(o.status, StatusCode::OK);
    if let Some(c) = o.body["next_cursor"].as_str() {
        let o2 = app.get(&format!("/api/v1/creators/{top}/orders?limit=2&cursor={c}")).await;
        assert_ne!(ids(&o.body), ids(&o2.body));
    }
    assert_problem(&app.get("/api/v1/creators/999999/orders").await, 404, "not-found");
}

#[sqlx::test(migrations = "./migrations")]
async fn products(pool: PgPool) {
    let app = seeded(pool).await;
    let r = app.get("/api/v1/products").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["items"].as_array().map(Vec::len), Some(12));
    assert!(r.body["items"][0]["commission_bps"].is_number());
    let anon = app.send(Method::GET, "/api/v1/products", None, None, false).await;
    assert_problem(&anon, 401, "unauthorized");
}

#[sqlx::test(migrations = "./migrations")]
async fn sql_rounding_matches_rust(pool: PgPool) {
    let app = seeded(pool).await;
    let mut conn = app.pool.acquire().await.unwrap();
    for (n, d) in [(1, 3), (2, 3), (1, 20_000), (214_000, 8_240), (0, 7), (5, 0), (99_999, 7)] {
        let sql = seedline::store::creators::sql_ratio_bps(&mut conn, n, d).await.unwrap();
        assert_eq!(sql, seedline::domain::money::ratio_bps(n, d), "{n}/{d}");
    }
    let rows: Vec<(i64, i64, Option<i32>)> =
        sqlx::query_as("SELECT attributed_gmv_cents, cost_cents, roi_bps FROM creator_metrics")
            .fetch_all(&app.pool)
            .await
            .unwrap();
    for (g, c, r) in rows {
        assert_eq!(r, seedline::domain::money::ratio_bps(g, c));
    }
}

// ---- campaigns ---------------------------------------------------------------------------------

fn campaign(name: &str, template: &str) -> Value {
    json!({"name": name, "product_id": 1, "template": template, "daily_cap": 5,
           "audience": {"tiers": ["nano", "micro", "mid", "macro"], "stages": [], "categories": [], "roi_min_bps": null, "roi_max_bps": null}})
}

#[sqlx::test(migrations = "./migrations")]
async fn campaigns_crud(pool: PgPool) {
    let app = seeded(pool).await;
    let l = app.get("/api/v1/campaigns").await;
    assert_eq!(l.body["items"].as_array().map(Vec::len), Some(2));
    assert!(l.body["items"][0]["counts"]["sent"].is_number());
    let c = app.post("/api/v1/campaigns", campaign("Holiday", "Hi {{first_name}}, try {{product}} for {{commission}}")).await;
    assert_eq!(c.status, StatusCode::CREATED, "{}", c.body);
    assert_eq!(c.body["status"], "draft");
    assert_eq!(c.body["counts"]["queued"], 0);
    let id = c.body["id"].as_i64().unwrap();
    let bad = app.post("/api/v1/campaigns", campaign("Bad", "Use {{discount}}")).await;
    assert_problem(&bad, 422, "validation");
    assert_eq!(bad.body["errors"][0]["pointer"], "/template");
    let mut no_product = campaign("x", "hi");
    no_product["product_id"] = json!(999);
    no_product["daily_cap"] = json!(0);
    assert_eq!(app.post("/api/v1/campaigns", no_product).await.body["errors"].as_array().map(Vec::len), Some(2));
    assert_eq!(app.get(&format!("/api/v1/campaigns/{id}")).await.body["name"], "Holiday");
    assert_problem(&app.get("/api/v1/campaigns/999").await, 404, "not-found");
    let u = app.put(&format!("/api/v1/campaigns/{id}"), campaign("Holiday v2", "Hi {{handle}}")).await;
    assert_eq!(u.body["name"], "Holiday v2");
    assert_problem(&app.put("/api/v1/campaigns/999", campaign("x", "y")).await, 404, "not-found");
    // running campaigns are locked
    assert_eq!(app.post_empty(&format!("/api/v1/campaigns/{id}/launch")).await.body["status"], "running");
    assert_problem(&app.put(&format!("/api/v1/campaigns/{id}"), campaign("x", "y")).await, 409, "conflict");
}

#[sqlx::test(migrations = "./migrations")]
async fn campaign_previews(pool: PgPool) {
    let app = seeded(pool).await;
    let all = json!({"tiers": [], "stages": [], "categories": []});
    let n = app.post("/api/v1/campaigns/audience-preview", all.clone()).await;
    assert_eq!(n.status, StatusCode::OK, "{}", n.body);
    let count = n.body["count"].as_i64().unwrap();
    let none = app.post("/api/v1/campaigns/audience-preview", json!({"tiers": ["macro"], "roi_min_bps": 9999999})).await;
    assert_eq!(none.body["count"], 0);
    assert_problem(&app.post("/api/v1/campaigns/audience-preview", json!({"tiers": ["giga"]})).await, 422, "validation");
    let t = app
        .post("/api/v1/campaigns/template-preview",
              json!({"template": "Hi {{first_name}} {{oops}}, {{commission}}", "product_id": 1, "audience": all, "sample_index": count + 1}))
        .await;
    assert_eq!(t.status, StatusCode::OK, "{}", t.body);
    if count > 0 {
        assert_eq!(t.body["sample_index"].as_i64(), Some((count + 1) % count));
        assert!(t.body["creator"]["handle"].is_string());
    }
    assert_eq!(t.body["unknown_variables"], json!(["oops"]));
    assert!(t.body["rendered"].as_str().is_some_and(|s| s.contains("{{oops}}") && s.contains('%')));
    let bad = app.post("/api/v1/campaigns/template-preview", json!({"template": "x", "product_id": 999, "audience": {}})).await;
    assert_problem(&bad, 422, "validation");
}

#[sqlx::test(migrations = "./migrations")]
async fn campaign_launch_pause_outbox(pool: PgPool) {
    let app = seeded(pool).await;
    let audience = app.post("/api/v1/campaigns/audience-preview", json!({})).await.body["count"].as_i64().unwrap();
    let id = app.post("/api/v1/campaigns", campaign("Launch me", "Hi {{first_name}}")).await.body["id"].as_i64().unwrap();
    assert_problem(&app.post_empty(&format!("/api/v1/campaigns/{id}/pause")).await, 409, "conflict");
    let l = app.post_empty(&format!("/api/v1/campaigns/{id}/launch")).await;
    assert_eq!(l.status, StatusCode::OK, "{}", l.body);
    assert_eq!(l.body["status"], "running");
    assert_eq!(l.body["counts"]["queued"].as_i64(), Some(audience));
    assert_eq!(l.body["sending_today"].as_i64(), Some(audience.min(5)));
    assert!(l.body["launched_at"].is_string());
    assert_problem(&app.post_empty(&format!("/api/v1/campaigns/{id}/launch")).await, 409, "conflict");
    assert_problem(&app.post_empty("/api/v1/campaigns/999/launch").await, 404, "not-found");
    let p = app.post_empty(&format!("/api/v1/campaigns/{id}/pause")).await;
    assert_eq!(p.body["status"], "paused");
    assert_eq!(p.body["sending_today"], 0);
    // paused: template editable, audience locked
    let mut edit = campaign("Launch me", "Hello {{first_name}}");
    assert_eq!(app.put(&format!("/api/v1/campaigns/{id}"), edit.clone()).await.status, StatusCode::OK);
    edit["audience"]["tiers"] = json!(["nano"]);
    assert_problem(&app.put(&format!("/api/v1/campaigns/{id}"), edit).await, 409, "conflict");
    assert_problem(&app.post_empty("/api/v1/campaigns/999/pause").await, 404, "not-found");
    assert_eq!(app.post_empty(&format!("/api/v1/campaigns/{id}/launch")).await.body["status"], "running");
    // the simulator sends up to the daily cap
    app.post("/api/v1/sim/advance", json!({"days": 1})).await;
    let o = app.get(&format!("/api/v1/campaigns/{id}/outbox?state=sent")).await;
    assert_eq!(o.status, StatusCode::OK);
    assert_eq!(o.body["items"].as_array().map(Vec::len), Some(audience.min(5) as usize));
    let q = app.get(&format!("/api/v1/campaigns/{id}/outbox?limit=2")).await;
    assert_eq!(q.body["items"].as_array().map(Vec::len), Some(2.min(audience as usize)));
    assert_problem(&app.get("/api/v1/campaigns/999/outbox").await, 404, "not-found");
    assert_problem(&app.get(&format!("/api/v1/campaigns/{id}/outbox?state=lost")).await, 422, "validation");
}
