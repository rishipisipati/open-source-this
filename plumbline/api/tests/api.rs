//! Integration tests against a real Postgres (one fresh database per test via #[sqlx::test]).
//! Every endpoint has a happy path and at least one error path.

use std::net::SocketAddr;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use plumbline_api::config::Config;
use plumbline_api::{router, seed, AppState, MIGRATOR};
use serde_json::{json, Value};
use sqlx::PgPool;
use tower::ServiceExt;

const ORIGIN: &str = "http://localhost:8080";
const PASSWORD: &str = "plumbline-demo-2026";

struct Resp {
    status: StatusCode,
    headers: axum::http::HeaderMap,
    body: Value,
}

impl Resp {
    fn code(&self) -> &str {
        self.body["code"].as_str().unwrap_or("")
    }
    fn set_cookie(&self, name: &str) -> Option<String> {
        self.headers
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .find(|v| v.starts_with(&format!("{name}=")))
            .map(String::from)
    }
}

struct Client {
    app: Router,
    staff: String,
    attempt: String,
    ip: [u8; 4],
    origin: Option<String>,
}

impl Client {
    async fn send(&self, method: &str, uri: &str, body: Option<Value>) -> Resp {
        let mut b = Request::builder().method(method).uri(uri);
        let mut cookies = Vec::new();
        if !self.staff.is_empty() {
            cookies.push(format!("pl_session={}", self.staff));
        }
        if !self.attempt.is_empty() {
            cookies.push(format!("pl_attempt={}", self.attempt));
        }
        if !cookies.is_empty() {
            b = b.header(header::COOKIE, cookies.join("; "));
        }
        if let Some(o) = &self.origin {
            b = b.header(header::ORIGIN, o);
        }
        let body = match body {
            Some(v) => {
                b = b.header(header::CONTENT_TYPE, "application/json");
                Body::from(v.to_string())
            }
            None => Body::empty(),
        };
        let mut req = b.body(body).expect("request");
        req.extensions_mut().insert(ConnectInfo(SocketAddr::from((self.ip, 40000))));
        let res = self.app.clone().oneshot(req).await.expect("response");
        let status = res.status();
        let headers = res.headers().clone();
        let bytes = res.into_body().collect().await.expect("body").to_bytes();
        let body = if bytes.is_empty() { Value::Null } else { serde_json::from_slice(&bytes).unwrap_or(Value::String(String::from_utf8_lossy(&bytes).into())) };
        if status.is_client_error() || status.is_server_error() {
            assert!(
                headers.get(header::CONTENT_TYPE).is_some_and(|c| c == "application/problem+json") || status == StatusCode::METHOD_NOT_ALLOWED,
                "{method} {uri}: error without problem+json: {status} {body}"
            );
            if status != StatusCode::METHOD_NOT_ALLOWED {
                assert_eq!(body["status"].as_u64(), Some(u64::from(status.as_u16())), "{body}");
                assert!(body["type"].is_string() && body["title"].is_string() && body["code"].is_string(), "{body}");
            }
        }
        Resp { status, headers, body }
    }
    async fn get(&self, uri: &str) -> Resp {
        self.send("GET", uri, None).await
    }
    async fn post(&self, uri: &str, body: Value) -> Resp {
        self.send("POST", uri, Some(body)).await
    }
    async fn patch(&self, uri: &str, body: Value) -> Resp {
        self.send("PATCH", uri, Some(body)).await
    }
    async fn put(&self, uri: &str, body: Value) -> Resp {
        self.send("PUT", uri, Some(body)).await
    }
    async fn delete(&self, uri: &str) -> Resp {
        self.send("DELETE", uri, None).await
    }
}

fn cookie_value(set_cookie: &str) -> String {
    set_cookie.split(';').next().and_then(|kv| kv.split_once('=')).map(|(_, v)| v.to_string()).unwrap_or_default()
}

async fn setup(pool: PgPool) -> (Client, AppState) {
    let st = AppState::new(pool, Config::for_tests());
    seed::bootstrap(&st).await.expect("seed");
    let app = router(st.clone());
    let mut c = Client { app, staff: String::new(), attempt: String::new(), ip: [10, 0, 0, 1], origin: Some(ORIGIN.into()) };
    let r = c.post("/api/auth/login", json!({"email": "admin@plumbline.dev", "password": PASSWORD})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    c.staff = cookie_value(&r.set_cookie("pl_session").expect("session cookie"));
    (c, st)
}

fn anon(c: &Client) -> Client {
    Client { app: c.app.clone(), staff: String::new(), attempt: String::new(), ip: c.ip, origin: Some(ORIGIN.into()) }
}

// ------------------------------------------------------------------------------------------------

#[sqlx::test(migrator = "MIGRATOR")]
async fn ops_auth_and_security(pool: PgPool) {
    let (c, st) = setup(pool.clone()).await;
    let a = anon(&c);

    // health
    let r = a.get("/api/health").await;
    assert_eq!((r.status, r.body["status"].as_str()), (StatusCode::OK, Some("ok")));

    // seed is idempotent
    seed::bootstrap(&st).await.expect("second seed");
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM items").fetch_one(&pool).await.expect("count");
    assert_eq!(n, 240);

    // login: cookie attributes, bad credentials, malformed, bad origin
    let r = a.post("/api/auth/login", json!({"email": "ADMIN@plumbline.dev", "password": PASSWORD})).await;
    assert_eq!(r.status, StatusCode::OK);
    let sc = r.set_cookie("pl_session").expect("cookie");
    assert!(sc.contains("HttpOnly") && sc.contains("SameSite=Lax") && sc.contains("Path=/api"), "{sc}");
    assert_eq!(r.body["program_name"], "Certified Cloud Operations Associate");
    let r = a.post("/api/auth/login", json!({"email": "admin@plumbline.dev", "password": "wrong-password"})).await;
    assert_eq!((r.status, r.code()), (StatusCode::UNAUTHORIZED, "bad-credentials"));
    let r = a.post("/api/auth/login", json!({"email": "nobody@plumbline.dev", "password": "wrong-password"})).await;
    assert_eq!((r.status, r.code()), (StatusCode::UNAUTHORIZED, "bad-credentials"));
    let r = a.post("/api/auth/login", json!({"email": "admin@plumbline.dev"})).await;
    assert_eq!((r.status, r.code()), (StatusCode::BAD_REQUEST, "bad-request"));
    let mut bad_origin = anon(&c);
    bad_origin.origin = Some("https://evil.example".into());
    let r = bad_origin.post("/api/auth/login", json!({"email": "admin@plumbline.dev", "password": PASSWORD})).await;
    assert_eq!((r.status, r.code()), (StatusCode::FORBIDDEN, "bad-origin"));
    bad_origin.origin = None;
    let r = bad_origin.post("/api/auth/login", json!({"email": "admin@plumbline.dev", "password": PASSWORD})).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);

    // login rate limit: 5 failures per email in 60 s -> 429 with Retry-After (even with the right password)
    let mut other_ip = anon(&c);
    other_ip.ip = [10, 0, 0, 77];
    for _ in 0..4 {
        let r = other_ip.post("/api/auth/login", json!({"email": "admin@plumbline.dev", "password": "nope-nope-nope"})).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    }
    let r = other_ip.post("/api/auth/login", json!({"email": "admin@plumbline.dev", "password": PASSWORD})).await;
    assert_eq!((r.status, r.code()), (StatusCode::TOO_MANY_REQUESTS, "rate-limited"));
    assert!(r.headers.get(header::RETRY_AFTER).is_some());

    // me
    let r = c.get("/api/auth/me").await;
    assert_eq!((r.status, r.body["user"]["email"].as_str()), (StatusCode::OK, Some("admin@plumbline.dev")));
    let r = a.get("/api/auth/me").await;
    assert_eq!((r.status, r.code()), (StatusCode::UNAUTHORIZED, "unauthenticated"));

    // sliding session: an old last_seen_at is extended and the cookie re-issued
    sqlx::query("UPDATE sessions SET last_seen_at = now() - interval '2 hours'").execute(&pool).await.expect("age session");
    let r = c.get("/api/auth/me").await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.set_cookie("pl_session").is_some_and(|s| s.contains("Max-Age=")), "sliding cookie re-issued");

    // blueprint
    let r = c.get("/api/blueprint").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["domains"].as_array().map(Vec::len), Some(5));
    let w: f64 = r.body["domains"].as_array().expect("domains").iter().map(|d| d["weight"].as_f64().unwrap_or(0.0)).sum();
    assert!((w - 1.0).abs() < 1e-9);
    assert_eq!(a.get("/api/blueprint").await.status, StatusCode::UNAUTHORIZED);

    // unknown route -> problem 404
    let r = c.get("/api/nope").await;
    assert_eq!((r.status, r.code()), (StatusCode::NOT_FOUND, "not-found"));

    // logout
    let r = a.post("/api/auth/logout", json!({})).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    let r = c.send("POST", "/api/auth/logout", None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert!(r.set_cookie("pl_session").is_some_and(|s| s.contains("Max-Age=0")));
    assert_eq!(c.get("/api/auth/me").await.status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn items_endpoints(pool: PgPool) {
    let (c, _) = setup(pool).await;

    // list + filters + paging + sort
    let r = c.get("/api/items?limit=500").await;
    assert_eq!((r.status, r.body["total"].as_i64()), (StatusCode::OK, Some(240)));
    let r = c.get("/api/items?status=approved&hide_over_exposed=true&sort=-r_pb&limit=10").await;
    assert_eq!(r.status, StatusCode::OK);
    let items = r.body["items"].as_array().expect("items").clone();
    assert_eq!(items.len(), 10);
    assert!(items.iter().all(|i| i["status"] == "approved" && i["over_exposed"] == false));
    let rs: Vec<f64> = items.iter().map(|i| i["r_pb"].as_f64().unwrap_or(0.0)).collect();
    assert!(rs.windows(2).all(|w| w[0] >= w[1]), "sorted by -r_pb");
    let r = c.get("/api/items?q=pl-0002").await;
    assert_eq!((r.body["total"].as_i64(), r.body["items"][0]["code"].as_str()), (Some(1), Some("PL-0002")));
    let r = c.get("/api/items?q=bastion").await;
    assert!(r.body["total"].as_i64().unwrap_or(0) >= 1);
    let r = c.get("/api/items?q=100%25_").await;
    assert_eq!(r.body["total"].as_i64(), Some(0), "LIKE wildcards are escaped");
    let r = c.get("/api/items?offset=1000").await;
    assert_eq!((r.body["items"].as_array().map(Vec::len), r.body["total"].as_i64()), (Some(0), Some(240)));
    assert_eq!(c.get("/api/items?limit=0").await.status, StatusCode::BAD_REQUEST);
    assert_eq!(c.get("/api/items?sort=stem").await.status, StatusCode::BAD_REQUEST);
    assert_eq!(c.get("/api/items?status=nope").await.status, StatusCode::BAD_REQUEST);
    assert_eq!(anon(&c).get("/api/items").await.status, StatusCode::UNAUTHORIZED);

    // create
    let new_item = json!({
        "domain_id": 3, "level": "application",
        "stem": "A deployment role needs to rotate one key only. Which grant is least privilege?",
        "options": [{"label": "A", "text": "Rotate on that key only"}, {"label": "B", "text": "Key admin on all keys"},
                    {"label": "C", "text": "Account administrator"}, {"label": "D", "text": "No access"}],
        "key": "A", "rationale": "Scope to one key.", "enemy_ids": [1]
    });
    let r = c.post("/api/items", new_item.clone()).await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.body);
    assert_eq!((r.body["status"].as_str(), r.body["version"].as_i64()), (Some("draft"), Some(1)));
    assert_eq!(r.body["enemy_ids"], json!([1]));
    assert_eq!(r.body["stats_estimated"], true);
    let id = r.body["id"].as_i64().expect("id");
    let mut bad = new_item.clone();
    bad["options"] = json!([{"label": "A", "text": "x"}]);
    bad["domain_id"] = json!(999);
    let r = c.post("/api/items", bad).await;
    assert_eq!((r.status, r.code()), (StatusCode::UNPROCESSABLE_ENTITY, "validation"));
    assert!(r.body["errors"].as_array().is_some_and(|e| e.len() >= 2));
    let r = c.post("/api/items", json!({"stem": 5})).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);

    // get
    let r = c.get(&format!("/api/items/{id}")).await;
    assert_eq!((r.status, r.body["key"].as_str()), (StatusCode::OK, Some("A")));
    assert_eq!(r.body["options"].as_array().map(Vec::len), Some(4));
    assert_eq!(c.get("/api/items/99999").await.status, StatusCode::NOT_FOUND);
    assert_eq!(c.get("/api/items/abc").await.status, StatusCode::BAD_REQUEST);
    // enemy relation is symmetric
    assert!(c.get("/api/items/1").await.body["enemy_ids"].as_array().is_some_and(|e| e.contains(&json!(id))));

    // patch
    let r = c.patch(&format!("/api/items/{id}"), json!({"version": 1, "stem": "A deploy role must rotate a single key. Which grant is least privilege?", "enemy_ids": []})).await;
    assert_eq!((r.status, r.body["version"].as_i64()), (StatusCode::OK, Some(2)), "{}", r.body);
    assert_eq!(r.body["enemy_ids"], json!([]));
    let r = c.patch(&format!("/api/items/{id}"), json!({"version": 1, "rationale": "stale"})).await;
    assert_eq!((r.status, r.code()), (StatusCode::CONFLICT, "version-conflict"));
    let r = c.patch(&format!("/api/items/{id}"), json!({"version": 2, "enemy_ids": [id]})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(c.patch("/api/items/99999", json!({"version": 1})).await.status, StatusCode::NOT_FOUND);
    // approved items are content-locked
    let approved = c.get("/api/items/1").await.body;
    let r = c.patch("/api/items/1", json!({"version": approved["version"], "stem": "changed"})).await;
    assert_eq!((r.status, r.code()), (StatusCode::CONFLICT, "item-locked"));

    // transitions
    let r = c.post(&format!("/api/items/{id}/transitions"), json!({"to": "in_review", "comment": "Ready", "version": 2})).await;
    assert_eq!((r.status, r.body["status"].as_str()), (StatusCode::OK, Some("in_review")));
    assert_eq!(r.body["history"][0]["actor_name"], "Avery Admin");
    let r = c.post(&format!("/api/items/{id}/transitions"), json!({"to": "in_review", "comment": "again", "version": 3})).await;
    assert_eq!((r.status, r.code()), (StatusCode::CONFLICT, "invalid-transition"));
    let r = c.post(&format!("/api/items/{id}/transitions"), json!({"to": "approved", "comment": "  ", "version": 3})).await;
    assert_eq!((r.status, r.code()), (StatusCode::UNPROCESSABLE_ENTITY, "validation"));
    assert_eq!(r.body["errors"][0]["field"], "comment");
    let r = c.post("/api/items/99999/transitions", json!({"to": "approved", "comment": "x", "version": 1})).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    // "Send to review" from Results: approved -> in_review
    let r = c.post("/api/items/1/transitions", json!({"to": "in_review", "comment": "Possible miskey.", "version": approved["version"]})).await;
    assert_eq!(r.status, StatusCode::OK);

    // stats
    let r = c.get("/api/items/1/stats").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["n"].as_i64(), Some(800));
    assert_eq!(r.body["over_exposed"], true);
    assert_eq!(r.body["by_form"].as_array().map(Vec::len), Some(2));
    assert!(r.body["p"]["trace"]["steps"][0].as_str().is_some_and(|s| s.contains("400 *")));
    let r = c.get(&format!("/api/items/{id}/stats")).await;
    assert_eq!((r.status, r.body["p"]["estimated"].as_bool()), (StatusCode::OK, Some(true)));
    assert_eq!(c.get("/api/items/99999/stats").await.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn forms_endpoints(pool: PgPool) {
    let (c, _) = setup(pool).await;

    // list
    let r = c.get("/api/forms").await;
    assert_eq!((r.status, r.body.as_array().map(Vec::len)), (StatusCode::OK, Some(3)));
    let r = c.get("/api/forms?status=published").await;
    assert_eq!(r.body.as_array().map(Vec::len), Some(2));
    assert_eq!(c.get("/api/forms?status=bogus").await.status, StatusCode::BAD_REQUEST);

    // create
    let r = c.post("/api/forms", json!({"name": "Form D"})).await;
    assert_eq!(r.status, StatusCode::CREATED);
    assert_eq!((r.body["length"].as_i64(), r.body["cut_score"].as_i64(), r.body["status"].as_str()), (Some(60), Some(42), Some("draft")));
    let fid = r.body["id"].as_i64().expect("id");
    let r = c.post("/api/forms", json!({"name": "form d"})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "duplicate name");
    let r = c.post("/api/forms", json!({"name": "Short", "length": 10, "cut_score": 11})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);

    // get
    let r = c.get("/api/forms/1").await;
    assert_eq!((r.status, r.body["items"].as_array().map(Vec::len)), (StatusCode::OK, Some(60)));
    assert_eq!(c.get("/api/forms/9999").await.status, StatusCode::NOT_FOUND);

    // evaluate (unsaved draft)
    let draft = c.get("/api/forms/3").await.body;
    let ids: Vec<i64> = draft["items"].as_array().expect("items").iter().filter_map(|i| i["item"]["id"].as_i64()).collect();
    let r = c.post("/api/forms/evaluate", json!({"length": 60, "cut_score": 42, "item_ids": ids})).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["publishable"], false);
    let codes: Vec<&str> = r.body["violations"].as_array().expect("v").iter().filter_map(|v| v["code"].as_str()).collect();
    assert!(codes.contains(&"enemy_pair") && codes.contains(&"not_approved") && codes.contains(&"length_mismatch"), "{codes:?}");
    assert_eq!(r.body["difficulty"]["bins"].as_array().map(Vec::len), Some(10));
    assert!(r.body["projected_kr20"]["trace"]["formula"].is_string());
    let r = c.post("/api/forms/evaluate", json!({"length": 60, "cut_score": 42, "item_ids": [1, 1, 999999]})).await;
    let codes: Vec<&str> = r.body["violations"].as_array().expect("v").iter().filter_map(|v| v["code"].as_str()).collect();
    assert!(codes.contains(&"duplicate_item") && codes.contains(&"unknown_item"));
    assert_eq!(c.post("/api/forms/evaluate", json!({"length": 0, "cut_score": 0, "item_ids": []})).await.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(c.post("/api/forms/evaluate", json!({"length": 60})).await.status, StatusCode::BAD_REQUEST);

    // assemble: deterministic, fills to length, reasons
    let r1 = c.post("/api/forms/assemble", json!({"length": 60, "item_ids": []})).await;
    let r2 = c.post("/api/forms/assemble", json!({"length": 60, "item_ids": []})).await;
    assert_eq!(r1.status, StatusCode::OK);
    assert_eq!(r1.body, r2.body, "same input, same output");
    let picked: Vec<i64> = r1.body["item_ids"].as_array().expect("ids").iter().filter_map(Value::as_i64).collect();
    assert!(r1.body["picks"][0]["reason"].as_str().is_some_and(|s| s.contains("r_pb")));
    assert_eq!(c.post("/api/forms/assemble", json!({"length": 301, "item_ids": []})).await.status, StatusCode::UNPROCESSABLE_ENTITY);
    let unfilled = r1.body["unfilled"].as_array().map_or(0, Vec::len);
    let r = c.post("/api/forms/evaluate", json!({"length": 60, "cut_score": 42, "item_ids": picked})).await;
    assert_eq!(r.body["publishable"].as_bool(), Some(unfilled == 0), "{}", r.body["violations"]);

    // patch (autosave)
    let r0 = c.patch(&format!("/api/forms/{fid}"), json!({"version": 1, "item_ids": picked, "cut_score": 40})).await;
    assert_eq!((r0.status, r0.body["version"].as_i64(), r0.body["item_count"].as_i64()), (StatusCode::OK, Some(2), Some(picked.len() as i64)));
    let r = c.patch(&format!("/api/forms/{fid}"), json!({"version": 1, "name": "x"})).await;
    assert_eq!((r.status, r.code()), (StatusCode::CONFLICT, "version-conflict"));
    let r = c.patch(&format!("/api/forms/{fid}"), json!({"version": 2, "item_ids": [1, 1]})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(c.patch("/api/forms/9999", json!({"version": 1})).await.status, StatusCode::NOT_FOUND);
    let r = c.patch("/api/forms/1", json!({"version": 4, "name": "renamed"})).await;
    assert_eq!((r.status, r.code()), (StatusCode::CONFLICT, "form-published"));

    // publish
    let r = c.post("/api/forms/3/publish", json!({"version": draft["version"]})).await;
    assert_eq!((r.status, r.code()), (StatusCode::UNPROCESSABLE_ENTITY, "publish-blocked"));
    assert!(r.body["violations"].as_array().is_some_and(|v| v.iter().all(|x| x["severity"] == "blocking")));
    let r = c.post(&format!("/api/forms/{fid}/publish"), json!({"version": 1})).await;
    assert_eq!((r.status, r.code()), (StatusCode::CONFLICT, "version-conflict"));
    assert_eq!(c.post("/api/forms/9999/publish", json!({"version": 1})).await.status, StatusCode::NOT_FOUND);
    let r = c.post(&format!("/api/forms/{fid}/publish"), json!({"version": 2})).await;
    if unfilled == 0 {
        assert_eq!((r.status, r.body["status"].as_str()), (StatusCode::OK, Some("published")), "{}", r.body);
        assert!(r.body["published_at"].is_string());
        let r = c.post(&format!("/api/forms/{fid}/publish"), json!({"version": 3})).await;
        assert_eq!((r.status, r.code()), (StatusCode::CONFLICT, "form-published"));
    }

    // results
    let r = c.get("/api/forms/1/results").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["kpis"]["n"]["value"].as_f64(), Some(400.0));
    assert_eq!(r.body["histogram"].as_array().map(Vec::len), Some(61));
    assert_eq!(r.body["items"].as_array().map(Vec::len), Some(60));
    let kr = r.body["kpis"]["kr20"]["value"].as_f64().unwrap_or(0.0);
    assert!(kr > 0.7 && kr < 1.0, "kr20 {kr}");
    assert!(r.body["items"].as_array().expect("items").iter().any(|i| i["flags"].as_array().is_some_and(|f| f.contains(&json!("possible_miskey")))));
    // 4-dp rounding at the edge
    let mean = r.body["kpis"]["mean"]["value"].as_f64().unwrap_or(0.0);
    assert!(((mean * 1e4).round() - mean * 1e4).abs() < 1e-6);
    let sittings = c.get("/api/sittings?when=past").await.body;
    let sep = sittings.as_array().expect("past").iter().find(|s| s["form_id"] == 1).and_then(|s| s["id"].as_i64()).expect("sep");
    let r = c.get(&format!("/api/forms/1/results?sitting_id={sep}")).await;
    assert_eq!((r.status, r.body["sitting_id"].as_i64()), (StatusCode::OK, Some(sep)));
    assert_eq!(c.get("/api/forms/1/results?sitting_id=9999").await.status, StatusCode::NOT_FOUND);
    assert_eq!(c.get("/api/forms/3/results").await.code(), "form-not-published");
    assert_eq!(c.get("/api/forms/9999/results").await.status, StatusCode::NOT_FOUND);
    assert_eq!(c.get("/api/forms/1/results?sitting_id=x").await.status, StatusCode::BAD_REQUEST);

    // result item detail
    let item_id = r.body["items"][0]["item_id"].as_i64().unwrap_or(0);
    let r = c.get(&format!("/api/forms/1/results/items/{item_id}")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["distractors"].as_array().map(Vec::len), Some(4));
    assert_eq!(r.body["upper_n"].as_i64(), Some(108));
    assert!(r.body["key"].is_string() && r.body["stem"].is_string());
    assert_eq!(c.get("/api/forms/1/results/items/99999").await.status, StatusCode::NOT_FOUND);
    assert_eq!(c.get(&format!("/api/forms/3/results/items/{item_id}")).await.status, StatusCode::CONFLICT);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn sittings_endpoints(pool: PgPool) {
    let (c, _) = setup(pool.clone()).await;

    // list
    let up = c.get("/api/sittings").await;
    assert_eq!((up.status, up.body.as_array().map(Vec::len)), (StatusCode::OK, Some(1)));
    assert_eq!(up.body[0]["seats_used"].as_i64(), Some(12));
    let past = c.get("/api/sittings?when=past").await;
    assert_eq!(past.body.as_array().map(Vec::len), Some(2));
    assert_eq!(past.body[0]["submitted_count"].as_i64(), Some(400));
    assert_eq!(c.get("/api/sittings?when=later").await.status, StatusCode::BAD_REQUEST);
    let dec = up.body[0]["id"].as_i64().expect("id");

    // get
    let r = c.get(&format!("/api/sittings/{dec}")).await;
    assert_eq!((r.status, r.body["candidates"].as_array().map(Vec::len)), (StatusCode::OK, Some(12)));
    assert!(r.body["candidates"].as_array().expect("c").iter().any(|c| c["accommodation"].as_f64() == Some(1.5)));
    assert!(r.body["candidates"].as_array().expect("c").iter().any(|c| c["access_code"] == "PLX-DEMO-0001"));
    assert_eq!(c.get("/api/sittings/9999").await.status, StatusCode::NOT_FOUND);

    // create
    let body = json!({"name": "January window", "form_id": 2, "opens_at": "2027-01-10T08:00:00Z", "closes_at": "2027-01-12T20:00:00Z", "capacity": 2, "duration_minutes": 45});
    let r = c.post("/api/sittings", body.clone()).await;
    assert_eq!((r.status, r.body["form_name"].as_str()), (StatusCode::CREATED, Some("Form B")));
    let jan = r.body["id"].as_i64().expect("id");
    let mut bad = body.clone();
    bad["form_id"] = json!(3);
    bad["closes_at"] = json!("2027-01-01T00:00:00Z");
    let r = c.post("/api/sittings", bad).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(r.body["errors"].as_array().map(Vec::len), Some(2));
    assert_eq!(c.post("/api/sittings", json!({"name": "x"})).await.status, StatusCode::BAD_REQUEST);

    // add candidates
    let r = c.post(&format!("/api/sittings/{jan}/candidates"), json!({"name": "Ana Silva", "email": "ana@example.org", "accommodation": 1.25})).await;
    assert_eq!(r.status, StatusCode::CREATED);
    let code = r.body["access_code"].as_str().expect("code").to_string();
    assert!(code.starts_with("PLX-") && code.len() == 13);
    assert_eq!((r.body["accommodation"].as_f64(), r.body["attempt_status"].as_str()), (Some(1.25), Some("not_started")));
    let ana = r.body["id"].as_i64().expect("id");
    let r = c.post(&format!("/api/sittings/{jan}/candidates"), json!({"name": "Ana again", "email": "ANA@example.org"})).await;
    assert_eq!((r.status, r.code()), (StatusCode::CONFLICT, "candidate-exists"));
    let r = c.post(&format!("/api/sittings/{jan}/candidates"), json!({"name": "Bo", "email": "bo@example.org", "accommodation": 1.1})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    let r = c.post(&format!("/api/sittings/{jan}/candidates"), json!({"name": "Bo", "email": "bo@example.org"})).await;
    assert_eq!(r.status, StatusCode::CREATED);
    let r = c.post(&format!("/api/sittings/{jan}/candidates"), json!({"name": "Cy", "email": "cy@example.org"})).await;
    assert_eq!((r.status, r.code()), (StatusCode::CONFLICT, "sitting-full"));
    assert_eq!(c.post("/api/sittings/9999/candidates", json!({"name": "Cy", "email": "cy@example.org"})).await.status, StatusCode::NOT_FOUND);

    // patch
    let r = c.patch(&format!("/api/sittings/{jan}"), json!({"capacity": 5, "name": "January window (extra seats)"})).await;
    assert_eq!((r.status, r.body["capacity"].as_i64()), (StatusCode::OK, Some(5)));
    let r = c.patch(&format!("/api/sittings/{jan}"), json!({"capacity": 1})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(c.patch("/api/sittings/9999", json!({"capacity": 1})).await.status, StatusCode::NOT_FOUND);
    let r = c.patch(&format!("/api/sittings/{}", past.body[0]["id"]), json!({"duration_minutes": 30})).await;
    assert_eq!((r.status, r.code()), (StatusCode::CONFLICT, "sitting-started"));

    // simulate
    let r = c.post(&format!("/api/sittings/{jan}/simulate"), json!({"n": 50, "seed": 7})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!((r.body["simulated"].as_i64(), r.body["submitted_total"].as_i64(), r.body["seed"].as_i64()), (Some(50), Some(50), Some(7)));
    let r2 = c.post(&format!("/api/sittings/{jan}/simulate"), json!({"n": 50, "seed": 7})).await;
    assert_eq!(r2.body["submitted_total"].as_i64(), Some(100));
    let scores: Vec<(i32,)> = sqlx::query_as(
        "SELECT a.score FROM attempts a JOIN candidates c ON c.id = a.candidate_id WHERE c.sitting_id = $1 ORDER BY c.id",
    )
    .bind(jan)
    .fetch_all(&pool)
    .await
    .expect("scores");
    assert_eq!(&scores[..50], &scores[50..], "same seed, same answers");
    let r = c.get(&format!("/api/sittings/{jan}")).await;
    assert_eq!((r.body["simulated_count"].as_i64(), r.body["candidates"].as_array().map(Vec::len)), (Some(100), Some(2)));
    assert_eq!(c.post(&format!("/api/sittings/{jan}/simulate"), json!({"n": 0})).await.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(c.post("/api/sittings/9999/simulate", json!({"n": 5})).await.status, StatusCode::NOT_FOUND);
    // bank stats refreshed after simulate (Form B now has 500 attempts)
    let form_b = c.get("/api/forms/2/results").await;
    assert_eq!(form_b.body["kpis"]["n"]["value"].as_f64(), Some(500.0));

    // remove candidate
    let r = c.delete(&format!("/api/sittings/{jan}/candidates/{ana}")).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(c.delete(&format!("/api/sittings/{jan}/candidates/{ana}")).await.status, StatusCode::NOT_FOUND);
    let mut no_origin = anon(&c);
    no_origin.staff = c.staff.clone();
    no_origin.origin = None;
    assert_eq!(no_origin.delete(&format!("/api/sittings/{dec}/candidates/1")).await.status, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrator = "MIGRATOR")]
async fn delivery_endpoints(pool: PgPool) {
    let (staff, _) = setup(pool.clone()).await;
    let mut cand = anon(&staff);
    cand.ip = [10, 0, 0, 9];

    // before redeeming: no attempt cookie
    assert_eq!(cand.get("/api/delivery/attempt").await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(cand.post("/api/delivery/attempt/start", json!({})).await.status, StatusCode::UNAUTHORIZED);

    // redeem
    let r = cand.post("/api/delivery/session", json!({"access_code": "PLX-NOPE-0000"})).await;
    assert_eq!((r.status, r.code()), (StatusCode::NOT_FOUND, "code-not-recognised"));
    assert_eq!(cand.post("/api/delivery/session", json!({"access_code": "x"})).await.status, StatusCode::BAD_REQUEST);
    let r = cand.post("/api/delivery/session", json!({"access_code": "plxdemo0002"})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!((r.body["accommodation"].as_f64(), r.body["allowed_minutes"].as_i64()), (Some(1.5), Some(90)));
    assert_eq!(r.body["attempt_status"], "not_started");
    let sc = r.set_cookie("pl_attempt").expect("attempt cookie");
    assert!(sc.contains("SameSite=Strict") && sc.contains("Path=/api/delivery") && sc.contains("HttpOnly"), "{sc}");
    cand.attempt = cookie_value(&sc);

    // a staff cookie is not an attempt cookie and vice versa
    let mut wrong = anon(&staff);
    wrong.attempt = staff.staff.clone();
    assert_eq!(wrong.get("/api/delivery/attempt").await.status, StatusCode::UNAUTHORIZED);
    let mut wrong = anon(&staff);
    wrong.staff = cand.attempt.clone();
    assert_eq!(wrong.get("/api/items").await.status, StatusCode::UNAUTHORIZED);

    // get before start
    let r = cand.get("/api/delivery/attempt").await;
    assert_eq!((r.status, r.code()), (StatusCode::CONFLICT, "attempt-not-started"));
    let r = cand.put("/api/delivery/attempt/responses/1", json!({"choice": "A", "flagged": false})).await;
    assert_eq!(r.code(), "attempt-not-started");
    assert_eq!(cand.post("/api/delivery/attempt/submit", json!({})).await.code(), "attempt-not-started");

    // start (idempotent), deadline = start + 60 x 1.5
    let r = cand.post("/api/delivery/attempt/start", json!({})).await;
    assert_eq!((r.status, r.body["status"].as_str()), (StatusCode::OK, Some("in_progress")), "{}", r.body);
    let started = chrono::DateTime::parse_from_rfc3339(r.body["started_at"].as_str().expect("s")).expect("ts");
    let deadline = chrono::DateTime::parse_from_rfc3339(r.body["deadline_at"].as_str().expect("d")).expect("ts");
    assert_eq!((deadline - started).num_minutes(), 90);
    assert_eq!(r.body["items"].as_array().map(Vec::len), Some(60));
    let text = r.body.to_string();
    assert!(!text.contains("\"key\"") && !text.contains("rationale") && !text.contains("\"item_id\"") && !text.contains("r_pb"), "no keys in delivery");
    let again = cand.post("/api/delivery/attempt/start", json!({})).await;
    assert_eq!(again.body["deadline_at"], r.body["deadline_at"]);

    // save responses
    let r = cand.put("/api/delivery/attempt/responses/3", json!({"choice": "B", "flagged": true})).await;
    assert_eq!((r.status, r.body["choice"].as_str(), r.body["flagged"].as_bool()), (StatusCode::OK, Some("B"), Some(true)));
    let r = cand.put("/api/delivery/attempt/responses/3", json!({"choice": null, "flagged": false})).await;
    assert_eq!((r.status, r.body["choice"].clone()), (StatusCode::OK, Value::Null));
    assert_eq!(cand.put("/api/delivery/attempt/responses/61", json!({"choice": "A", "flagged": false})).await.status, StatusCode::NOT_FOUND);
    assert_eq!(cand.put("/api/delivery/attempt/responses/0", json!({"choice": "A", "flagged": false})).await.status, StatusCode::BAD_REQUEST);
    assert_eq!(cand.put("/api/delivery/attempt/responses/2", json!({"choice": "E", "flagged": false})).await.status, StatusCode::BAD_REQUEST);
    for p in 1..=10 {
        let r = cand.put(&format!("/api/delivery/attempt/responses/{p}"), json!({"choice": "C", "flagged": false})).await;
        assert_eq!(r.status, StatusCode::OK);
    }
    let r = cand.get("/api/delivery/attempt").await;
    assert_eq!((r.status, r.body["responses"].as_array().map(Vec::len)), (StatusCode::OK, Some(10)));

    // submit (idempotent), graded server-side, no score returned
    let r = cand.post("/api/delivery/attempt/submit", json!({})).await;
    assert_eq!((r.status, r.body["reason"].as_str(), r.body["answered"].as_i64()), (StatusCode::OK, Some("candidate"), Some(10)));
    assert!(r.body.get("score").is_none());
    let r2 = cand.post("/api/delivery/attempt/submit", json!({})).await;
    assert_eq!(r2.body["submitted_at"], r.body["submitted_at"]);
    let r = cand.put("/api/delivery/attempt/responses/11", json!({"choice": "C", "flagged": false})).await;
    assert_eq!((r.status, r.code()), (StatusCode::CONFLICT, "attempt-closed"));
    let r = cand.get("/api/delivery/attempt").await;
    assert_eq!((r.body["status"].as_str(), r.body["items"].as_array().map(Vec::len)), (Some("submitted"), Some(0)));
    let scored: Option<i32> = sqlx::query_scalar("SELECT a.score FROM attempts a JOIN candidates c ON c.id = a.candidate_id WHERE c.access_code = 'PLX-DEMO-0002'")
        .fetch_one(&pool)
        .await
        .expect("score");
    assert!(scored.is_some());
    let r = cand.post("/api/delivery/session", json!({"access_code": "PLX-DEMO-0002"})).await;
    assert_eq!((r.status, r.code()), (StatusCode::CONFLICT, "attempt-submitted"));
    // a submitted candidate cannot be removed
    let dec = staff.get("/api/sittings").await.body[0]["id"].as_i64().expect("dec");
    let roster = staff.get(&format!("/api/sittings/{dec}")).await.body;
    let done = roster["candidates"].as_array().expect("c").iter().find(|c| c["attempt_status"] == "submitted").and_then(|c| c["id"].as_i64()).expect("submitted");
    let r = staff.delete(&format!("/api/sittings/{dec}/candidates/{done}")).await;
    assert_eq!((r.status, r.code()), (StatusCode::CONFLICT, "attempt-submitted"));

    // timing is server-side: late saves are rejected, the attempt auto-finalises as timeout
    let mut late = anon(&staff);
    late.ip = [10, 0, 0, 10];
    let r = late.post("/api/delivery/session", json!({"access_code": "PLX-DEMO-0001"})).await;
    late.attempt = cookie_value(&r.set_cookie("pl_attempt").expect("cookie"));
    assert_eq!(late.post("/api/delivery/attempt/start", json!({})).await.status, StatusCode::OK);
    assert_eq!(late.put("/api/delivery/attempt/responses/1", json!({"choice": "A", "flagged": false})).await.status, StatusCode::OK);
    sqlx::query(
        "UPDATE attempts SET started_at = now() - interval '2 hours', deadline_at = now() - interval '1 minute'
         WHERE candidate_id = (SELECT id FROM candidates WHERE access_code = 'PLX-DEMO-0001')",
    )
    .execute(&pool)
    .await
    .expect("expire");
    let r = late.put("/api/delivery/attempt/responses/2", json!({"choice": "A", "flagged": false})).await;
    assert_eq!((r.status, r.code()), (StatusCode::CONFLICT, "attempt-closed"));
    let r = late.post("/api/delivery/attempt/submit", json!({})).await;
    assert_eq!((r.status, r.body["reason"].as_str(), r.body["answered"].as_i64()), (StatusCode::OK, Some("timeout"), Some(1)));

    // removing a candidate kills their code and session immediately
    let mut gone = anon(&staff);
    gone.ip = [10, 0, 0, 11];
    let victim = roster["candidates"].as_array().expect("c").iter().find(|c| c["attempt_status"] == "not_started" && c["access_code"] != "PLX-DEMO-0001").cloned().expect("victim");
    let r = gone.post("/api/delivery/session", json!({"access_code": victim["access_code"]})).await;
    assert_eq!(r.status, StatusCode::OK);
    gone.attempt = cookie_value(&r.set_cookie("pl_attempt").expect("cookie"));
    assert_eq!(gone.post("/api/delivery/attempt/start", json!({})).await.status, StatusCode::OK);
    assert_eq!(staff.delete(&format!("/api/sittings/{dec}/candidates/{}", victim["id"])).await.status, StatusCode::NO_CONTENT);
    assert_eq!(gone.get("/api/delivery/attempt").await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(gone.post("/api/delivery/session", json!({"access_code": victim["access_code"]})).await.status, StatusCode::NOT_FOUND);

    // sitting not open
    sqlx::query("UPDATE sittings SET opens_at = now() + interval '1 day' WHERE id = $1").bind(dec).execute(&pool).await.expect("close");
    let other = roster["candidates"].as_array().expect("c").iter().filter(|c| c["attempt_status"] == "not_started").map(|c| c["access_code"].clone()).nth(3).expect("other");
    let r = gone.post("/api/delivery/session", json!({"access_code": other})).await;
    assert_eq!((r.status, r.code()), (StatusCode::CONFLICT, "sitting-not-open"));

    // access-code rate limit: 10 failures / 60 s / IP -> 429, even for a valid code
    let mut brute = anon(&staff);
    brute.ip = [10, 0, 0, 99];
    for i in 0..10 {
        let r = brute.post("/api/delivery/session", json!({"access_code": format!("PLX-AAAA-{i:04}")})).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND);
    }
    let r = brute.post("/api/delivery/session", json!({"access_code": other})).await;
    assert_eq!((r.status, r.code()), (StatusCode::TOO_MANY_REQUESTS, "rate-limited"));
    let mut bad_origin = anon(&staff);
    bad_origin.origin = Some("http://evil.example".into());
    assert_eq!(bad_origin.post("/api/delivery/session", json!({"access_code": other})).await.status, StatusCode::FORBIDDEN);
}
