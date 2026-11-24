//! Integration tests: every endpoint has a happy path and an error path, and every response
//! is validated against handoff/arch/openapi.yaml. Needs Postgres (TEST_DATABASE_URL, default
//! postgres://postgres@localhost:5433/postgres).

mod common;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use common::{assert_contract, Res, TestApp, EMAIL, ORIGIN, PASSWORD};
use serde_json::{json, Value};

fn expect(method: &str, path: &str, res: &Res, status: u16) {
    assert_eq!(res.status.as_u16(), status, "{method} {path}: {}", res.body);
    assert_contract(method, path, res);
}

fn i(v: &Value) -> i64 {
    v.as_i64().unwrap_or_else(|| panic!("not an integer: {v}"))
}

// ------------------------------------------------------------------ auth

#[tokio::test]
async fn login_me_logout() {
    let mut app = TestApp::new().await;
    let r = app.post("/api/auth/login", json!({"email": EMAIL, "password": PASSWORD})).await;
    expect("POST", "/api/auth/login", &r, 200);
    let cookie = r.headers.get(header::SET_COOKIE).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    assert!(cookie.starts_with("ullage_session=") && cookie.contains("HttpOnly") && cookie.contains("SameSite=Lax"));
    app.cookie = cookie.split(';').next().map(str::to_string);
    let me = app.get("/api/auth/me").await;
    expect("GET", "/api/auth/me", &me, 200);
    assert_eq!(me.body["email"], EMAIL);
    let out = app.call(Method::POST, "/api/auth/logout", None).await;
    expect("POST", "/api/auth/logout", &out, 204);
    let me = app.get("/api/auth/me").await;
    expect("GET", "/api/auth/me", &me, 401);
    let out = app.call(Method::POST, "/api/auth/logout", None).await;
    expect("POST", "/api/auth/logout", &out, 401);
}

#[tokio::test]
async fn login_errors_and_rate_limit() {
    let app = TestApp::new().await;
    let r = app.post("/api/auth/login", json!({"email": EMAIL, "password": "wrong-password!"})).await;
    expect("POST", "/api/auth/login", &r, 401);
    let unknown = app.post("/api/auth/login", json!({"email": "nobody@ullage.dev", "password": "wrong-password!"})).await;
    assert_eq!(unknown.body["detail"], r.body["detail"], "same message for unknown email");
    let r = app.post("/api/auth/login", json!({"email": "not-an-email", "password": "x"})).await;
    expect("POST", "/api/auth/login", &r, 422);
    assert!(r.body["errors"]["email"].is_array());
    // 1 failed attempt above + 9 more = 10 per (IP, email) per minute; the 11th is throttled.
    for _ in 0..9 {
        app.post("/api/auth/login", json!({"email": EMAIL, "password": "wrong-password!"})).await;
    }
    let r = app.post("/api/auth/login", json!({"email": EMAIL, "password": PASSWORD})).await;
    expect("POST", "/api/auth/login", &r, 429);
    assert!(r.headers.get(header::RETRY_AFTER).is_some());
}

#[tokio::test]
async fn csrf_origin_required_for_unsafe_methods() {
    let app = TestApp::authed().await;
    let mut req = Request::builder()
        .method(Method::POST)
        .uri("/api/sim/step")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::COOKIE, app.cookie.clone().unwrap_or_default())
        .header(header::ORIGIN, "https://evil.example")
        .body(Body::from(r#"{"hours":1}"#))
        .unwrap();
    let r = app.send(req).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(r.headers.get(header::CONTENT_TYPE).unwrap(), "application/problem+json");
    req = Request::builder()
        .method(Method::POST)
        .uri("/api/auth/login")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({"email": EMAIL, "password": PASSWORD}).to_string()))
        .unwrap();
    assert_eq!(app.send(req).await.status, StatusCode::FORBIDDEN);
    // unknown endpoints and wrong methods are problem+json too
    let r = app.get("/api/nope").await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = app.call(Method::PATCH, "/api/products", Some(json!({}))).await;
    assert_eq!(r.status, StatusCode::METHOD_NOT_ALLOWED);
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
            .body(Body::from(json!({"email": EMAIL, "password": "wrong-password!"}).to_string()))
            .unwrap()
    };
    for _ in 0..10 {
        assert_eq!(app.send(attempt("203.0.113.7")).await.status, StatusCode::UNAUTHORIZED);
    }
    assert_eq!(app.send(attempt("203.0.113.7")).await.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(app.send(attempt("198.51.100.9")).await.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn protected_routes_require_session() {
    let app = TestApp::new().await;
    for (m, p, u) in [
        ("GET", "/api/sim/clock", "/api/sim/clock"),
        ("GET", "/api/inventory", "/api/inventory"),
        ("GET", "/api/dispatch/board", "/api/dispatch/board"),
        ("GET", "/api/products", "/api/products"),
        ("GET", "/api/sites", "/api/sites"),
        ("GET", "/api/terminals", "/api/terminals"),
        ("GET", "/api/trucks", "/api/trucks"),
        ("GET", "/api/loads", "/api/loads"),
        ("GET", "/api/sites/{siteId}/inventory", "/api/sites/1/inventory"),
        ("GET", "/api/loads/{loadId}", "/api/loads/1"),
    ] {
        let r = app.get(u).await;
        expect(m, p, &r, 401);
    }
    for (p, u) in [
        ("/api/sim/reset", "/api/sim/reset"),
        ("/api/loads/suggest", "/api/loads/suggest"),
        ("/api/sim/step", "/api/sim/step"),
    ] {
        let r = app.post(u, json!({"hours": 1})).await;
        expect("POST", p, &r, 401);
    }
}

// ------------------------------------------------------------------ sim

#[tokio::test]
async fn sim_clock_step_reset() {
    let app = TestApp::authed().await;
    let c = app.get("/api/sim/clock").await;
    expect("GET", "/api/sim/clock", &c, 200);
    assert_eq!(c.body["now"], "2026-11-23T06:00:00Z");
    assert_eq!(c.body["plan_window"]["from"], "2026-11-23T04:00:00Z");
    let inv0 = app.get("/api/inventory").await.body;

    let r = app.post("/api/sim/step", json!({"hours": 0})).await;
    expect("POST", "/api/sim/step", &r, 422);
    assert!(r.body["errors"]["hours"].is_array());
    let r = app.post("/api/sim/step", json!({"hours": 20})).await;
    expect("POST", "/api/sim/step", &r, 200);
    assert_eq!(r.body["now"], "2026-11-24T02:00:00Z");
    assert_eq!(r.body["step_count"], 20);
    let log = &r.body["last_step"];
    assert!(i(&log["deliveries_landed"]) >= 1, "the seeded in-flight load lands: {log}");
    assert!(i(&log["rack_prices_changed"]) > 0, "midnight writes new prices");
    // crossing 04:00 creates the next plan day's shifts
    let r = app.post("/api/sim/step", json!({"hours": 3})).await;
    expect("POST", "/api/sim/step", &r, 200);
    let trucks = app.get("/api/trucks").await;
    assert!(trucks.body.as_array().unwrap().iter().any(|t| t["shift"]["starts_at"] == "2026-11-24T05:00:00Z"));

    let r = app.call(Method::POST, "/api/sim/reset", None).await;
    expect("POST", "/api/sim/reset", &r, 200);
    assert_eq!(r.body["step_count"], 0);
    assert!(r.body["last_step"].is_null());
    let inv1 = app.get("/api/inventory").await.body;
    assert_eq!(inv0, inv1, "same seed = same data");
    let r = app.post("/api/sim/reset", json!({"seed": 7})).await;
    expect("POST", "/api/sim/reset", &r, 200);
    assert_eq!(r.body["seed"], 7);
    assert_ne!(app.get("/api/inventory").await.body["rows"], inv1["rows"]);
}

#[tokio::test]
async fn sim_step_is_deterministic() {
    let a = TestApp::authed().await;
    let b = TestApp::authed().await;
    let ra = a.post("/api/sim/step", json!({"hours": 6})).await;
    let rb = b.post("/api/sim/step", json!({"hours": 6})).await;
    assert_eq!(ra.body, rb.body);
    assert_eq!(a.get("/api/inventory").await.body, b.get("/api/inventory").await.body);
}

// ------------------------------------------------------------------ inventory

#[tokio::test]
async fn inventory_grid_and_filters() {
    let app = TestApp::authed().await;
    let r = app.get("/api/inventory").await;
    expect("GET", "/api/inventory", &r, 200);
    let rows = r.body["rows"].as_array().unwrap();
    assert!(rows.len() >= 50);
    let s = &r.body["summary"];
    assert_eq!(i(&s["runout_lt_12h"]) + i(&s["in_reorder_window"]) + i(&s["healthy"]), rows.len() as i64);
    assert!(i(&s["runout_lt_12h"]) > 0 && i(&s["in_reorder_window"]) > 0);
    // urgency sort: reds first
    assert_eq!(rows[0]["severity"], "red");
    assert_eq!(rows[0]["sparkline"]["history"].as_array().unwrap().len(), 48);
    assert_eq!(rows[0]["sparkline"]["forecast"].as_array().unwrap().len(), 24);
    let r = app.get("/api/inventory?product=premium&reorder_only=true").await;
    expect("GET", "/api/inventory", &r, 200);
    assert!(r.body["rows"].as_array().unwrap().iter().all(|x| x["product"]["code"] == "premium"));
    let r = app.get("/api/inventory?q=northgate&sort=fill").await;
    expect("GET", "/api/inventory", &r, 200);
    assert!(r.body["rows"].as_array().unwrap().iter().all(|x| x["site"]["city"] == "Northgate"));
    let r = app.get("/api/inventory?sort=bogus&product=kerosene").await;
    expect("GET", "/api/inventory", &r, 422);
    assert!(r.body["errors"]["sort"].is_array() && r.body["errors"]["product"].is_array());
}

#[tokio::test]
async fn site_inventory_drawer() {
    let app = TestApp::authed().await;
    let r = app.get("/api/sites/1/inventory").await;
    expect("GET", "/api/sites/{siteId}/inventory", &r, 200);
    let t = &r.body["tanks"][0];
    assert_eq!(t["projection"].as_array().unwrap().len(), 24);
    assert!(t["history"].as_array().unwrap().len() >= 48);
    assert_eq!(t["why"]["reading_at"], "2026-11-23T06:00:00Z");
    let r = app.get("/api/sites/9999/inventory").await;
    expect("GET", "/api/sites/{siteId}/inventory", &r, 404);
    let r = app.get("/api/sites/abc/inventory").await;
    expect("GET", "/api/sites/{siteId}/inventory", &r, 404);
}

// ------------------------------------------------------------------ buying

#[tokio::test]
async fn best_buy_ranking() {
    let app = TestApp::authed().await;
    let r = app.get("/api/best-buy?product_id=1&site_id=1").await;
    expect("GET", "/api/best-buy", &r, 200);
    assert_eq!(r.body["gallons"], 9000);
    let opts = r.body["options"].as_array().unwrap();
    assert!(opts.len() >= 5);
    assert_eq!(opts[0]["rank"], 1);
    let ranked: Vec<i64> = opts.iter().filter(|o| o["rankable"] == true).map(|o| i(&o["landed_micros"])).collect();
    assert!(ranked.windows(2).all(|w| w[0] <= w[1]), "landed ascending");
    for o in opts {
        assert_eq!(i(&o["landed_micros"]), i(&o["rack_micros"]) + i(&o["freight_micros"]) + i(&o["tax_micros"]));
    }
    // Pinemark at Brook has a 6,000 gal allocation: unrankable, listed last with a reason.
    let ex = opts.iter().find(|o| o["excluded_reason"] == "allocation_exhausted").expect("exhausted option");
    assert!(ex["rank"].is_null());
    assert_eq!(opts.last().unwrap()["rankable"], false);
    let r = app.get("/api/best-buy?site_id=1").await;
    expect("GET", "/api/best-buy", &r, 422);
    let r = app.get("/api/best-buy?product_id=1&site_id=9999").await;
    expect("GET", "/api/best-buy", &r, 404);
    let r = app.get("/api/best-buy?product_id=1&site_id=1&gallons=50000").await;
    expect("GET", "/api/best-buy", &r, 422);
}

#[tokio::test]
async fn rack_prices_list_history_and_edit() {
    let app = TestApp::authed().await;
    let r = app.get("/api/rack-prices").await;
    expect("GET", "/api/rack-prices", &r, 200);
    assert_eq!(r.body["date"], "2026-11-23");
    let first = r.body["items"][0].clone();
    let r = app.get("/api/rack-prices?date=23-11-2026").await;
    expect("GET", "/api/rack-prices", &r, 422);

    let h = app.get("/api/rack-prices/history?product_id=1").await;
    expect("GET", "/api/rack-prices/history", &h, 200);
    assert_eq!(h.body["from"], "2026-11-17");
    assert_eq!(h.body["series"][0]["points"].as_array().unwrap().len(), 7);
    let h = app.get("/api/rack-prices/history?product_id=1&days=99").await;
    expect("GET", "/api/rack-prices/history", &h, 422);

    let id = i(&first["id"]);
    let r = app.patch(&format!("/api/rack-prices/{id}"), json!({"price_micros": 2_341_750})).await;
    expect("PATCH", "/api/rack-prices/{priceId}", &r, 422);
    assert_eq!(r.body["errors"]["price_micros"][0], "Enter a price like 2.3417");
    let r = app.patch(&format!("/api/rack-prices/{id}"), json!({"price_micros": 2_341_700})).await;
    expect("PATCH", "/api/rack-prices/{priceId}", &r, 200);
    assert_eq!(r.body["price_micros"], 2_341_700);
    let r = app.patch("/api/rack-prices/999999", json!({"price_micros": 2_341_700})).await;
    expect("PATCH", "/api/rack-prices/{priceId}", &r, 404);
}

// ------------------------------------------------------------------ dispatch

async fn tray_load(app: &TestApp) -> Value {
    let b = app.get("/api/dispatch/board").await;
    b.body["unassigned"][0].clone()
}

fn eval_body(load: &Value, truck_id: i64, start: &str) -> Value {
    let drops: Vec<Value> = load["drops"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            let sid = &d["site"]["id"];
            let comps: Vec<Value> = load["compartments"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|c| &c["site_id"] == sid)
                .map(|c| json!({"position": c["position"], "gallons": c["gallons"]}))
                .collect();
            json!({"site_id": sid, "compartments": comps})
        })
        .collect();
    json!({
        "load_id": load["id"], "product_id": load["product"]["id"], "truck_id": truck_id, "start_at": start,
        "terminal_id": load["terminal"]["id"], "supplier_id": load["supplier"]["id"], "drops": drops
    })
}

#[tokio::test]
async fn dispatch_board_and_evaluate() {
    let app = TestApp::authed().await;
    let b = app.get("/api/dispatch/board").await;
    expect("GET", "/api/dispatch/board", &b, 200);
    assert_eq!(b.body["lanes"].as_array().unwrap().len(), 6);
    assert_eq!(b.body["snap_minutes"], 15);
    assert!(b.body["lanes"][4]["shift"].is_null(), "T-05 is off today");
    let load = b.body["unassigned"][0].clone();
    assert!(!load.is_null());

    // T-03 is free from 06:00
    let r = app.post("/api/plan/evaluate", eval_body(&load, 3, "2026-11-23T09:00:00Z")).await;
    expect("POST", "/api/plan/evaluate", &r, 200);
    assert!(r.body["issues"].as_array().unwrap().iter().all(|i| i["blocking"] == false), "{}", r.body);
    assert_eq!(r.body["trip"]["legs"][0]["kind"], "load");
    let l = &r.body["landed"];
    assert_eq!(i(&l["landed_micros"]), i(&l["rack_micros"]) + i(&l["freight_micros"]) + i(&l["tax_micros"]));
    // before now and overlapping the loaded load on T-01
    let r = app.post("/api/plan/evaluate", eval_body(&load, 1, "2026-11-23T05:45:00Z")).await;
    expect("POST", "/api/plan/evaluate", &r, 200);
    assert_eq!(r.body["overall"], "red");
    let codes: Vec<&str> = r.body["issues"].as_array().unwrap().iter().filter_map(|i| i["code"].as_str()).collect();
    assert!(codes.contains(&"before_now") && codes.contains(&"overlap"), "{codes:?}");
    // T-05 has no shift and only 4 compartments
    let mut big = eval_body(&load, 5, "2026-11-23T09:00:00Z");
    big["drops"][0]["compartments"] = json!([{"position": 5, "gallons": 1800}]);
    let r = app.post("/api/plan/evaluate", big).await;
    expect("POST", "/api/plan/evaluate", &r, 200);
    let codes: Vec<&str> = r.body["issues"].as_array().unwrap().iter().filter_map(|i| i["code"].as_str()).collect();
    assert!(codes.contains(&"no_shift") && codes.contains(&"compartment_missing"), "{codes:?}");
    assert!(r.body["compartments"][0]["capacity_gal"].is_null());
    // validation errors
    let r = app.post("/api/plan/evaluate", eval_body(&load, 3, "2026-11-23T09:07:00Z")).await;
    expect("POST", "/api/plan/evaluate", &r, 422);
    let mut bad = eval_body(&load, 3, "2026-11-23T09:00:00Z");
    bad["drops"][0]["site_id"] = json!(9999);
    let r = app.post("/api/plan/evaluate", bad).await;
    expect("POST", "/api/plan/evaluate", &r, 422);
    let r = app.post("/api/plan/evaluate", json!({"truck_id": 3})).await;
    expect("POST", "/api/plan/evaluate", &r, 422);
}

#[tokio::test]
async fn suggest_is_idempotent() {
    let app = TestApp::authed().await;
    let r = app.call(Method::POST, "/api/loads/suggest", None).await;
    expect("POST", "/api/loads/suggest", &r, 200);
    let created = r.body["created"].as_array().unwrap();
    assert!(!created.is_empty());
    assert!(created.iter().all(|l| l["status"] == "planned" && l["truck_id"].is_null()));
    assert!(created.iter().all(|l| i(&l["gallons"]) <= 9000));
    let r = app.call(Method::POST, "/api/loads/suggest", None).await;
    expect("POST", "/api/loads/suggest", &r, 200);
    assert_eq!(r.body["created"].as_array().unwrap().len(), 0);
}

// ------------------------------------------------------------------ loads

#[tokio::test]
async fn loads_list_with_pagination() {
    let app = TestApp::authed().await;
    let r = app.get("/api/loads").await;
    expect("GET", "/api/loads", &r, 200);
    let all = i(&r.body["counts"]["all"]);
    assert!(all >= 8);
    assert_eq!(
        all,
        ["planned", "dispatched", "loaded", "delivered"].iter().map(|s| i(&r.body["counts"][s])).sum::<i64>()
    );
    let mut seen = Vec::new();
    let mut uri = "/api/loads?limit=3".to_string();
    loop {
        let p = app.get(&uri).await;
        expect("GET", "/api/loads", &p, 200);
        seen.extend(p.body["items"].as_array().unwrap().iter().map(|l| i(&l["id"])));
        match p.body["next_cursor"].as_str() {
            Some(c) => uri = format!("/api/loads?limit=3&cursor={c}"),
            None => break,
        }
    }
    assert_eq!(seen.len() as i64, all);
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len() as i64, all, "no duplicates across pages");
    let d = app.get("/api/loads?status=delivered").await;
    assert!(d.body["items"].as_array().unwrap().iter().all(|l| l["status"] == "delivered"));
    let r = app.get("/api/loads?status=lost&limit=500").await;
    expect("GET", "/api/loads", &r, 422);
    let r = app.get("/api/loads?cursor=zz").await;
    expect("GET", "/api/loads", &r, 422);
}

#[tokio::test]
async fn create_load_best_buy_and_explicit() {
    let app = TestApp::authed().await;
    let r = app.post("/api/loads", json!({"product_id": 1, "drops": [{"site_id": 2}]})).await;
    expect("POST", "/api/loads", &r, 201);
    assert!(r.headers.get(header::LOCATION).is_some());
    assert_eq!(r.body["status"], "planned");
    assert_eq!(r.body["version"], 1);
    let gal = i(&r.body["gallons"]);
    assert!(gal == 9000 || gal == 7200, "server split of target drop: {gal}");
    let bb = app.get(&format!("/api/best-buy?product_id=1&site_id=2&gallons={gal}")).await;
    assert_eq!(r.body["terminal"]["id"], bb.body["options"][0]["terminal"]["id"], "uses rank 1");

    let r = app
        .post(
            "/api/loads",
            json!({"product_id": 1, "terminal_id": 1, "supplier_id": 1,
                   "drops": [{"site_id": 3, "compartments": [{"position": 1, "gallons": 1800}]}]}),
        )
        .await;
    expect("POST", "/api/loads", &r, 201);
    assert_eq!(r.body["gallons"], 1800);

    let r = app.post("/api/loads", json!({"product_id": 1, "drops": [{"site_id": 9999}]})).await;
    expect("POST", "/api/loads", &r, 422);
    assert!(r.body["errors"]["drops[0].site_id"].is_array());
    let r = app.post("/api/loads", json!({"product_id": 1, "terminal_id": 1, "drops": [{"site_id": 2}]})).await;
    expect("POST", "/api/loads", &r, 422);
    let r = app.post("/api/loads", json!({"product_id": 1, "drops": []})).await;
    expect("POST", "/api/loads", &r, 422);
    let r = app.post("/api/loads", json!({"product_id": "x"})).await;
    expect("POST", "/api/loads", &r, 422);
}

#[tokio::test]
async fn get_load_detail() {
    let app = TestApp::authed().await;
    let r = app.get("/api/loads/1").await;
    expect("GET", "/api/loads/{loadId}", &r, 200);
    let c = &r.body["cost"];
    assert_eq!(i(&c["total_cents"]), i(&c["rack_cents"]) + i(&c["freight_cents"]) + i(&c["tax_cents"]));
    assert_eq!(r.body["load"]["status"], "delivered");
    assert_eq!(r.body["events"].as_array().unwrap().len(), 4);
    assert!(r.body["evaluation"].is_null());
    // an assigned planned load carries a fresh evaluation
    let b = app.get("/api/dispatch/board").await;
    let placed = b.body["lanes"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|l| l["loads"].as_array().unwrap().clone())
        .find(|l| l["status"] == "planned")
        .expect("placed planned load");
    let r = app.get(&format!("/api/loads/{}", placed["id"])).await;
    expect("GET", "/api/loads/{loadId}", &r, 200);
    assert!(r.body["evaluation"]["overall"].is_string());
    let r = app.get("/api/loads/424242").await;
    expect("GET", "/api/loads/{loadId}", &r, 404);
}

#[tokio::test]
async fn patch_place_move_unassign_and_conflicts() {
    let app = TestApp::authed().await;
    let load = tray_load(&app).await;
    let id = i(&load["id"]);
    let uri = format!("/api/loads/{id}");
    let r = app.patch(&uri, json!({"version": 1, "truck_id": 3, "start_at": "2026-11-23T09:00:00Z"})).await;
    expect("PATCH", "/api/loads/{loadId}", &r, 200);
    assert_eq!(r.body["version"], 2);
    assert_eq!(r.body["truck_id"], 3);
    assert!(r.body["check_status"].is_string());
    assert!(r.body["end_at"].is_string());
    // stale version
    let r = app.patch(&uri, json!({"version": 1, "truck_id": 3, "start_at": "2026-11-23T10:00:00Z"})).await;
    expect("PATCH", "/api/loads/{loadId}", &r, 409);
    assert!(r.body["type"].as_str().unwrap().ends_with("stale-version"));
    // overlap with the loaded load on T-01
    let r = app.patch(&uri, json!({"version": 2, "truck_id": 1, "start_at": "2026-11-23T06:15:00Z"})).await;
    expect("PATCH", "/api/loads/{loadId}", &r, 409);
    assert!(r.body["type"].as_str().unwrap().ends_with("overlap"));
    // before now
    let r = app.patch(&uri, json!({"version": 2, "truck_id": 3, "start_at": "2026-11-23T05:00:00Z"})).await;
    expect("PATCH", "/api/loads/{loadId}", &r, 409);
    // half a placement
    let r = app.patch(&uri, json!({"version": 2, "truck_id": 3})).await;
    expect("PATCH", "/api/loads/{loadId}", &r, 422);
    // change the split, then unassign
    let site = load["drops"][0]["site"]["id"].clone();
    let r = app
        .patch(&uri, json!({"version": 2, "drops": [{"site_id": site, "compartments": [{"position": 1, "gallons": 1000}]}]}))
        .await;
    expect("PATCH", "/api/loads/{loadId}", &r, 200);
    assert_eq!(r.body["gallons"], 1000);
    let r = app.patch(&uri, json!({"version": 3, "truck_id": null, "start_at": null})).await;
    expect("PATCH", "/api/loads/{loadId}", &r, 200);
    assert!(r.body["truck_id"].is_null() && r.body["check_status"].is_null());
    let r = app.patch("/api/loads/424242", json!({"version": 1})).await;
    expect("PATCH", "/api/loads/{loadId}", &r, 404);
    // delivered loads cannot change
    let r = app.patch("/api/loads/1", json!({"version": 1, "truck_id": null, "start_at": null})).await;
    expect("PATCH", "/api/loads/{loadId}", &r, 409);
}

#[tokio::test]
async fn advance_through_delivery_updates_inventory() {
    let app = TestApp::authed().await;
    let b = app.get("/api/dispatch/board").await;
    let placed = b.body["lanes"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|l| l["loads"].as_array().unwrap().clone())
        .find(|l| l["status"] == "planned")
        .expect("placed planned load");
    let id = i(&placed["id"]);
    let uri = format!("/api/loads/{id}/advance");
    let v = i(&placed["version"]);
    let r = app.post(&uri, json!({"to": "loaded", "version": v})).await;
    expect("POST", "/api/loads/{loadId}/advance", &r, 409);
    assert!(r.body["detail"].as_str().unwrap().contains("before it is Dispatched"));
    let r = app.post(&uri, json!({"to": "dispatched", "version": v + 5})).await;
    expect("POST", "/api/loads/{loadId}/advance", &r, 409);
    let r = app.post(&uri, json!({"to": "dispatched", "version": v})).await;
    expect("POST", "/api/loads/{loadId}/advance", &r, 200);
    assert_eq!(r.body["load"]["status"], "dispatched");
    assert!(r.body["evaluation"].is_null());
    let r = app.post(&uri, json!({"to": "loaded", "version": v + 1})).await;
    expect("POST", "/api/loads/{loadId}/advance", &r, 200);
    let tank = i(&placed["drops"][0]["tank_id"]);
    let site = i(&placed["drops"][0]["site"]["id"]);
    let before = app.get(&format!("/api/sites/{site}/inventory")).await;
    let g0 = before.body["tanks"].as_array().unwrap().iter().find(|t| i(&t["tank_id"]) == tank).unwrap()["gallons"].clone();
    let r = app.post(&uri, json!({"to": "delivered", "version": v + 2})).await;
    expect("POST", "/api/loads/{loadId}/advance", &r, 200);
    assert_eq!(r.body["events"].as_array().unwrap().len(), 4);
    let after = app.get(&format!("/api/sites/{site}/inventory")).await;
    let g1 = after.body["tanks"].as_array().unwrap().iter().find(|t| i(&t["tank_id"]) == tank).unwrap()["gallons"].clone();
    assert!(i(&g1) > i(&g0), "delivery raised the tank: {g0} -> {g1}");
    let r = app.post(&uri, json!({"to": "delivered", "version": v + 3})).await;
    expect("POST", "/api/loads/{loadId}/advance", &r, 409);
    let r = app.post(&uri, json!({"to": "shipped", "version": 1})).await;
    expect("POST", "/api/loads/{loadId}/advance", &r, 422);
    let r = app.post("/api/loads/424242/advance", json!({"to": "dispatched", "version": 1})).await;
    expect("POST", "/api/loads/{loadId}/advance", &r, 404);
}

// ------------------------------------------------------------------ reference

#[tokio::test]
async fn reference_lists() {
    let app = TestApp::authed().await;
    let r = app.get("/api/products").await;
    expect("GET", "/api/products", &r, 200);
    assert_eq!(r.body.as_array().unwrap().len(), 3);
    let r = app.get("/api/sites").await;
    expect("GET", "/api/sites", &r, 200);
    assert_eq!(r.body.as_array().unwrap().len(), 24);
    let r = app.get("/api/terminals").await;
    expect("GET", "/api/terminals", &r, 200);
    assert_eq!(r.body.as_array().unwrap().len(), 5);
    assert!(r.body[0]["contracts"].as_array().unwrap().len() >= 3);
    let r = app.get("/api/trucks").await;
    expect("GET", "/api/trucks", &r, 200);
    assert_eq!(r.body.as_array().unwrap().len(), 6);
    assert_eq!(r.body[0]["capacity_gal"], 9000);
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
    let c = r.headers.get(header::SET_COOKIE).and_then(|v| v.to_str().ok()).unwrap_or("");
    assert!(c.starts_with("ullage_session=") && c.contains("Max-Age=4"), "{c}");
    let r = app.get("/api/auth/me").await;
    assert!(r.headers.get(header::SET_COOKIE).is_none(), "refreshed at most once per 5 minutes");
    sqlx::query("UPDATE sessions SET expires_at = now() - interval '1 second'")
        .execute(&app.pool)
        .await
        .unwrap();
    assert_eq!(app.get("/api/auth/me").await.status, StatusCode::UNAUTHORIZED);
}
