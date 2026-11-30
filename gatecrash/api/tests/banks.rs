//! Banks integration tests: garage list, import (validate + commit, all-or-nothing, limits), sample,
//! detail, delete, items table, recalibration, progress. Every checked body is validated against the
//! contract (`expect`).

mod common;

use axum::body::Body;
use axum::http::{header, Method, Request};
use common::{expect, Res, TestApp, ORIGIN};
use serde_json::{json, Value};

const HEADER: &str = "stem,option_a,option_b,option_c,option_d,correct,topic,difficulty,explanation\n";

async fn upload(app: &TestApp, uri: &str, ctype: &str, body: impl Into<Vec<u8>>) -> Res {
    let mut b = Request::builder()
        .method(Method::POST)
        .uri(uri)
        .header(header::ORIGIN, ORIGIN)
        .header(header::CONTENT_TYPE, ctype);
    if let Some(c) = &app.cookie {
        b = b.header(header::COOKIE, c);
    }
    app.send(b.body(Body::from(body.into())).expect("request")).await
}

async fn bank_id(app: &TestApp, name: &str) -> i64 {
    let r = app.get("/api/banks").await;
    r.body["items"]
        .as_array()
        .and_then(|a| a.iter().find(|b| b["name"] == name))
        .and_then(|b| b["id"].as_i64())
        .expect("seeded bank")
}

async fn count(app: &TestApp, sql: &str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(&app.pool).await.expect("count")
}

fn good_csv(n: usize) -> String {
    let mut s = HEADER.to_string();
    for i in 1..=n {
        s.push_str(&format!("Question number {i}?,alpha {i},beta,gamma,delta,B,Topic {},{},Because.\n", i % 2, (i % 5) as f64 - 2.0));
    }
    s
}

#[tokio::test]
async fn garage_list_detail_and_auth() {
    let app = TestApp::authed().await;
    let r = app.get("/api/banks").await;
    expect("GET", "/api/banks", &r, 200);
    let names: Vec<&str> = r.body["items"].as_array().expect("items").iter().filter_map(|b| b["name"].as_str()).collect();
    assert_eq!(names, vec!["Everyday Science", "Web & Systems Engineering", "World Geography"]);
    assert!(r.body["last_ride"]["id"].is_i64(), "seeded rides give a last ride");
    let first = &r.body["items"][0];
    assert_eq!(first["item_count"], 40);
    assert_eq!(first["ride_count"], 2);
    assert!(first["rating"].is_i64() && first["best_score"].is_i64());
    assert!(first["topics"].as_array().is_some_and(|t| (3..=5).contains(&t.len())));

    let id = first["id"].as_i64().expect("id");
    let d = app.get(&format!("/api/banks/{id}")).await;
    expect("GET", "/api/banks/{bank_id}", &d, 200);
    assert_eq!(d.body["name"], "Everyday Science");
    expect("GET", "/api/banks/{bank_id}", &app.get("/api/banks/999999").await, 404);
    expect("GET", "/api/banks/{bank_id}", &app.get("/api/banks/abc").await, 404);

    let anon = TestApp::new().await;
    expect("GET", "/api/banks", &anon.get("/api/banks").await, 401);
    expect("GET", "/api/banks/sample.csv", &anon.get("/api/banks/sample.csv").await, 401);
}

#[tokio::test]
async fn sample_csv_downloads_and_validates() {
    let app = TestApp::authed().await;
    let r = app.get("/api/banks/sample.csv").await;
    expect("GET", "/api/banks/sample.csv", &r, 200);
    let disp = r.headers.get(header::CONTENT_DISPOSITION).and_then(|v| v.to_str().ok()).unwrap_or("");
    assert!(disp.starts_with("attachment"), "{disp}");
    let text = r.body.as_str().expect("csv text").to_string();
    assert!(text.starts_with("stem,option_a,option_b,option_c,option_d,correct,topic,difficulty,explanation"));
    let v = upload(&app, "/api/banks/validate", "text/csv", text).await;
    expect("POST", "/api/banks/validate", &v, 200);
    assert_eq!(v.body["ok"], true);
}

#[tokio::test]
async fn validate_reports_rows_and_file_errors() {
    let app = TestApp::authed().await;
    let ok = upload(&app, "/api/banks/validate", "text/csv; charset=utf-8", good_csv(12)).await;
    expect("POST", "/api/banks/validate", &ok, 200);
    assert_eq!(ok.body["format"], "csv");
    assert_eq!((ok.body["total_rows"].as_i64(), ok.body["valid_rows"].as_i64()), (Some(12), Some(12)));
    assert_eq!(ok.body["preview"].as_array().map(Vec::len), Some(8));
    assert_eq!(ok.body["preview"][0]["correct"], "B");

    let bad = format!("{HEADER}Fine?,a,b,c,d,A,,,\nMissing option?,a,b,,d,A,,,\nBad letter?,a,b,c,d,Z,,7,\n");
    let r = upload(&app, "/api/banks/validate", "text/csv", bad).await;
    expect("POST", "/api/banks/validate", &r, 200);
    assert_eq!(r.body["ok"], false);
    assert_eq!(r.body["error_rows"], 2);
    assert_eq!(r.body["errors"][0], json!({"row": 2, "field": "options", "message": "need exactly 4, found 3"}));

    let j = json!({"items": [{"stem": "Q?", "options": ["a", "b", "c", "d"], "correct": "C", "difficulty": "hard"}]});
    let r = upload(&app, "/api/banks/validate", "application/json", j.to_string()).await;
    expect("POST", "/api/banks/validate", &r, 200);
    assert_eq!((r.body["format"].as_str(), r.body["preview"][0]["difficulty"].as_f64()), (Some("json"), Some(1.0)));

    let r = upload(&app, "/api/banks/validate", "text/csv", "just,some,columns\n1,2,3\n").await;
    expect("POST", "/api/banks/validate", &r, 422);
    assert!(r.body["errors"]["file"].is_array());
    let r = upload(&app, "/api/banks/validate", "text/plain", "hello").await;
    expect("POST", "/api/banks/validate", &r, 415);
    assert!(r.body["type"].as_str().is_some_and(|t| t.ends_with("/unsupported-media-type")));
    let big = format!("{HEADER}{}", "x".repeat(1_100_000));
    let r = upload(&app, "/api/banks/validate", "text/csv", big).await;
    expect("POST", "/api/banks/validate", &r, 413);
    assert!(r.body["type"].as_str().is_some_and(|t| t.ends_with("/payload-too-large")));
    let anon = TestApp::new().await;
    expect("POST", "/api/banks/validate", &upload(&anon, "/api/banks/validate", "text/csv", good_csv(1)).await, 401);
}

#[tokio::test]
async fn import_commits_all_rows_with_one_insert() {
    let app = TestApp::authed().await;
    let r = upload(&app, "/api/banks?name=My%20Quiz", "text/csv", good_csv(30)).await;
    expect("POST", "/api/banks", &r, 201);
    assert_eq!((r.body["name"].as_str(), r.body["item_count"].as_i64()), (Some("My Quiz"), Some(30)));
    assert!(r.body["rating"].is_null() && r.body["ride_count"] == 0);
    assert_eq!(r.body["topics"].as_array().map(Vec::len), Some(2));
    let id = r.body["id"].as_i64().expect("id");
    let seqs: Vec<i32> = sqlx::query_scalar("SELECT seq FROM items WHERE bank_id = $1 ORDER BY seq")
        .bind(id)
        .fetch_all(&app.pool)
        .await
        .expect("seqs");
    assert_eq!(seqs, (1..=30).collect::<Vec<i32>>());
    let correct: i16 = sqlx::query_scalar("SELECT correct FROM items WHERE bank_id = $1 AND seq = 1")
        .bind(id)
        .fetch_one(&app.pool)
        .await
        .expect("correct");
    assert_eq!(correct, 1);

    let j = json!({"items": [
        {"stem": "J1?", "options": ["a", "b", "c", "d"], "correct": "A"},
        {"stem": "J2?", "options": ["a", "b", "c", "d"], "correct": "D", "topic": "T", "difficulty": -2.5, "explanation": null}
    ]});
    let r = upload(&app, "/api/banks?name=Json%20bank", "application/json", j.to_string()).await;
    expect("POST", "/api/banks", &r, 201);
    assert_eq!(r.body["item_count"], 2);
}

#[tokio::test]
async fn import_is_all_or_nothing_and_checks_name() {
    let app = TestApp::authed().await;
    let banks_before = count(&app, "SELECT count(*) FROM banks").await;
    let items_before = count(&app, "SELECT count(*) FROM items").await;
    let mut body = good_csv(20);
    body.push_str("Broken row?,a,b,c,d,Q,,,\n");
    let r = upload(&app, "/api/banks?name=Half", "text/csv", body).await;
    expect("POST", "/api/banks", &r, 422);
    assert!(r.body["type"].as_str().is_some_and(|t| t.ends_with("/import-rejected")));
    assert!(r.body["errors"]["rows.21.correct"].is_array(), "{}", r.body);
    assert_eq!(count(&app, "SELECT count(*) FROM banks").await, banks_before);
    assert_eq!(count(&app, "SELECT count(*) FROM items").await, items_before);

    let r = upload(&app, "/api/banks?name=Empty", "text/csv", HEADER).await;
    expect("POST", "/api/banks", &r, 422);
    assert!(r.body["detail"].as_str().is_some_and(|d| d.contains("no question rows")));

    // name taken (case-insensitive), missing name, wrong type, too large
    let r = upload(&app, "/api/banks?name=world%20geography", "text/csv", good_csv(3)).await;
    expect("POST", "/api/banks", &r, 409);
    assert!(r.body["type"].as_str().is_some_and(|t| t.ends_with("/name-taken")));
    expect("POST", "/api/banks", &upload(&app, "/api/banks", "text/csv", good_csv(3)).await, 422);
    expect("POST", "/api/banks", &upload(&app, "/api/banks?name=X", "application/xml", "<x/>").await, 415);
    let big = format!("{HEADER}{}", "y".repeat(1_100_000));
    expect("POST", "/api/banks", &upload(&app, "/api/banks?name=Big", "text/csv", big).await, 413);
    assert_eq!(count(&app, "SELECT count(*) FROM banks").await, banks_before);
    let anon = TestApp::new().await;
    expect("POST", "/api/banks", &upload(&anon, "/api/banks?name=Z", "text/csv", good_csv(3)).await, 401);
}

#[tokio::test]
async fn items_table_sorts_pages_and_hides_answers() {
    let app = TestApp::authed().await;
    let id = bank_id(&app, "World Geography").await;
    let r = app.get(&format!("/api/banks/{id}/items")).await;
    expect("GET", "/api/banks/{bank_id}/items", &r, 200);
    assert_eq!((r.body["total"].as_i64(), r.body["limit"].as_i64()), (Some(40), Some(50)));
    assert_eq!(r.body["items"][0]["seq"], 1);
    let raw = r.body.to_string();
    assert!(!raw.contains("\"options\"") && !raw.contains("\"correct\""), "items table must not leak answers");

    let r = app.get(&format!("/api/banks/{id}/items?sort=difficulty&order=desc&limit=5&offset=1")).await;
    expect("GET", "/api/banks/{bank_id}/items", &r, 200);
    let d: Vec<f64> = r.body["items"].as_array().expect("items").iter().filter_map(|i| i["difficulty"].as_f64()).collect();
    assert_eq!(d.len(), 5);
    assert!(d.windows(2).all(|w| w[0] >= w[1]), "{d:?}");
    assert!(d[0] < 2.4, "offset 1 skips the hardest item");

    let r = app.get(&format!("/api/banks/{id}/items?topic=Capitals&sort=p_correct")).await;
    expect("GET", "/api/banks/{bank_id}/items", &r, 200);
    assert!(r.body["items"].as_array().expect("items").iter().all(|i| i["topic"] == "Capitals"));

    expect("GET", "/api/banks/{bank_id}/items", &app.get(&format!("/api/banks/{id}/items?sort=nope")).await, 400);
    expect("GET", "/api/banks/{bank_id}/items", &app.get(&format!("/api/banks/{id}/items?limit=0")).await, 400);
    expect("GET", "/api/banks/{bank_id}/items", &app.get("/api/banks/999999/items").await, 404);
}

#[tokio::test]
async fn recalibrate_updates_items_and_stamps_bank() {
    let app = TestApp::authed().await;
    let id = bank_id(&app, "Web & Systems Engineering").await;
    let r = app.call(Method::POST, &format!("/api/banks/{id}/recalibrate"), None).await;
    expect("POST", "/api/banks/{bank_id}/recalibrate", &r, 200);
    let used = r.body["responses_used"].as_i64().expect("responses_used");
    let answered = count(
        &app,
        &format!("SELECT count(*) FROM presentations p JOIN rides r ON r.id = p.ride_id WHERE r.bank_id = {id} AND p.answered_at IS NOT NULL"),
    )
    .await;
    assert_eq!(used, answered);
    assert!(used > 0 && r.body["iterations"].as_i64().is_some_and(|n| (1..=10).contains(&n)));
    let d = app.get(&format!("/api/banks/{id}")).await;
    assert!(d.body["last_calibrated_at"].is_string());
    expect("POST", "/api/banks/{bank_id}/recalibrate", &app.call(Method::POST, "/api/banks/999999/recalibrate", None).await, 404);
}

#[tokio::test]
async fn progress_lists_finished_rides_oldest_first() {
    let app = TestApp::authed().await;
    // Everyday Science: the two seeded Classic rides (the other banks also carry Speedrun runs).
    let id = bank_id(&app, "Everyday Science").await;
    let r = app.get(&format!("/api/banks/{id}/progress")).await;
    expect("GET", "/api/banks/{bank_id}/progress", &r, 200);
    let rides = r.body["rides"].as_array().expect("rides").clone();
    assert_eq!(rides.len(), 2);
    assert_eq!(r.body["ride_count"], 2);
    let starts: Vec<&str> = rides.iter().filter_map(|x| x["started_at"].as_str()).collect();
    assert!(starts[0] < starts[1]);
    assert_eq!(r.body["current_rating"], rides[1]["rating"]);
    assert!(rides.iter().all(|x: &Value| x["status"] == "ended" && x["gates"].as_i64().unwrap_or(0) >= 1));
    expect("GET", "/api/banks/{bank_id}/progress", &app.get("/api/banks/999999/progress").await, 404);
}

#[tokio::test]
async fn delete_cascades() {
    let app = TestApp::authed().await;
    let id = bank_id(&app, "Everyday Science").await;
    let r = app.delete(&format!("/api/banks/{id}")).await;
    expect("DELETE", "/api/banks/{bank_id}", &r, 204);
    assert_eq!(count(&app, &format!("SELECT count(*) FROM items WHERE bank_id = {id}")).await, 0);
    assert_eq!(count(&app, &format!("SELECT count(*) FROM rides WHERE bank_id = {id}")).await, 0);
    expect("DELETE", "/api/banks/{bank_id}", &app.delete(&format!("/api/banks/{id}")).await, 404);
    // CSRF: no Origin -> 403 before anything happens
    let other = bank_id(&app, "World Geography").await;
    let mut req = Request::builder().method(Method::DELETE).uri(format!("/api/banks/{other}"));
    if let Some(c) = &app.cookie {
        req = req.header(header::COOKIE, c);
    }
    let r = app.send(req.body(Body::empty()).expect("req")).await;
    assert_eq!(r.status.as_u16(), 403);
    assert_eq!(count(&app, &format!("SELECT count(*) FROM banks WHERE id = {other}")).await, 1);
}
