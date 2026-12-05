//! Engine (evaluate), examples and public endpoints: contract shape, caps, rate limit, busy.

mod common;

use axum::body::Body;
use axum::http::{header, Method, Request};
use common::{expect, TestApp};
use serde_json::{json, Value};

fn contract_example() -> Value {
    json!({
        "expressions": [
            {"id": "e1", "text": "a = 2", "slider": {"min": -5, "max": 5, "step": 0.1}},
            {"id": "e2", "text": "y = x^2 - a", "color": 1},
            {"id": "e3", "text": "y = sin(x", "color": 2}
        ],
        "viewport": {"xmin": -3, "xmax": 3, "ymin": -3, "ymax": 7},
        "width_px": 600,
        "height_px": 1000,
        "degrees": false
    })
}

/// A POST without an Origin header (third-party API use).
fn bare_post(uri: &str, body: &Value) -> Request<Body> {
    Request::builder()
        .method(Method::POST)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

#[tokio::test]
async fn evaluate_contract_example_without_origin_or_session() {
    let app = TestApp::new().await;
    let r = app.send(bare_post("/api/evaluate", &contract_example())).await;
    expect("POST", "/api/evaluate", &r, 200);
    let res = r.body["results"].as_array().unwrap();
    assert_eq!(res.len(), 3);
    assert_eq!(res[0]["slider"]["name"], "a");
    assert_eq!(res[1]["latex"], "y=x^{2}-a");
    assert!(res[1]["pois"].as_array().unwrap().iter().any(|p| p["kind"] == "root" && p["explain"]["method"] == "brent"));
    assert_eq!(res[2]["error"]["fix"]["replacement"], ")");
    assert!(r.body["description"].as_str().unwrap().contains("Parabola"));
    assert_eq!(r.body["truncated"], false);
}

#[tokio::test]
async fn evaluate_every_form_and_regression() {
    let app = TestApp::authed().await;
    let ex = app.get("/api/examples").await;
    for e in ex.body.as_array().unwrap() {
        let st = &e["state"];
        let req = json!({"expressions": st["expressions"], "viewport": st["viewport"], "width_px": 400, "height_px": 250});
        let r = app.post("/api/evaluate", req).await;
        expect("POST", "/api/evaluate", &r, 200);
        assert!(r.body["results"].as_array().unwrap().iter().all(|x| x["error"].is_null()), "{}", e["key"]);
    }
    let tea = ex.body.as_array().unwrap().iter().find(|e| e["key"] == "cooling-tea").unwrap();
    let req = json!({"expressions": tea["state"]["expressions"], "viewport": tea["state"]["viewport"], "width_px": 400, "height_px": 250});
    let r = app.post("/api/evaluate", req).await;
    let reg = &r.body["results"][1]["regression"];
    assert_eq!(reg["explain"]["method"], "levenberg_marquardt");
    assert_eq!(reg["source_table_id"], "t1");
    assert!(reg["r2"].as_f64().unwrap() > 0.99);
}

#[tokio::test]
async fn evaluate_shape_errors_and_caps() {
    let app = TestApp::new().await;
    let mut bad = contract_example();
    bad["width_px"] = json!(8);
    expect("POST", "/api/evaluate", &app.send(bare_post("/api/evaluate", &bad)).await, 422);
    let many: Vec<Value> = (0..101).map(|i| json!({"id": format!("e{i}"), "text": "x"})).collect();
    let r = app.send(bare_post("/api/evaluate", &json!({"expressions": many, "viewport": {"xmin": -1, "xmax": 1, "ymin": -1, "ymax": 1}, "width_px": 100, "height_px": 100}))).await;
    expect("POST", "/api/evaluate", &r, 422);
    let long = json!({"expressions": [{"id": "a", "text": "x+".repeat(300)}], "viewport": {"xmin": -1, "xmax": 1, "ymin": -1, "ymax": 1}, "width_px": 100, "height_px": 100});
    let r = app.send(bare_post("/api/evaluate", &long)).await;
    expect("POST", "/api/evaluate", &r, 422);
    assert!(r.body["errors"]["expressions[0].text"].is_array());
    let mut vp = contract_example();
    vp["viewport"]["ymax"] = json!(-10);
    expect("POST", "/api/evaluate", &app.send(bare_post("/api/evaluate", &vp)).await, 422);
    let huge = json!({"expressions": [{"id": "a", "text": "x".repeat(1 << 20)}], "viewport": {"xmin": -1, "xmax": 1, "ymin": -1, "ymax": 1}, "width_px": 100, "height_px": 100});
    expect("POST", "/api/evaluate", &app.send(bare_post("/api/evaluate", &huge)).await, 413);
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/evaluate")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{"))
        .unwrap();
    expect("POST", "/api/evaluate", &app.send(req).await, 400);
}

#[tokio::test]
async fn evaluate_rate_limit_fails_closed_with_retry_after() {
    let app = TestApp::with_config(|c| {
        c.eval_burst = 2.0;
        c.eval_rate_per_sec = 0.01;
    })
    .await;
    for _ in 0..2 {
        expect("POST", "/api/evaluate", &app.send(bare_post("/api/evaluate", &contract_example())).await, 200);
    }
    let r = app.send(bare_post("/api/evaluate", &contract_example())).await;
    expect("POST", "/api/evaluate", &r, 429);
    assert!(r.headers.get(header::RETRY_AFTER).is_some());
    // a signed-in user has their own bucket
    let mut user = TestApp::with_config(|c| {
        c.eval_burst = 2.0;
        c.eval_rate_per_sec = 0.01;
    })
    .await;
    user.login().await;
    for _ in 0..2 {
        expect("POST", "/api/evaluate", &user.post("/api/evaluate", contract_example()).await, 200);
    }
    expect("POST", "/api/evaluate", &user.post("/api/evaluate", contract_example()).await, 429);
}

#[tokio::test]
async fn evaluate_busy_engine_answers_503() {
    let app = TestApp::with_config(|c| c.engine_slots = 0).await;
    let r = app.send(bare_post("/api/evaluate", &contract_example())).await;
    expect("POST", "/api/evaluate", &r, 503);
    assert_eq!(r.headers.get(header::RETRY_AFTER).unwrap(), "1");
}

#[tokio::test]
async fn examples_and_thumbnails() {
    let app = TestApp::new().await;
    let r = app.get("/api/examples").await;
    expect("GET", "/api/examples", &r, 200);
    let list = r.body.as_array().unwrap();
    assert_eq!(list.len(), 5);
    let tea = list.iter().find(|e| e["key"] == "cooling-tea").unwrap();
    assert_eq!(tea["sample"], true);
    assert!(tea["title"].as_str().unwrap().contains("sample"));
    for e in list {
        let t = app.get(e["thumbnail_url"].as_str().unwrap()).await;
        expect("GET", "/api/examples/{key}/thumbnail.svg", &t, 200);
        assert_eq!(t.headers.get(header::CACHE_CONTROL).unwrap(), "public, max-age=86400");
        assert!(t.headers.get(header::CONTENT_TYPE).unwrap().to_str().unwrap().starts_with("image/svg+xml"));
    }
    let dark = app.get("/api/examples/polar-rose/thumbnail.svg?theme=dark").await;
    expect("GET", "/api/examples/{key}/thumbnail.svg", &dark, 200);
    assert!(dark.body.as_str().unwrap().contains("#7ea1ff"));
    expect("GET", "/api/examples/{key}/thumbnail.svg", &app.get("/api/examples/nope/thumbnail.svg").await, 404);
}

async fn slug_of(app: &TestApp, title: &str) -> Option<String> {
    sqlx::query_scalar("SELECT share_slug FROM graphs WHERE title = $1")
        .bind(title)
        .fetch_one(&app.pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn public_evaluate_enforces_the_link_profile() {
    let app = TestApp::new().await;
    let slug = slug_of(&app, "Find the intersections").await.expect("seeded as public");
    let url = format!("/api/public/graphs/{slug}/evaluate");
    let shared = app.get(&format!("/api/public/graphs/{slug}")).await;
    assert_eq!(shared.body["profile"], json!({"mode": "explore", "disabled": ["points_of_interest", "regressions"]}));
    let st = &shared.body["state"];
    let mut exprs = st["expressions"].as_array().unwrap().clone();
    // a viewer's own rows (explore mode): a regression over a table, and a line
    exprs.push(json!({"id": "v0", "text": "", "table": {"columns": [{"name": "x1", "values": [1, 2, 3]}, {"name": "y1", "values": [2, 4, 7]}]}}));
    exprs.push(json!({"id": "v1", "text": "y1 ~ m x1 + b"}));
    let req = json!({"expressions": exprs, "viewport": st["viewport"], "width_px": 800, "height_px": 640});
    let r = app.send(bare_post(&url, &req)).await;
    expect("POST", "/api/public/graphs/{slug}/evaluate", &r, 200);
    let res = r.body["results"].as_array().unwrap();
    assert!(res.iter().all(|x| x["pois"].as_array().unwrap().is_empty()), "POIs stripped");
    let reg = res.iter().find(|x| x["id"] == "v1").unwrap();
    assert_eq!(reg["kind"], "error");
    assert_eq!(reg["error"]["code"], "disabled_feature");
    assert_eq!((reg["error"]["start"].as_u64(), reg["error"]["end"].as_u64()), (Some(0), Some(13)));
    assert_eq!(reg["error"]["message"], "Regressions are turned off for this link.");
    assert!(reg["polylines"].as_array().unwrap().is_empty() && reg.get("regression").is_none());
    assert!(res.iter().find(|x| x["id"] == "v0").unwrap()["error"].is_null(), "tables stay on");
    let d = r.body["description"].as_str().unwrap();
    assert!(!d.contains("vertex") && !d.contains("meets") && !d.contains("root"), "{d}");
    // the same rows on the open engine still get POIs and the fit
    let open = app.send(bare_post("/api/evaluate", &req)).await;
    assert!(open.body["results"].as_array().unwrap().iter().any(|x| !x["pois"].as_array().unwrap().is_empty()));
    // not shared / malformed slug: 404; shape errors: 422
    expect("POST", "/api/public/graphs/{slug}/evaluate", &app.send(bare_post("/api/public/graphs/AAAAAAAAAAAAAAAA/evaluate", &req)).await, 404);
    expect("POST", "/api/public/graphs/{slug}/evaluate", &app.send(bare_post("/api/public/graphs/nope/evaluate", &req)).await, 404);
    let mut bad = req.clone();
    bad["width_px"] = json!(8);
    expect("POST", "/api/public/graphs/{slug}/evaluate", &app.send(bare_post(&url, &bad)).await, 422);
    // a public graph with the default profile evaluates like the open engine
    let rose = slug_of(&app, "Polar roses").await.unwrap();
    let ex = json!({"expressions": [{"id": "a", "text": "y = x^2 - 1"}], "viewport": {"xmin": -2, "xmax": 2, "ymin": -2, "ymax": 2}, "width_px": 400, "height_px": 400});
    let r = app.send(bare_post(&format!("/api/public/graphs/{rose}/evaluate"), &ex)).await;
    expect("POST", "/api/public/graphs/{slug}/evaluate", &r, 200);
    assert!(!r.body["results"][0]["pois"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn public_evaluate_shares_the_rate_limit_and_engine_slots() {
    let app = TestApp::with_config(|c| {
        c.eval_burst = 1.0;
        c.eval_rate_per_sec = 0.01;
    })
    .await;
    let slug = slug_of(&app, "Polar roses").await.unwrap();
    let url = format!("/api/public/graphs/{slug}/evaluate");
    expect("POST", "/api/public/graphs/{slug}/evaluate", &app.send(bare_post(&url, &contract_example())).await, 200);
    let r = app.send(bare_post(&url, &contract_example())).await;
    expect("POST", "/api/public/graphs/{slug}/evaluate", &r, 429);
    assert!(r.headers.get(header::RETRY_AFTER).is_some());
    expect("POST", "/api/evaluate", &app.send(bare_post("/api/evaluate", &contract_example())).await, 429);
    let busy = TestApp::with_config(|c| c.engine_slots = 0).await;
    let r = busy.send(bare_post(&url, &contract_example())).await;
    expect("POST", "/api/public/graphs/{slug}/evaluate", &r, 503);
}
