//! Integration tests: every operation of the contract gets a happy path and an error path, against
//! a real Postgres database per test (`sqlx::test`, needs `DATABASE_URL`).

mod common;

use axum::http::{Method, StatusCode};
use common::*;
use serde_json::{json, Value};
use sqlx::PgPool;
use tranche_server::Config;

const AS_OF: &str = "2026-11-12";

// ------------------------------------------------------------------ auth (1–4)

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn auth_status_happy_and_rate_limited(pool: PgPool) {
    let mut cfg = Config::for_tests("unused");
    cfg.status_per_minute = 2;
    let t = T { app: app_with(&pool, cfg), pool: pool.clone(), cookie: String::new(), user: uuid::Uuid::nil() };
    let r = t.get("/api/auth/status").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["setupRequired"], true);
    assert_eq!(r.body["instanceHost"], "localhost:8080");
    assert!(r.headers.contains_key("x-request-id"));
    user_session(&pool, "someone", "member", "x").await;
    assert_eq!(t.get("/api/auth/status").await.body["setupRequired"], false);
    let r = t.get("/api/auth/status").await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(r.code(), "rate_limited");
    assert!(r.headers.contains_key("retry-after"));
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn login_happy_and_errors(pool: PgPool) {
    let t = T { app: app_with(&pool, Config::for_tests("unused")), pool: pool.clone(), cookie: String::new(), user: uuid::Uuid::nil() };
    // No users and no env admin → 503.
    let r = t.post("/api/auth/login", json!({"username": "admin", "password": "tranche-demo"})).await;
    assert_eq!((r.status, r.code()), (StatusCode::SERVICE_UNAVAILABLE, "auth_not_configured"));
    let hash = tranche_server::auth::hash_password("tranche-demo").unwrap();
    user_session(&pool, "admin", "admin", &hash).await;
    // 422 on missing fields.
    let r = t.post("/api/auth/login", json!({"username": ""})).await;
    assert_eq!((r.status, r.code()), (StatusCode::UNPROCESSABLE_ENTITY, "validation_failed"));
    assert_eq!(r.err_codes(), vec!["required", "required"]);
    // 401 on a wrong password.
    let r = t.post("/api/auth/login", json!({"username": "admin", "password": "wrong"})).await;
    assert_eq!((r.status, r.code()), (StatusCode::UNAUTHORIZED, "invalid_credentials"));
    // Happy path: cookie set, user returned, and the cookie works.
    let r = t.post("/api/auth/login", json!({"username": "ADMIN", "password": "tranche-demo"})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.body["role"], "admin");
    let cookie = r.headers.get("set-cookie").unwrap().to_str().unwrap().to_string();
    assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Lax") && cookie.contains("Path=/") && !cookie.contains("Secure"));
    let pair = cookie.split(';').next().unwrap().to_string();
    let me = t.send_as(&pair, Method::GET, "/api/auth/me", None, &[]).await;
    assert_eq!(me.body["username"], "admin");
    // Throttle: 5 per minute per (ip, username).
    let mut last = StatusCode::OK;
    for _ in 0..4 {
        last = t.post("/api/auth/login", json!({"username": "admin", "password": "nope"})).await.status;
    }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn logout_happy_and_unauthenticated(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.send(Method::POST, "/api/auth/logout", None, &[]).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert!(r.headers.get("set-cookie").unwrap().to_str().unwrap().contains("Max-Age=0"));
    let r = t.send(Method::POST, "/api/auth/logout", None, &[]).await;
    assert_eq!((r.status, r.code()), (StatusCode::UNAUTHORIZED, "unauthenticated"));
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn me_happy_and_unauthenticated(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.get("/api/auth/me").await;
    assert_eq!((r.status, r.body["role"].as_str()), (StatusCode::OK, Some("admin")));
    let r = t.send_as("", Method::GET, "/api/auth/me", None, &[]).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    assert_eq!(r.headers.get("content-type").unwrap(), "application/problem+json");
    assert_eq!(r.body["type"], "https://tranche.dev/problems/unauthenticated");
    assert!(r.body["requestId"].as_str().is_some_and(|s| !s.is_empty()));
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn csrf_rejects_foreign_origin_and_non_json(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.send(Method::POST, "/api/companies", Some(json!({"name": "X"})), &[("origin", "https://evil.example")]).await;
    assert_eq!((r.status, r.code()), (StatusCode::FORBIDDEN, "csrf_rejected"));
    let req = axum::http::Request::builder()
        .method(Method::POST)
        .uri("/api/companies")
        .header("origin", ORIGIN)
        .header("cookie", &t.cookie)
        .header("content-type", "text/plain")
        .body(axum::body::Body::from("name=X"))
        .unwrap();
    assert_eq!(t.raw(req).await.code(), "csrf_rejected");
}

// ------------------------------------------------------------------ companies (5–10)

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn list_companies_happy_and_unauthenticated(pool: PgPool) {
    let t = setup(pool).await;
    t.demo().await;
    let r = t.get("/api/companies").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["total"], 2);
    assert_eq!(r.body["nextCursor"], Value::Null);
    let nw = &r.body["items"][1];
    assert_eq!(nw["name"], "Northwind Robotics");
    assert_eq!(nw["slug"], "northwind-robotics");
    assert_eq!(nw["fdShares"], 10_140_625);
    assert_eq!(nw["stakeholderCount"], 18);
    assert_eq!(nw["currencyLocked"], true);
    assert_eq!(nw["lastTxDate"], "2026-06-02");
    assert_eq!(t.send_as("", Method::GET, "/api/companies", None, &[]).await.status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn create_company_happy_and_errors(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.post("/api/companies", json!({"name": "Acme Widgets", "currency": "EUR", "incorporationDate": "2024-05-01", "commonClass": {"authorized": 10_000_000}, "optionPool": {"reservedShares": 1_500_000}})).await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.text);
    let id = r.body["id"].as_str().unwrap();
    assert_eq!(r.headers.get("location").unwrap(), &format!("/api/companies/{id}"));
    assert_eq!((r.body["currency"].as_str(), r.body["fdShares"].as_i64(), r.body["ledgerVersion"].as_i64()), (Some("EUR"), Some(1_500_000), Some(1)));
    let classes = t.classes(id).await;
    assert_eq!(classes.len(), 2);
    assert_eq!(classes[1]["name"], "Equity incentive plan");
    assert_eq!(classes[1]["stats"]["reserved"], 1_500_000);
    let r = t.post("/api/companies", json!({"name": "acme widgets"})).await;
    assert_eq!((r.status, r.err_codes()), (StatusCode::UNPROCESSABLE_ENTITY, vec!["name_taken".to_string()]));
    let r = t.post("/api/companies", json!({"name": "", "commonClass": {"authorized": 100}, "optionPool": {"reservedShares": 200}})).await;
    assert_eq!(r.err_codes(), vec!["required", "pool_exceeds_authorized"]);
    assert_eq!(r.body["errors"][1]["pointer"], "/optionPool/reservedShares");
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn load_demo_happy_forbidden_and_conflict(pool: PgPool) {
    let t = setup(pool.clone()).await;
    let (_, member) = user_session(&pool, "member1", "member", "x").await;
    let r = t.send_as(&member, Method::POST, "/api/demo-data", None, &[]).await;
    assert_eq!((r.status, r.code()), (StatusCode::FORBIDDEN, "forbidden"));
    let (nw, lb) = t.demo().await;
    assert_ne!(nw, lb);
    let r = t.send(Method::POST, "/api/demo-data", None, &[]).await;
    assert_eq!((r.status, r.code()), (StatusCode::CONFLICT, "demo_exists"));
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn get_company_happy_and_not_found(pool: PgPool) {
    let t = setup(pool).await;
    let (nw, _) = t.demo().await;
    let r = t.get(&format!("/api/companies/{nw}")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.etag(), format!("\"{}\"", r.body["ledgerVersion"]));
    let r = t.get(&format!("/api/companies/{}", uuid::Uuid::now_v7())).await;
    assert_eq!((r.status, r.code()), (StatusCode::NOT_FOUND, "not_found"));
    assert_eq!(t.get("/api/companies/not-a-uuid").await.status, StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn update_company_happy_and_errors(pool: PgPool) {
    let t = setup(pool).await;
    let (nw, _) = t.demo().await;
    let r = t.send(Method::PATCH, &format!("/api/companies/{nw}"), Some(json!({"name": "Northwind Robotics, Inc."})), &[]).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!((r.body["name"].as_str(), r.body["slug"].as_str()), (Some("Northwind Robotics, Inc."), Some("northwind-robotics-inc")));
    let r = t.send(Method::PATCH, &format!("/api/companies/{nw}"), Some(json!({"currency": "EUR"})), &[]).await;
    assert_eq!(r.err_codes(), vec!["currency_locked"]);
    let r = t.send(Method::PATCH, &format!("/api/companies/{nw}"), Some(json!({"incorporationDate": "2024-01-01"})), &[]).await;
    assert_eq!(r.err_codes(), vec!["before_incorporation"]);
    let r = t.send(Method::PATCH, &format!("/api/companies/{}", uuid::Uuid::now_v7()), Some(json!({"name": "x"})), &[]).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn delete_company_happy_forbidden_not_found(pool: PgPool) {
    let t = setup(pool.clone()).await;
    let (nw, _) = t.demo().await;
    let (_, member) = user_session(&pool, "member1", "member", "x").await;
    assert_eq!(t.send_as(&member, Method::DELETE, &format!("/api/companies/{nw}"), None, &[]).await.status, StatusCode::FORBIDDEN);
    assert_eq!(t.send(Method::DELETE, &format!("/api/companies/{nw}"), None, &[]).await.status, StatusCode::NO_CONTENT);
    assert_eq!(t.send(Method::DELETE, &format!("/api/companies/{nw}"), None, &[]).await.status, StatusCode::NOT_FOUND);
    assert_eq!(t.get("/api/companies").await.body["total"], 1);
}

// ------------------------------------------------------------------ cap table (11)

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn cap_table_golden_etag_and_errors(pool: PgPool) {
    let t = setup(pool).await;
    let (nw, _) = t.demo().await;
    let r = t.get(&format!("/api/companies/{nw}/cap-table?asOf={AS_OF}")).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let b = &r.body;
    assert_eq!(b["totals"], json!({"outstandingShares": 8_660_625, "optionsOutstanding": 753_000, "poolAvailable": 727_000, "fullyDilutedShares": 10_140_625, "safeEstimateShares": 533_717, "safePrincipal": "1000000.00", "liquidationPreference": "2625000.00"}));
    assert_eq!(b["lastPricedRound"]["pricePerShare"], "1.600000");
    assert_eq!(b["lastPricedRound"]["className"], "Series Seed Preferred");
    let maya = b["stakeholders"].as_array().unwrap().iter().find(|s| s["name"] == "Maya Okafor").unwrap();
    assert_eq!((maya["fdPct"].as_str(), maya["group"].as_str()), (Some("0.3944530046"), Some("founders")));
    let priya = b["stakeholders"].as_array().unwrap().iter().find(|s| s["name"] == "Priya Nair").unwrap();
    assert_eq!(priya["options"], json!({"outstanding": 130_000, "vested": 114_375, "unvested": 15_625}));
    assert_eq!((priya["osPct"].as_str(), priya["fdPct"].as_str()), (Some("0.0023093022"), Some("0.0147919877")));
    let groups: Vec<(String, String)> = b["groups"].as_array().unwrap().iter().map(|g| (g["group"].as_str().unwrap().into(), g["fdPct"].as_str().unwrap().into())).collect();
    assert!(groups.contains(&("founders".into(), "0.6902927581".into())));
    assert!(groups.contains(&("investors".into(), "0.1617873652".into())));
    assert!(groups.contains(&("employees_advisors".into(), "0.0762280431".into())));
    assert!(groups.contains(&("pool_available".into(), "0.0716918336".into())));
    assert_eq!(b["pools"][0], json!({"shareClassId": b["pools"][0]["shareClassId"], "name": "2023 Equity Incentive Plan", "reserved": 1_500_000, "granted": 813_000, "exercised": 20_000, "cancelledReturned": 40_000, "outstanding": 753_000, "available": 727_000, "fdPct": "0.0716918336"}));
    let seed = b["classes"].as_array().unwrap().iter().find(|c| c["kind"] == "preferred").unwrap();
    assert_eq!((seed["issued"].as_i64(), seed["fdPct"].as_str(), seed["liquidationPreference"].as_str()), (Some(1_640_625), Some("0.1617873652"), Some("2625000.00")));
    assert_eq!(b["timeline"]["firstTxDate"], "2023-02-01");
    let ev = b["timeline"]["events"].as_array().unwrap().iter().find(|e| e["date"] == "2025-03-14").unwrap();
    assert_eq!((ev["count"].as_i64(), ev["cumulativeCount"].as_i64()), (Some(2), Some(15)));
    // Weak ETag → 304.
    let tag = r.etag();
    assert!(tag.starts_with("W/\""));
    let r2 = t.send(Method::GET, &format!("/api/companies/{nw}/cap-table?asOf={AS_OF}"), None, &[("if-none-match", &tag)]).await;
    assert_eq!(r2.status, StatusCode::NOT_MODIFIED);
    // As of before the seed round.
    let r3 = t.get(&format!("/api/companies/{nw}/cap-table?asOf=2024-12-31")).await;
    assert_eq!(r3.body["lastPricedRound"], Value::Null);
    assert_eq!(t.get(&format!("/api/companies/{nw}/cap-table?asOf=12/11/2026")).await.code(), "bad_request");
    assert_eq!(t.get(&format!("/api/companies/{}/cap-table", uuid::Uuid::now_v7())).await.status, StatusCode::NOT_FOUND);
}

// ------------------------------------------------------------------ ledger (12–20)

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn list_transactions_cursor_filters_and_errors(pool: PgPool) {
    let t = setup(pool).await;
    let (nw, _) = t.demo().await;
    let r = t.get(&format!("/api/companies/{nw}/transactions?limit=10")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["total"], 22);
    assert_eq!(r.body["items"].as_array().unwrap().len(), 10);
    assert_eq!(r.body["items"][0]["seq"], 22);
    assert_eq!(r.etag(), format!("\"{}\"", r.body["ledgerVersion"]));
    let cursor = r.body["nextCursor"].as_str().unwrap().to_string();
    let r2 = t.get(&format!("/api/companies/{nw}/transactions?limit=10&cursor={cursor}")).await;
    assert_eq!(r2.body["items"][0]["seq"], 12);
    let r3 = t.get(&format!("/api/companies/{nw}/transactions?limit=10&cursor={}", r2.body["nextCursor"].as_str().unwrap())).await;
    assert_eq!((r3.body["items"].as_array().unwrap().len(), r3.body["nextCursor"].clone()), (2, Value::Null));
    let g = t.get(&format!("/api/companies/{nw}/transactions?type=grant_options,exercise&sort=effectiveDate.asc")).await;
    assert_eq!(g.body["total"], 14);
    assert_eq!(g.body["items"][0]["type"], "grant_options");
    let q = t.get(&format!("/api/companies/{nw}/transactions?q=bluefin")).await;
    assert_eq!(q.body["total"], 1);
    let bad = t.get(&format!("/api/companies/{nw}/transactions?type=grant_options&cursor={cursor}")).await;
    assert_eq!((bad.status, bad.code()), (StatusCode::BAD_REQUEST, "cursor_invalid"));
    let bad = t.get(&format!("/api/companies/{nw}/transactions?from=2025-01-01&to=2024-01-01")).await;
    assert_eq!(bad.code(), "date_range_invalid");
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn create_transaction_happy_and_all_errors(pool: PgPool) {
    let t = setup(pool).await;
    let cid = t.small_company("Ledger Co").await;
    let common = t.class_id(&cid, "common").await;
    let pool_id = t.class_id(&cid, "option_pool").await;
    let ana = t.new_holder(&cid, "Ana", "founder").await;
    let ben = t.new_holder(&cid, "Ben", "employee").await;
    let uri = format!("/api/companies/{cid}/transactions");
    let issue = json!({"type": "issue_shares", "effectiveDate": "2024-02-01", "stakeholderId": ana, "shareClassId": common, "quantity": 4_000_000, "pricePerShare": "0.0001", "certificateId": "CS-1"});
    // 428 without If-Match.
    let r = t.post(&uri, issue.clone()).await;
    assert_eq!((r.status, r.code()), (StatusCode::PRECONDITION_REQUIRED, "precondition_required"));
    // 412 with a stale tag.
    let r = t.post_if(&uri, issue.clone(), "\"0\"").await;
    assert_eq!((r.status, r.code()), (StatusCode::PRECONDITION_FAILED, "ledger_conflict"));
    assert_eq!(r.body["currentVersion"], 1);
    assert_eq!(r.body["newTransactions"][0]["type"], "authorize_pool");
    // 201.
    let tag = t.ledger_tag(&cid).await;
    let r = t.post_if(&uri, issue.clone(), &tag).await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.text);
    assert_eq!(r.body["transaction"]["derived"], json!({"quantityDelta": 4_000_000, "amount": "400.00"}));
    assert_eq!(r.body["transaction"]["createdBy"]["displayName"], "admin (test)");
    assert_eq!(r.etag(), "\"2\"");
    // 422 certificate taken, future date, exceeds pool.
    let r = t.post_if(&uri, issue.clone(), "\"2\"").await;
    assert_eq!(r.err_codes(), vec!["certificate_taken"]);
    let mut fut = issue.clone();
    fut["effectiveDate"] = json!("2999-01-01");
    fut["certificateId"] = json!("CS-9");
    assert_eq!(t.post_if(&uri, fut, "\"2\"").await.err_codes(), vec!["future_date"]);
    let grant = json!({"type": "grant_options", "effectiveDate": "2024-03-01", "stakeholderId": ben, "poolClassId": pool_id, "quantity": 1_200_000, "strikePrice": "0.10", "vestingStartDate": "2024-03-01", "vestingMonths": 48, "cliffMonths": 12, "vestingFrequency": "monthly"});
    let r = t.post_if(&uri, grant.clone(), "\"2\"").await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(r.body["errors"][0]["code"], "exceeds_pool_available");
    assert_eq!(r.body["errors"][0]["params"]["available"], 1_000_000);
    // Grant and transfer, then a backdated cancel that breaks the later transfer → 409.
    let mut g2 = grant.clone();
    g2["quantity"] = json!(100_000);
    t.tx(&cid, g2).await;
    t.tx(&cid, json!({"type": "transfer", "effectiveDate": "2024-06-01", "fromStakeholderId": ana, "toStakeholderId": ben, "shareClassId": common, "quantity": 3_000_000})).await;
    let tag = t.ledger_tag(&cid).await;
    let r = t.post_if(&uri, json!({"type": "cancel", "effectiveDate": "2024-05-01", "target": "shares", "stakeholderId": ana, "shareClassId": common, "quantity": 2_000_000, "reason": "repurchase"}), &tag).await;
    assert_eq!((r.status, r.code()), (StatusCode::CONFLICT, "ledger_invariant"));
    assert_eq!(r.body["errors"][0]["code"], "exceeds_holdings");
    assert!(r.body["errors"][0]["seq"].as_i64().is_some());
    // Unknown company → 404 (after If-Match parsing).
    let r = t.post_if(&format!("/api/companies/{}/transactions", uuid::Uuid::now_v7()), issue, "\"1\"").await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn validate_transaction_happy_and_errors(pool: PgPool) {
    let t = setup(pool).await;
    let (nw, _) = t.demo().await;
    let elena = t.tx_id_by(&nw, "grant_options", "Elena Petrova").await;
    let uri = format!("/api/companies/{nw}/transactions/validate");
    let r = t.post(&uri, json!({"transaction": {"type": "exercise", "effectiveDate": AS_OF, "grantId": elena, "quantity": 40_000}})).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.body["valid"], false);
    assert_eq!(r.body["errors"][0]["code"], "exceeds_vested");
    assert_eq!(r.body["errors"][0]["params"], json!({"available": 32_000, "date": AS_OF}));
    assert_eq!(r.body["derived"]["amount"], "16800.00");
    assert_eq!(r.body["derived"]["available"], json!({"kind": "exercisable", "quantity": 32_000, "asOf": AS_OF, "explainId": format!("grant:{elena}:{AS_OF}:exercisable")}));
    assert_eq!(r.body["impact"], Value::Null);
    let ok = t.post(&uri, json!({"transaction": {"type": "exercise", "effectiveDate": AS_OF, "grantId": elena, "quantity": 10_000}})).await;
    assert_eq!(ok.body["valid"], true, "{}", ok.text);
    assert_eq!(ok.body["impact"]["sharesAfter"], 10_000);
    assert_eq!(ok.body["impact"]["poolAvailableAfter"], 727_000);
    // Partial draft → required errors; grant draft → vesting preview.
    let pool_id = t.class_id(&nw, "option_pool").await;
    let p = t.post(&uri, json!({"transaction": {"type": "grant_options", "effectiveDate": AS_OF, "poolClassId": pool_id, "quantity": 48_000, "strikePrice": "0.65", "vestingStartDate": AS_OF, "vestingMonths": 48, "cliffMonths": 12, "vestingFrequency": "monthly"}})).await;
    assert_eq!(p.body["errors"][0]["code"], "required");
    assert_eq!(p.body["errors"][0]["pointer"], "/stakeholderId");
    assert_eq!(p.body["derived"]["vestingPreview"]["cliffShares"], 12_000);
    assert_eq!(p.body["derived"]["vestingPreview"]["perPeriodShares"], 1_000);
    assert_eq!(p.body["derived"]["available"]["quantity"], 727_000);
    // Convert prefill and override warning.
    let safe = t.tx_id_by(&nw, "issue_safe", "Bluefin Capital").await;
    let seed_cls = t.class_id(&nw, "preferred").await;
    let c = t.post(&uri, json!({"transaction": {"type": "convert", "effectiveDate": AS_OF, "safeId": safe, "shareClassId": seed_cls, "roundPricePerShare": "2.00", "companyCapitalization": 10_674_342, "sharesOverride": 600_000}})).await;
    assert_eq!(c.body["derived"]["defaultCompanyCapitalization"], 10_674_342);
    assert_eq!(c.body["derived"]["conversionTerm"], "cap");
    assert_eq!(c.body["derived"]["computedShares"], 533_717);
    assert_eq!(c.body["errors"][0]["code"], "conversion_override_deviation");
    assert_eq!(c.body["errors"][0]["severity"], "warning");
    // Malformed → 400; unknown company → 404.
    assert_eq!(t.post(&uri, json!({"nope": 1})).await.status, StatusCode::BAD_REQUEST);
    let r = t.post(&format!("/api/companies/{}/transactions/validate", uuid::Uuid::now_v7()), json!({"transaction": {"type": "exercise"}})).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn export_csv_happy_and_errors(pool: PgPool) {
    let t = setup(pool).await;
    let (nw, _) = t.demo().await;
    let r = t.get(&format!("/api/companies/{nw}/transactions.csv")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.headers.get("content-type").unwrap().to_str().unwrap().starts_with("text/csv"));
    assert!(r.headers.get("content-disposition").unwrap().to_str().unwrap().contains("northwind-robotics_ledger_"));
    let mut lines = r.text.lines();
    assert_eq!(lines.next().unwrap(), tranche_server::ledger::csv_header().join(","));
    assert!(lines.next().unwrap().starts_with("1,2023-02-01,issue_shares,Maya Okafor,,founder,,,Common,4000000,0.0001,400.00,"));
    assert_eq!(r.text.lines().count(), 23);
    assert!(r.text.contains(",issue_safe,Kestrel Angels LLC,") && r.text.contains(",12000000.00,20,"));
    let r = t.get(&format!("/api/companies/{nw}/transactions.csv?status=bogus")).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert_eq!(t.get(&format!("/api/companies/{}/transactions.csv", uuid::Uuid::now_v7())).await.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn get_transaction_happy_and_not_found(pool: PgPool) {
    let t = setup(pool).await;
    let (nw, _) = t.demo().await;
    let priya = t.tx_id_by(&nw, "grant_options", "Priya Nair").await;
    let r = t.get(&format!("/api/companies/{nw}/transactions/{priya}")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["type"], "grant_options");
    assert_eq!(r.body["dependents"][0]["type"], "exercise");
    assert_eq!(r.body["history"].as_array().unwrap().len(), 1);
    assert_eq!(r.body["input"]["strikePrice"], "0.12");
    let r = t.get(&format!("/api/companies/{nw}/transactions/{}", uuid::Uuid::now_v7())).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn correct_transaction_happy_and_errors(pool: PgPool) {
    let t = setup(pool).await;
    let (nw, _) = t.demo().await;
    let noah = t.tx_id_by(&nw, "grant_options", "Noah Williams").await;
    let orig = t.get(&format!("/api/companies/{nw}/transactions/{noah}")).await.body;
    let mut input = orig["input"].clone();
    input["strikePrice"] = json!("0.70");
    let uri = format!("/api/companies/{nw}/transactions/{noah}/correction");
    assert_eq!(t.post(&uri, json!({"transaction": input})).await.status, StatusCode::PRECONDITION_REQUIRED);
    let tag = t.ledger_tag(&nw).await;
    let r = t.post_if(&uri, json!({"reason": "Strike price typo", "transaction": input}), &tag).await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.text);
    assert_eq!(r.body["voided"]["status"], "voided");
    assert_eq!(r.body["voided"]["voidReason"], "Strike price typo");
    assert_eq!(r.body["created"]["replacesTransactionId"], noah);
    let new_id = r.body["created"]["id"].as_str().unwrap().to_string();
    let d = t.get(&format!("/api/companies/{nw}/transactions/{new_id}")).await;
    assert_eq!(d.body["history"].as_array().unwrap().len(), 2);
    assert_eq!(d.body["history"][1]["changedFields"], json!([{"field": "strikePrice", "from": "0.12".replace("0.12", "0.65"), "to": "0.70"}]));
    // 409 dependents (Priya's grant has an exercise), 422 type change, 412 stale.
    let priya = t.tx_id_by(&nw, "grant_options", "Priya Nair").await;
    let pin = t.get(&format!("/api/companies/{nw}/transactions/{priya}")).await.body["input"].clone();
    let tag = t.ledger_tag(&nw).await;
    let r = t.post_if(&format!("/api/companies/{nw}/transactions/{priya}/correction"), json!({"transaction": pin}), &tag).await;
    assert_eq!((r.status, r.code()), (StatusCode::CONFLICT, "void_has_dependents"));
    assert_eq!(r.body["dependents"][0]["type"], "exercise");
    let mut wrong = input.clone();
    wrong["type"] = json!("issue_shares");
    let r = t.post_if(&format!("/api/companies/{nw}/transactions/{new_id}/correction"), json!({"transaction": wrong}), &tag).await;
    assert_eq!(r.err_codes(), vec!["invalid_format"]);
    let r = t.post_if(&format!("/api/companies/{nw}/transactions/{new_id}/correction"), json!({"transaction": input}), "\"1\"").await;
    assert_eq!(r.status, StatusCode::PRECONDITION_FAILED);
    let r = t.post_if(&format!("/api/companies/{nw}/transactions/{}/correction", uuid::Uuid::now_v7()), json!({"transaction": input}), &tag).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn void_transaction_happy_and_errors(pool: PgPool) {
    let t = setup(pool).await;
    let (nw, _) = t.demo().await;
    let bluefin = t.tx_id_by(&nw, "issue_safe", "Bluefin Capital").await;
    let uri = format!("/api/companies/{nw}/transactions/{bluefin}/void");
    let tag = t.ledger_tag(&nw).await;
    let r = t.post_if(&uri, json!({"reason": "x"}), &tag).await;
    assert_eq!(r.err_codes(), vec!["out_of_range"]);
    assert_eq!(t.post(&uri, json!({"reason": "Entered twice"})).await.status, StatusCode::PRECONDITION_REQUIRED);
    let r = t.post_if(&uri, json!({"reason": "Entered twice"}), &tag).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.body["transaction"]["status"], "voided");
    assert_eq!(r.body["transaction"]["voidedBy"]["displayName"], "admin (test)");
    let ct = t.get(&format!("/api/companies/{nw}/cap-table?asOf={AS_OF}")).await;
    assert_eq!(ct.body["totals"]["safePrincipal"], "0.00");
    // Voiding the Kestrel SAFE (converted) is blocked by its conversion; the seed issuance is not.
    let kestrel = t.tx_id_by(&nw, "issue_safe", "Kestrel Angels LLC").await;
    let tag = t.ledger_tag(&nw).await;
    let r = t.post_if(&format!("/api/companies/{nw}/transactions/{kestrel}/void"), json!({"reason": "Testing dependents"}), &tag).await;
    assert_eq!((r.status, r.code()), (StatusCode::CONFLICT, "void_has_dependents"));
    assert_eq!(r.body["dependents"][0]["type"], "convert");
    // Voiding the founder issuance would make a later transfer-free ledger fine, but the pool claim
    // check still holds; voiding twice is rejected.
    let r = t.post_if(&uri, json!({"reason": "Again"}), &t.ledger_tag(&nw).await).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn list_grants_happy_and_errors(pool: PgPool) {
    let t = setup(pool).await;
    let (nw, _) = t.demo().await;
    let elena = t.holder_id(&nw, "Elena Petrova").await;
    let r = t.get(&format!("/api/companies/{nw}/grants?asOf={AS_OF}&stakeholderId={elena}&include=schedule")).await;
    assert_eq!(r.status, StatusCode::OK);
    let g = &r.body["items"][0];
    assert_eq!((g["vested"].as_i64(), g["exercisable"].as_i64(), g["unvested"].as_i64(), g["status"].as_str()), (Some(32_000), Some(32_000), Some(16_000), Some("outstanding")));
    assert_eq!(g["strikePrice"], "0.420000");
    assert_eq!(g["underlyingClass"]["name"], "Common");
    let sched = g["schedule"].as_array().unwrap();
    assert!(sched.contains(&json!({"date": "2025-03-01", "vested": 12_000})));
    assert!(sched.contains(&json!({"date": "2026-11-01", "vested": 32_000})));
    assert_eq!(sched.last().unwrap(), &json!({"date": "2028-03-01", "vested": 48_000}));
    let all = t.get(&format!("/api/companies/{nw}/grants?asOf={AS_OF}")).await;
    assert_eq!(all.body["total"], 13);
    let out = t.get(&format!("/api/companies/{nw}/grants?asOf={AS_OF}&status=outstanding")).await;
    assert_eq!(out.body["total"], 13);
    let hannah = all.body["items"].as_array().unwrap().iter().find(|g| g["stakeholder"]["name"] == "Hannah Fischer").unwrap().clone();
    assert_eq!((hannah["cancelled"].as_i64(), hannah["outstanding"].as_i64()), (Some(40_000), Some(20_000)));
    assert_eq!(t.get(&format!("/api/companies/{nw}/grants?status=vested")).await.status, StatusCode::BAD_REQUEST);
    assert_eq!(t.get(&format!("/api/companies/{}/grants", uuid::Uuid::now_v7())).await.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn list_safes_happy_and_errors(pool: PgPool) {
    let t = setup(pool).await;
    let (nw, _) = t.demo().await;
    let r = t.get(&format!("/api/companies/{nw}/safes?asOf={AS_OF}&status=outstanding")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["total"], 1);
    let s = &r.body["items"][0];
    assert_eq!((s["stakeholder"]["name"].as_str(), s["principal"].as_str(), s["valuationCap"].as_str()), (Some("Bluefin Capital"), Some("1000000.00"), Some("20000000.00")));
    assert_eq!(s["estimate"], json!({"asOf": AS_OF, "shares": 533_717, "ownership": "0.0500000000"}));
    let c = t.get(&format!("/api/companies/{nw}/safes?status=converted")).await;
    assert_eq!(c.body["items"][0]["conversion"]["conversionPrice"], "1.280000");
    assert_eq!(c.body["items"][0]["conversion"]["shares"], 390_625);
    assert_eq!(c.body["items"][0]["discount"], "0.2");
    assert_eq!(t.get(&format!("/api/companies/{nw}/safes?asOf=yesterday")).await.status, StatusCode::BAD_REQUEST);
    assert_eq!(t.get(&format!("/api/companies/{}/safes", uuid::Uuid::now_v7())).await.status, StatusCode::NOT_FOUND);
}

// ------------------------------------------------------------------ stakeholders (21–25)

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn list_stakeholders_happy_and_errors(pool: PgPool) {
    let t = setup(pool).await;
    let (nw, _) = t.demo().await;
    let r = t.get(&format!("/api/companies/{nw}/stakeholders?limit=5")).await;
    assert_eq!((r.status, r.body["total"].as_i64()), (StatusCode::OK, Some(18)));
    assert_eq!(r.body["items"][0]["name"], "Aisha Bello");
    let next = r.body["nextCursor"].as_str().unwrap();
    let r2 = t.get(&format!("/api/companies/{nw}/stakeholders?limit=5&cursor={next}")).await;
    assert_eq!(r2.body["items"][0]["name"], "Grace Kim");
    let f = t.get(&format!("/api/companies/{nw}/stakeholders?kind=founder")).await;
    assert_eq!(f.body["total"], 2);
    let q = t.get(&format!("/api/companies/{nw}/stakeholders?q=EMP-0003")).await;
    assert_eq!(q.body["items"][0]["name"], "Priya Nair");
    assert_eq!(q.body["items"][0]["hasTransactions"], true);
    assert_eq!(q.body["items"][0]["lastActivityDate"], "2025-11-03");
    assert_eq!(t.get(&format!("/api/companies/{nw}/stakeholders?limit=0")).await.status, StatusCode::BAD_REQUEST);
    assert_eq!(t.get(&format!("/api/companies/{nw}/stakeholders?kind=founder&cursor={next}")).await.code(), "cursor_invalid");
    assert_eq!(t.get(&format!("/api/companies/{}/stakeholders", uuid::Uuid::now_v7())).await.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn create_stakeholder_happy_and_errors(pool: PgPool) {
    let t = setup(pool).await;
    let (nw, _) = t.demo().await;
    let uri = format!("/api/companies/{nw}/stakeholders");
    let r = t.post(&uri, json!({"name": "Noor Haddad", "kind": "employee", "email": "noor@northwind.example", "externalId": "EMP-0099"})).await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.text);
    assert_eq!((r.body["hasTransactions"].as_bool(), r.body["externalId"].as_str()), (Some(false), Some("EMP-0099")));
    let r = t.post(&uri, json!({"name": "Dup", "kind": "employee", "externalId": "EMP-0003"})).await;
    assert_eq!(r.err_codes(), vec!["external_id_taken"]);
    assert_eq!(r.body["errors"][0]["params"]["name"], "Priya Nair");
    let r = t.post(&uri, json!({"name": "", "kind": "pirate", "email": "nope"})).await;
    assert_eq!(r.err_codes(), vec!["required", "invalid_format", "invalid_format"]);
    assert_eq!(t.post(&format!("/api/companies/{}/stakeholders", uuid::Uuid::now_v7()), json!({"name": "x", "kind": "entity"})).await.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn get_stakeholder_happy_and_not_found(pool: PgPool) {
    let t = setup(pool).await;
    let (nw, _) = t.demo().await;
    let priya = t.holder_id(&nw, "Priya Nair").await;
    let r = t.get(&format!("/api/companies/{nw}/stakeholders/{priya}")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["illustrativeValue"], json!({"amount": "240000.00", "pricePerShare": "1.600000", "source": "Series Seed Preferred, 14 Mar 2025"}));
    assert_eq!(r.body["holdings"][0]["shares"], 20_000);
    assert_eq!(r.body["holdings"][0]["costBasis"], "2400.00");
    assert_eq!(r.body["holdings"][0]["lots"][0]["pricePerShare"], "0.120000");
    assert_eq!(t.get(&format!("/api/companies/{nw}/stakeholders/{}", uuid::Uuid::now_v7())).await.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn update_stakeholder_happy_and_errors(pool: PgPool) {
    let t = setup(pool).await;
    let (nw, _) = t.demo().await;
    let priya = t.holder_id(&nw, "Priya Nair").await;
    let before = t.get(&format!("/api/companies/{nw}")).await.body;
    let r = t.send(Method::PATCH, &format!("/api/companies/{nw}/stakeholders/{priya}"), Some(json!({"email": "priya.nair@northwind.example", "name": "Priya N. Nair"})), &[]).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.body["name"], "Priya N. Nair");
    let after = t.get(&format!("/api/companies/{nw}")).await.body;
    assert_eq!(after["ledgerVersion"], before["ledgerVersion"]);
    assert_eq!(after["dataVersion"].as_i64().unwrap(), before["dataVersion"].as_i64().unwrap() + 1);
    let r = t.send(Method::PATCH, &format!("/api/companies/{nw}/stakeholders/{priya}"), Some(json!({})), &[]).await;
    assert_eq!(r.err_codes(), vec!["required"]);
    let r = t.send(Method::PATCH, &format!("/api/companies/{nw}/stakeholders/{priya}"), Some(json!({"email": "bad"})), &[]).await;
    assert_eq!(r.err_codes(), vec!["invalid_format"]);
    let r = t.send(Method::PATCH, &format!("/api/companies/{nw}/stakeholders/{}", uuid::Uuid::now_v7()), Some(json!({"name": "x"})), &[]).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn delete_stakeholder_happy_and_conflict(pool: PgPool) {
    let t = setup(pool).await;
    let (nw, _) = t.demo().await;
    let id = t.new_holder(&nw, "Temp Person", "entity").await;
    assert_eq!(t.send(Method::DELETE, &format!("/api/companies/{nw}/stakeholders/{id}"), None, &[]).await.status, StatusCode::NO_CONTENT);
    let maya = t.holder_id(&nw, "Maya Okafor").await;
    let r = t.send(Method::DELETE, &format!("/api/companies/{nw}/stakeholders/{maya}"), None, &[]).await;
    assert_eq!((r.status, r.code()), (StatusCode::CONFLICT, "stakeholder_has_transactions"));
    assert_eq!(t.send(Method::DELETE, &format!("/api/companies/{nw}/stakeholders/{id}"), None, &[]).await.status, StatusCode::NOT_FOUND);
}

// ------------------------------------------------------------------ share classes (26–29)

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn list_share_classes_happy_and_not_found(pool: PgPool) {
    let t = setup(pool).await;
    let (nw, _) = t.demo().await;
    let items = t.classes(&nw).await;
    let kinds: Vec<&str> = items.iter().map(|c| c["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, vec!["common", "preferred", "option_pool"]);
    assert_eq!(items[1]["originalIssuePrice"], "1.600000");
    assert_eq!(items[1]["liquidationMultiple"], "1");
    assert_eq!(items[1]["stats"], json!({"issued": 1_640_625, "liquidationPreference": "2625000.00", "usedByTransactionCount": 2, "reserved": null}));
    assert_eq!(items[2]["stats"]["usedByTransactionCount"], 15);
    assert_eq!(t.get(&format!("/api/companies/{}/share-classes", uuid::Uuid::now_v7())).await.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn create_share_class_happy_and_errors(pool: PgPool) {
    let t = setup(pool).await;
    let cid = t.small_company("Classy Co").await;
    let uri = format!("/api/companies/{cid}/share-classes");
    let body = json!({"name": "Series Seed Preferred", "kind": "preferred", "authorized": 2_000_000, "originalIssuePrice": "1.60", "seniority": 1, "participation": "capped", "participationCapMultiple": "3"});
    assert_eq!(t.post(&uri, body.clone()).await.status, StatusCode::PRECONDITION_REQUIRED);
    let r = t.post_if(&uri, body.clone(), &t.ledger_tag(&cid).await).await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.text);
    assert_eq!((r.body["liquidationMultiple"].as_str(), r.body["conversionRatio"].as_str(), r.body["participationCapMultiple"].as_str()), (Some("1"), Some("1"), Some("3")));
    assert_eq!(r.etag(), "\"2\"");
    let common = t.class_id(&cid, "common").await;
    let r = t.post_if(&uri, json!({"name": "2026 Plan", "kind": "option_pool", "underlyingClassId": common, "initialReserve": 250_000, "reserveDate": "2024-06-01"}), "\"2\"").await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.text);
    assert_eq!(r.body["stats"]["reserved"], 250_000);
    let r = t.post_if(&uri, json!({"name": "Bad", "kind": "preferred", "authorized": 10, "originalIssuePrice": "1", "seniority": 1, "liquidationMultiple": "2", "participation": "capped", "participationCapMultiple": "1.5"}), "\"3\"").await;
    assert_eq!(r.err_codes(), vec!["participation_cap_too_low"]);
    let r = t.post_if(&uri, json!({"name": "series seed preferred", "kind": "common", "authorized": 5}), "\"3\"").await;
    assert_eq!(r.err_codes(), vec!["name_taken"]);
    let r = t.post_if(&uri, json!({"name": "Huge Pool", "kind": "option_pool", "underlyingClassId": common, "initialReserve": 9_000_000}), "\"3\"").await;
    assert_eq!(r.err_codes(), vec!["pool_exceeds_authorized"]);
    assert_eq!(r.body["errors"][0]["pointer"], "/initialReserve");
    assert_eq!(t.post_if(&uri, body, "\"1\"").await.status, StatusCode::PRECONDITION_FAILED);
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn update_share_class_happy_and_errors(pool: PgPool) {
    let t = setup(pool).await;
    let (nw, _) = t.demo().await;
    let seed = t.class_id(&nw, "preferred").await;
    let uri = format!("/api/companies/{nw}/share-classes/{seed}");
    let tag = t.ledger_tag(&nw).await;
    let r = t.send(Method::PATCH, &uri, Some(json!({"participation": "capped", "participationCapMultiple": "3"})), &[("if-match", &tag)]).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.body["participation"], "capped");
    // The saved scenario goes stale after a term edit.
    let sc = t.get(&format!("/api/companies/{nw}/scenarios")).await;
    assert_eq!(sc.body["items"][0]["stale"], true);
    let tag = r.etag();
    let r = t.send(Method::PATCH, &uri, Some(json!({"authorized": 1_000_000})), &[("if-match", &tag)]).await;
    assert_eq!(r.err_codes(), vec!["authorized_below_issued"]);
    let r = t.send(Method::PATCH, &uri, Some(json!({"name": "X"})), &[("if-match", "\"1\"")]).await;
    assert_eq!(r.code(), "ledger_conflict");
    assert_eq!(t.send(Method::PATCH, &uri, Some(json!({"name": "X"})), &[]).await.status, StatusCode::PRECONDITION_REQUIRED);
    let r = t.send(Method::PATCH, &format!("/api/companies/{nw}/share-classes/{}", uuid::Uuid::now_v7()), Some(json!({"name": "X"})), &[("if-match", &tag)]).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn delete_share_class_happy_and_conflict(pool: PgPool) {
    let t = setup(pool).await;
    let cid = t.small_company("Delete Co").await;
    let r = t.post_if(&format!("/api/companies/{cid}/share-classes"), json!({"name": "Unused", "kind": "common", "authorized": 100}), "\"1\"").await;
    let unused = r.body["id"].as_str().unwrap().to_string();
    assert_eq!(t.send(Method::DELETE, &format!("/api/companies/{cid}/share-classes/{unused}"), None, &[]).await.status, StatusCode::NO_CONTENT);
    let common = t.class_id(&cid, "common").await;
    let r = t.send(Method::DELETE, &format!("/api/companies/{cid}/share-classes/{common}"), None, &[]).await;
    assert_eq!((r.status, r.code()), (StatusCode::CONFLICT, "class_in_use"));
    assert_eq!(r.body["params"]["count"], 1);
    assert_eq!(t.send(Method::DELETE, &format!("/api/companies/{cid}/share-classes/{unused}"), None, &[]).await.status, StatusCode::NOT_FOUND);
}

// ------------------------------------------------------------------ modeling (30–35)

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn list_scenarios_happy_and_not_found(pool: PgPool) {
    let t = setup(pool).await;
    let (nw, _) = t.demo().await;
    let r = t.get(&format!("/api/companies/{nw}/scenarios")).await;
    assert_eq!(r.status, StatusCode::OK);
    let s = &r.body["items"][0];
    assert_eq!((s["name"].as_str(), s["preMoney"].as_str(), s["raise"].as_str(), s["postMoney"].as_str(), s["poolMode"].as_str(), s["stale"].as_bool()), (Some("Series A — lead $6M"), Some("24000000.00"), Some("6000000.00"), Some("30000000.00"), Some("pre"), Some(false)));
    assert_eq!(t.get(&format!("/api/companies/{}/scenarios", uuid::Uuid::now_v7())).await.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn create_scenario_defaults_duplicate_and_errors(pool: PgPool) {
    let t = setup(pool).await;
    let (nw, _) = t.demo().await;
    let uri = format!("/api/companies/{nw}/scenarios");
    let r = t.send(Method::POST, &uri, None, &[]).await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.text);
    assert!(r.body["name"].as_str().unwrap().starts_with("Series A — "));
    assert_eq!(r.etag(), "\"1\"");
    assert_eq!(r.body["inputs"]["preMoney"], "10000000.00");
    assert_eq!(r.body["inputs"]["investors"][0]["name"], "New investor");
    assert_eq!(r.body["inputs"]["safes"].as_array().unwrap().len(), 1);
    assert!(r.body["result"]["pricePerShare"].is_string());
    let src = r.body["id"].as_str().unwrap();
    let d = t.post(&uri, json!({"sourceScenarioId": src})).await;
    assert_eq!(d.status, StatusCode::CREATED);
    assert!(d.body["name"].as_str().unwrap().ends_with("(copy)"));
    let r = t.post(&uri, json!({"name": "series a — lead $6m"})).await;
    assert_eq!(r.err_codes(), vec!["name_taken"]);
    let mut bad = d.body["inputs"].clone();
    bad["pool"]["targetAvailable"] = json!("0.5");
    bad["preMoney"] = json!("1000000.00");
    let r = t.post(&uri, json!({"name": "Infeasible", "inputs": bad})).await;
    assert_eq!((r.status, r.code()), (StatusCode::UNPROCESSABLE_ENTITY, "engine_infeasible"));
    assert_eq!(r.body["errors"][0]["code"], "pool_target_infeasible");
    assert_eq!(r.body["errors"][0]["pointer"], "/inputs/pool/targetAvailable");
    assert_eq!(t.post(&format!("/api/companies/{}/scenarios", uuid::Uuid::now_v7()), json!({})).await.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn get_scenario_golden_and_not_found(pool: PgPool) {
    let t = setup(pool).await;
    let (nw, _) = t.demo().await;
    let list = t.get(&format!("/api/companies/{nw}/scenarios")).await;
    let id = list.body["items"][0]["id"].as_str().unwrap();
    let r = t.get(&format!("/api/companies/{nw}/scenarios/{id}")).await;
    assert_eq!(r.status, StatusCode::OK);
    let res = &r.body["result"];
    // Invariants of the saved result (domain-math §3.4).
    let rows = res["rows"].as_array().unwrap();
    let after: i64 = rows.iter().map(|x| x["sharesAfter"].as_i64().unwrap()).sum();
    assert_eq!(after, res["fdPost"].as_i64().unwrap());
    assert_eq!(res["fdPre"].as_i64().unwrap() + res["investors"][0]["shares"].as_i64().unwrap(), res["fdPost"].as_i64().unwrap());
    assert_eq!(res["safes"][0]["term"], "cap");
    assert!(res["postPoolPct"].as_str().unwrap().starts_with("0.1000000"));
    let maya = rows.iter().find(|x| x["label"] == "Maya Okafor").unwrap();
    assert_eq!(maya["fdPctBefore"], "0.3944530046");
    let steps: Vec<&str> = res["trace"].as_array().unwrap().iter().map(|s| s["id"].as_str().unwrap()).collect();
    for s in ["base_os", "c0", "safe_iter_0", "k_capitalization", "pool_topup", "fd_pre", "pps", "new_shares_lead", "fd_post", "post_pool_pct"] {
        assert!(steps.contains(&s), "missing {s}");
    }
    assert_eq!(t.get(&format!("/api/companies/{nw}/scenarios/{}", uuid::Uuid::now_v7())).await.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn save_scenario_happy_and_errors(pool: PgPool) {
    let t = setup(pool).await;
    let (nw, _) = t.demo().await;
    let id = t.get(&format!("/api/companies/{nw}/scenarios")).await.body["items"][0]["id"].as_str().unwrap().to_string();
    let uri = format!("/api/companies/{nw}/scenarios/{id}");
    let cur = t.get(&uri).await;
    let mut inputs = cur.body["inputs"].clone();
    inputs["preMoney"] = json!("20000000");
    inputs["pool"]["mode"] = json!("post");
    let body = json!({"name": "Series A — lead $6M", "baseAsOf": AS_OF, "inputs": inputs});
    assert_eq!(t.send(Method::PUT, &uri, Some(body.clone()), &[]).await.status, StatusCode::PRECONDITION_REQUIRED);
    let r = t.send(Method::PUT, &uri, Some(body.clone()), &[("if-match", "\"1\"")]).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!((r.body["revision"].as_i64(), r.body["inputs"]["preMoney"].as_str(), r.body["poolMode"].as_str()), (Some(2), Some("20000000.00"), Some("post")));
    assert_eq!(r.etag(), "\"2\"");
    let r = t.send(Method::PUT, &uri, Some(body.clone()), &[("if-match", "\"1\"")]).await;
    assert_eq!((r.status, r.code()), (StatusCode::PRECONDITION_FAILED, "scenario_conflict"));
    assert_eq!(r.body["currentVersion"], 2);
    let mut bad = body.clone();
    bad["inputs"]["investors"] = json!([]);
    bad["inputs"]["preMoney"] = json!("abc");
    let r = t.send(Method::PUT, &uri, Some(bad), &[("if-match", "\"2\"")]).await;
    assert_eq!(r.err_codes(), vec!["invalid_format", "out_of_range"]);
    assert_eq!(r.body["errors"][0]["pointer"], "/inputs/preMoney");
    let r = t.send(Method::PUT, &format!("/api/companies/{nw}/scenarios/{}", uuid::Uuid::now_v7()), Some(body), &[("if-match", "\"1\"")]).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn delete_scenario_happy_and_not_found(pool: PgPool) {
    let t = setup(pool).await;
    let (nw, _) = t.demo().await;
    let id = t.get(&format!("/api/companies/{nw}/scenarios")).await.body["items"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(t.send(Method::DELETE, &format!("/api/companies/{nw}/scenarios/{id}"), None, &[]).await.status, StatusCode::NO_CONTENT);
    assert_eq!(t.send(Method::DELETE, &format!("/api/companies/{nw}/scenarios/{id}"), None, &[]).await.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn waterfall_happy_scenario_and_errors(pool: PgPool) {
    let t = setup(pool).await;
    let (nw, _) = t.demo().await;
    let uri = format!("/api/companies/{nw}/waterfall?asOf={AS_OF}&exitValue=45000000.00");
    let r = t.get(&uri).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let b = &r.body;
    assert_eq!((b["netProceeds"].as_str(), b["totalPreference"].as_str(), b["optionsTreatment"].as_str()), (Some("45000000.00"), Some("3625000.00"), Some("all_outstanding")));
    let total: i64 = b["holders"].as_array().unwrap().iter().map(|h| (h["total"].as_str().unwrap().parse::<f64>().unwrap() * 100.0).round() as i64).sum();
    assert_eq!(total, 4_500_000_000);
    let seed = b["classes"].as_array().unwrap().iter().find(|c| c["name"] == "Series Seed Preferred").unwrap();
    assert_eq!((seed["takes"].as_str(), seed["conversionThreshold"].as_str()), (Some("converts"), Some("1.600000")));
    assert_eq!(b["notes"].as_array().unwrap().len(), 1);
    let harbor = b["holders"].as_array().unwrap().iter().find(|h| h["name"] == "Harbor Lane Ventures").unwrap();
    assert_eq!((harbor["invested"].as_str(), harbor["lines"][0]["takes"].as_str()), (Some("2000000.00"), Some("converts")));
    let bps = b["breakpoints"].as_array().unwrap();
    assert_eq!(bps[0]["exitValue"], "0.00");
    assert!(bps.iter().any(|p| p["labels"].as_array().unwrap().iter().any(|l| l == "Series Seed Preferred converts to common")));
    // Scenario base.
    let sid = t.get(&format!("/api/companies/{nw}/scenarios")).await.body["items"][0]["id"].as_str().unwrap().to_string();
    let s = t.get(&format!("/api/companies/{nw}/waterfall?scenarioId={sid}&exitValue=100000000&options=vested_only")).await;
    assert_eq!(s.status, StatusCode::OK, "{}", s.text);
    assert_eq!(s.body["basis"]["kind"], "scenario");
    assert!(s.body["classes"].as_array().unwrap().iter().any(|c| c["key"] == format!("scenario:{sid}:class")));
    assert!(s.body["holders"].as_array().unwrap().iter().any(|h| h["key"] == "new:lead"));
    assert_eq!(s.body["notes"].as_array().unwrap().len(), 0);
    // Errors.
    assert_eq!(t.get(&format!("/api/companies/{nw}/waterfall")).await.code(), "bad_request");
    let e = t.get(&format!("/api/companies/{nw}/waterfall?exitValue=100&expenses=200")).await;
    assert_eq!((e.status, e.err_codes()), (StatusCode::UNPROCESSABLE_ENTITY, vec!["expenses_exceed_exit_value".to_string()]));
    assert_eq!(t.get(&format!("/api/companies/{nw}/waterfall?exitValue=100&scenarioId={}", uuid::Uuid::now_v7())).await.status, StatusCode::NOT_FOUND);
}

// ------------------------------------------------------------------ explain (36)

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn explain_happy_and_errors(pool: PgPool) {
    let t = setup(pool).await;
    let (nw, _) = t.demo().await;
    let maya = t.holder_id(&nw, "Maya Okafor").await;
    let id = format!("captable:{AS_OF}:holder:{maya}:fdPct");
    let r = t.get(&format!("/api/companies/{nw}/explain?id={id}")).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.body["result"], json!({"value": "0.3944530046", "unit": "ratio"}));
    assert_eq!(r.body["title"], "Fully diluted ownership — Maya Okafor");
    assert_eq!(r.body["stale"], false);
    let last = r.body["steps"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(last["substituted"], "4,000,000 ÷ 10,140,625 = 0.3944530046");
    let elena = t.tx_id_by(&nw, "grant_options", "Elena Petrova").await;
    let g = t.get(&format!("/api/companies/{nw}/explain?id=grant:{elena}:{AS_OF}:exercisable")).await;
    assert_eq!(g.body["result"]["value"], "32000");
    let k = t.get(&format!("/api/companies/{nw}/explain?id=captable:{AS_OF}:total:fdShares")).await;
    assert_eq!(k.body["result"]["value"], "10140625");
    let p = t.get(&format!("/api/companies/{nw}/explain?id=captable:{AS_OF}:lastPricePerShare")).await;
    assert_eq!(p.body["result"], json!({"value": "1.600000", "unit": "price"}));
    let sid = t.get(&format!("/api/companies/{nw}/scenarios")).await.body["items"][0]["id"].as_str().unwrap().to_string();
    let s = t.get(&format!("/api/companies/{nw}/explain?id=scenario:{sid}:pps")).await;
    assert_eq!(s.body["result"]["unit"], "price");
    let w = t.get(&format!("/api/companies/{nw}/explain?id=waterfall:current@{AS_OF}:45000000.00:0.00:all_outstanding:common_value_per_share")).await;
    assert_eq!(w.status, StatusCode::OK, "{}", w.text);
    let bp = t.get(&format!("/api/companies/{nw}/explain?id=breakpoint:current@{AS_OF}:all_outstanding:1")).await;
    assert_eq!(bp.status, StatusCode::OK);
    assert_eq!(t.get(&format!("/api/companies/{nw}/explain?id=nonsense:1")).await.status, StatusCode::NOT_FOUND);
    assert_eq!(t.get(&format!("/api/companies/{nw}/explain")).await.status, StatusCode::BAD_REQUEST);
}

// ------------------------------------------------------------------ import (37–40)

const CSV: &str = "Date,Type,Holder,Class,Shares,Price,Grant,Ref,Note\n\
02/01/2024,issue_shares,Maya Okafor,Common,4000000,0.0001,,,Founder stock\n\
02/01/2024,issue_shares,Daniel Reyes,Common,3000000,0.0001,,,Founder stock\n\
03/15/2024,authorize_pool,,Plan,1000000,,,,\n\
04/01/2024,grant_options,Priya Nair,Plan,48000,0.12,,g1,\n\
05/01/2025,exercise,Priya Nair,,12000,,g1,,\n";

fn mapping() -> Value {
    json!({
        "mapping": [
            {"columnIndex": 0, "field": "date"}, {"columnIndex": 1, "field": "type"}, {"columnIndex": 2, "field": "stakeholder"},
            {"columnIndex": 3, "field": "share_class"}, {"columnIndex": 4, "field": "quantity"}, {"columnIndex": 5, "field": "price_per_share"},
            {"columnIndex": 6, "field": "grant_ref"}, {"columnIndex": 7, "field": "ref"}, {"columnIndex": 8, "field": "note"}
        ],
        "dateFormat": "MM/DD/YYYY", "createStakeholders": true, "createShareClasses": true
    })
}

async fn import_company(t: &T) -> String {
    let r = t.post("/api/companies", json!({"name": "Import Co", "incorporationDate": "2024-01-01", "commonClass": {"authorized": 10_000_000}})).await;
    r.body["id"].as_str().unwrap().to_string()
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn upload_import_happy_and_errors(pool: PgPool) {
    let t = setup(pool).await;
    let cid = import_company(&t).await;
    let r = t.upload(&cid, "ledger.csv", CSV.as_bytes()).await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.text);
    assert_eq!((r.body["rowCount"].as_i64(), r.body["fileName"].as_str()), (Some(5), Some("ledger.csv")));
    assert_eq!(r.body["columns"][2]["suggestedField"], "stakeholder");
    assert_eq!(r.body["columns"][4]["suggestedField"], "quantity");
    assert_eq!(r.body["columns"][0]["samples"], json!(["02/01/2024", "02/01/2024", "03/15/2024"]));
    assert_eq!(r.body["dateFormat"], json!({"detected": "MM/DD/YYYY", "ambiguous": false}));
    let r = t.upload(&cid, "bad.csv", &[0xff, 0xfe, 0xfd]).await;
    assert_eq!((r.status, r.err_codes()), (StatusCode::UNPROCESSABLE_ENTITY, vec!["not_utf8".to_string()]));
    assert_eq!(t.upload(&cid, "empty.csv", b"a,b\n").await.err_codes(), vec!["file_empty"]);
    let big = vec![b'a'; 10 * 1024 * 1024 + 10];
    let r = t.upload(&cid, "big.csv", &big).await;
    assert_eq!((r.status, r.code()), (StatusCode::PAYLOAD_TOO_LARGE, "file_too_large"));
    assert_eq!(t.upload(&uuid::Uuid::now_v7().to_string(), "x.csv", CSV.as_bytes()).await.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn validate_import_happy_and_errors(pool: PgPool) {
    let t = setup(pool).await;
    let cid = import_company(&t).await;
    let bad_csv = format!("{CSV}06/01/2025,exercise,Priya Nair,,50000,,g1,,\n");
    let iid = t.upload(&cid, "ledger.csv", bad_csv.as_bytes()).await.body["importId"].as_str().unwrap().to_string();
    let uri = format!("/api/companies/{cid}/imports/{iid}/validate");
    let r = t.post(&uri, mapping()).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.body["summary"]["okRows"], 5);
    assert_eq!(r.body["summary"]["errorRows"], 1);
    assert_eq!(r.body["summary"]["newStakeholders"], json!(["Maya Okafor", "Daniel Reyes", "Priya Nair"]));
    assert_eq!(r.body["summary"]["newShareClasses"], json!(["Plan"]));
    let issue = &r.body["issues"][0];
    assert_eq!((issue["line"].as_i64(), issue["column"].as_str(), issue["code"].as_str()), (Some(7), Some("Shares"), Some("exceeds_vested")));
    assert_eq!(r.body["preview"]["fdSharesBefore"], 0);
    assert_eq!(r.body["preview"]["fdSharesAfter"], 8_000_000);
    let mut dup = mapping();
    dup["mapping"][1]["field"] = json!("date");
    let r = t.post(&uri, dup).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(r.err_codes().contains(&"mapping_duplicate".to_string()));
    assert_eq!(t.post(&format!("/api/companies/{cid}/imports/{}/validate", uuid::Uuid::now_v7()), mapping()).await.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn commit_import_happy_idempotent_and_errors(pool: PgPool) {
    let t = setup(pool).await;
    let cid = import_company(&t).await;
    let iid = t.upload(&cid, "ledger.csv", CSV.as_bytes()).await.body["importId"].as_str().unwrap().to_string();
    let uri = format!("/api/companies/{cid}/imports/{iid}/commit");
    let key = ("idempotency-key", "7d1e2c8a-4b0f-4f5e");
    // Not validated yet → 409.
    let r = t.send(Method::POST, &uri, None, &[("if-match", "\"0\""), key]).await;
    assert_eq!((r.status, r.code()), (StatusCode::CONFLICT, "import_not_validated"));
    let v = t.post(&format!("/api/companies/{cid}/imports/{iid}/validate"), mapping()).await;
    assert_eq!(v.body["summary"]["errorRows"], 0, "{}", v.text);
    let tag = v.etag();
    assert_eq!(t.send(Method::POST, &uri, None, &[("if-match", &tag)]).await.status, StatusCode::PRECONDITION_REQUIRED);
    assert_eq!(t.send(Method::POST, &uri, None, &[("if-match", "\"99\""), key]).await.status, StatusCode::PRECONDITION_FAILED);
    let r = t.send(Method::POST, &uri, None, &[("if-match", &tag), key]).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!((r.body["createdTransactions"].as_i64(), r.body["createdStakeholders"].as_i64(), r.body["createdShareClasses"].as_i64(), r.body["firstSeq"].as_i64(), r.body["lastSeq"].as_i64()), (Some(5), Some(3), Some(1), Some(1), Some(5)));
    // Retrying with the same key replays the result.
    let again = t.send(Method::POST, &uri, None, &[("if-match", &tag), key]).await;
    assert_eq!((again.status, again.body["committedAt"].clone()), (StatusCode::OK, r.body["committedAt"].clone()));
    let other = t.send(Method::POST, &uri, None, &[("if-match", &tag), ("idempotency-key", "another-key-123")]).await;
    assert_eq!(other.code(), "import_already_committed");
    let ct = t.get(&format!("/api/companies/{cid}/cap-table?asOf={AS_OF}")).await;
    assert_eq!(ct.body["totals"]["outstandingShares"], 7_012_000);
    let txs = t.get(&format!("/api/companies/{cid}/transactions?importId={iid}")).await;
    assert_eq!(txs.body["total"], 5);
    // An import with errors can't be committed.
    let bad = format!("{CSV}06/01/2025,exercise,Priya Nair,,50000,,g1,,\n");
    let iid2 = t.upload(&cid, "bad.csv", bad.as_bytes()).await.body["importId"].as_str().unwrap().to_string();
    let v2 = t.post(&format!("/api/companies/{cid}/imports/{iid2}/validate"), mapping()).await;
    let r = t.send(Method::POST, &format!("/api/companies/{cid}/imports/{iid2}/commit"), None, &[("if-match", &v2.etag()), ("idempotency-key", "third-key-123")]).await;
    assert_eq!(r.code(), "import_has_errors");
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn undo_import_happy_and_errors(pool: PgPool) {
    let t = setup(pool).await;
    let cid = import_company(&t).await;
    let iid = t.upload(&cid, "ledger.csv", CSV.as_bytes()).await.body["importId"].as_str().unwrap().to_string();
    let uri = format!("/api/companies/{cid}/imports/{iid}/undo");
    let r = t.send(Method::POST, &uri, None, &[("if-match", &t.ledger_tag(&cid).await)]).await;
    assert_eq!((r.status, r.code()), (StatusCode::CONFLICT, "import_not_validated"));
    let v = t.post(&format!("/api/companies/{cid}/imports/{iid}/validate"), mapping()).await;
    let c = t.send(Method::POST, &format!("/api/companies/{cid}/imports/{iid}/commit"), None, &[("if-match", &v.etag()), ("idempotency-key", "undo-test-key")]).await;
    assert_eq!(c.status, StatusCode::OK, "{}", c.text);
    assert_eq!(t.send(Method::POST, &uri, None, &[]).await.status, StatusCode::PRECONDITION_REQUIRED);
    // A later exercise outside the import depends on the imported grant → 409.
    let grant = t.get(&format!("/api/companies/{cid}/grants")).await.body["items"][0]["id"].as_str().unwrap().to_string();
    let ex = t.tx(&cid, json!({"type": "exercise", "effectiveDate": "2025-06-01", "grantId": grant, "quantity": 1000})).await;
    let r = t.send(Method::POST, &uri, None, &[("if-match", &t.ledger_tag(&cid).await)]).await;
    assert_eq!((r.status, r.code()), (StatusCode::CONFLICT, "void_has_dependents"));
    let tag = t.ledger_tag(&cid).await;
    t.post_if(&format!("/api/companies/{cid}/transactions/{}/void", ex["id"].as_str().unwrap()), json!({"reason": "Test cleanup"}), &tag).await;
    let r = t.send(Method::POST, &uri, None, &[("if-match", &t.ledger_tag(&cid).await)]).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.body["voidedTransactions"], 5);
    let ct = t.get(&format!("/api/companies/{cid}/cap-table")).await;
    assert_eq!(ct.body["totals"]["fullyDilutedShares"], 0);
}

// ------------------------------------------------------------------ misc

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn unknown_route_is_problem_404_and_health_ok(pool: PgPool) {
    let t = setup(pool).await;
    let r = t.get("/api/nope").await;
    assert_eq!((r.status, r.code()), (StatusCode::NOT_FOUND, "not_found"));
    let h = t.send_as("", Method::GET, "/healthz", None, &[]).await;
    assert_eq!((h.status, h.text.as_str()), (StatusCode::OK, "ok"));
}

#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn larkspur_pre_seed_projection(pool: PgPool) {
    let t = setup(pool).await;
    let (_, lb) = t.demo().await;
    let r = t.get(&format!("/api/companies/{lb}/cap-table?asOf={AS_OF}")).await;
    assert_eq!(r.body["totals"]["outstandingShares"], 8_500_000);
    assert_eq!(r.body["totals"]["fullyDilutedShares"], 9_500_000);
    assert_eq!(r.body["totals"]["safePrincipal"], "1000000.00");
    assert_eq!(r.body["lastPricedRound"], Value::Null);
    let w = t.get(&format!("/api/companies/{lb}/waterfall?asOf={AS_OF}&exitValue=20000000")).await;
    assert_eq!(w.status, StatusCode::OK, "{}", w.text);
    assert_eq!(w.body["classes"].as_array().unwrap().iter().filter(|c| c["kind"] == "safe").count(), 2);
}

// ------------------------------------------------------------------ review fixes (C-003 and server-only)

/// Review #1: a scenario-based waterfall re-runs the round on the current ledger and never adds the
/// scenario's saved outputs to a fresh projection.
#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn scenario_waterfall_reruns_round_and_flags_stale_base(pool: PgPool) {
    let t = setup(pool).await;
    let (nw, _) = t.demo().await;
    let sid = t.get(&format!("/api/companies/{nw}/scenarios")).await.body["items"][0]["id"].as_str().unwrap().to_string();
    let saved = t.get(&format!("/api/companies/{nw}/scenarios/{sid}")).await.body;
    let base = saved["baseAsOf"].as_str().unwrap().to_string();
    let saved_new: i64 = saved["result"]["investors"].as_array().unwrap().iter().chain(saved["result"]["safes"].as_array().unwrap()).map(|x| x["shares"].as_i64().unwrap()).sum();
    let wf_uri = format!("/api/companies/{nw}/waterfall?scenarioId={sid}&exitValue=1000000000.00&options=all_outstanding");
    let before = t.get(&wf_uri).await;
    assert_eq!(before.status, StatusCode::OK, "{}", before.text);
    assert_eq!(before.body["basis"]["scenarioStale"], false);
    assert_eq!(t.get(&format!("/api/companies/{nw}/waterfall?exitValue=100")).await.body["basis"].get("scenarioStale"), None);

    // Record the round in the ledger, dated on or before the scenario's base date.
    let tag = t.ledger_tag(&nw).await;
    let r = t.post_if(&format!("/api/companies/{nw}/share-classes"), json!({"name": "Series A Preferred (closed)", "kind": "preferred", "authorized": 5_000_000, "originalIssuePrice": "2.00", "seniority": 1}), &tag).await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.text);
    let class = r.body["id"].as_str().unwrap().to_string();
    let lead = t.new_holder(&nw, "Granite Peak Partners LP", "investor").await;
    t.tx(&nw, json!({"type": "issue_shares", "effectiveDate": "2026-07-01", "stakeholderId": lead, "shareClassId": class, "quantity": 3_000_000, "pricePerShare": "2.00"})).await;

    let w = t.get(&wf_uri).await;
    assert_eq!(w.status, StatusCode::OK, "{}", w.text);
    assert_eq!(w.body["basis"]["kind"], "scenario");
    assert_eq!(w.body["basis"]["scenarioStale"], true);

    // Expected: the fresh projection at the base date plus the round re-run on today's ledger.
    let ct = t.get(&format!("/api/companies/{nw}/cap-table?asOf={base}")).await.body;
    let fresh = ct["totals"]["outstandingShares"].as_i64().unwrap() + ct["totals"]["optionsOutstanding"].as_i64().unwrap();
    let rerun = t.post(&format!("/api/companies/{nw}/scenarios"), json!({"name": "Re-run check", "baseAsOf": base, "inputs": saved["inputs"]})).await;
    assert_eq!(rerun.status, StatusCode::CREATED, "{}", rerun.text);
    let rerun_new: i64 = rerun.body["result"]["investors"].as_array().unwrap().iter().chain(rerun.body["result"]["safes"].as_array().unwrap()).map(|x| x["shares"].as_i64().unwrap()).sum();
    assert_ne!(rerun_new, saved_new, "the recorded round changes the re-run price, so saved outputs would differ");

    let class_key = format!("scenario:{sid}:class");
    let sc = w.body["classes"].as_array().unwrap().iter().find(|c| c["key"] == class_key).unwrap();
    assert_eq!(sc["asConvertedShares"].as_i64().unwrap(), rerun_new);
    let total: i64 = w.body["holders"].as_array().unwrap().iter().map(|h| h["asConvertedShares"].as_i64().unwrap()).sum();
    assert_eq!(total, fresh + rerun_new, "shares = fresh projection + re-run round only");
    assert_ne!(total, fresh + saved_new);
    // The new investor's invested amount comes from the inputs, not the saved result.
    let new_lead = w.body["holders"].as_array().unwrap().iter().find(|h| h["key"] == "new:lead").unwrap();
    assert_eq!(new_lead["invested"], "6000000.00");
}

/// Review #2: CSV export neutralises formula cells; import restores them (round trip).
#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn csv_export_neutralises_formulas_and_round_trips(pool: PgPool) {
    let t = setup(pool).await;
    let mk = |name: &str| json!({"name": name, "incorporationDate": "2024-01-01", "commonClass": {"authorized": 10_000_000}});
    let cid = t.post("/api/companies", mk("Formula Co")).await.body["id"].as_str().unwrap().to_string();
    let common = t.class_id(&cid, "common").await;
    let evil = "=HYPERLINK(\"http://evil.example\",\"x\")";
    let a = t.new_holder(&cid, evil, "investor").await;
    let b = t.new_holder(&cid, "@Bob", "founder").await;
    t.tx(&cid, json!({"type": "issue_shares", "effectiveDate": "2024-02-01", "stakeholderId": a, "shareClassId": common, "quantity": 1000, "pricePerShare": "0.01", "certificateId": "-CS-1", "note": "+1 call me"})).await;
    let bad = t.tx(&cid, json!({"type": "issue_shares", "effectiveDate": "2024-02-02", "stakeholderId": b, "shareClassId": common, "quantity": 500, "note": "plain note"})).await;
    let tag = t.ledger_tag(&cid).await;
    let r = t.post_if(&format!("/api/companies/{cid}/transactions/{}/void", bad["id"].as_str().unwrap()), json!({"reason": "-typo in quantity"}), &tag).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    t.tx(&cid, json!({"type": "issue_shares", "effectiveDate": "2024-02-03", "stakeholderId": b, "shareClassId": common, "quantity": 600})).await;

    let csv = t.get(&format!("/api/companies/{cid}/transactions.csv")).await.text;
    assert!(csv.contains("\"'=HYPERLINK(\"\"http://evil.example\"\",\"\"x\"\")\""), "{csv}");
    assert!(csv.contains(",'@Bob,") && csv.contains(",'+1 call me") && csv.contains(",'-CS-1,") && csv.contains(",'-typo in quantity,"), "{csv}");
    // Numeric and date columns are untouched.
    assert!(csv.contains(",Common,1000,0.01,10.00,"), "{csv}");
    assert!(csv.lines().skip(1).all(|l| l.as_bytes()[0].is_ascii_digit()));

    // Import the export into a fresh company: the names, notes and reasons come back unchanged.
    let copy = t.post("/api/companies", mk("Copy Co")).await.body["id"].as_str().unwrap().to_string();
    let up = t.upload(&copy, "export.csv", csv.as_bytes()).await;
    assert_eq!(up.status, StatusCode::CREATED, "{}", up.text);
    let mapping: Vec<Value> = tranche_server::ledger::csv_header().iter().enumerate().map(|(i, f)| json!({"columnIndex": i, "field": f})).collect();
    let iid = up.body["importId"].as_str().unwrap().to_string();
    let v = t.post(&format!("/api/companies/{copy}/imports/{iid}/validate"), json!({"mapping": mapping, "dateFormat": "YYYY-MM-DD", "createStakeholders": true, "importVoidedRows": true})).await;
    assert_eq!((v.status, v.body["summary"]["errorRows"].as_i64()), (StatusCode::OK, Some(0)), "{}", v.text);
    assert_eq!(v.body["summary"]["newStakeholders"], json!([evil, "@Bob"]));
    let c = t.send(Method::POST, &format!("/api/companies/{copy}/imports/{iid}/commit"), None, &[("if-match", &v.etag()), ("idempotency-key", "round-trip-key")]).await;
    assert_eq!(c.status, StatusCode::OK, "{}", c.text);
    assert_eq!(c.body["createdTransactions"], 3);
    let txs = t.get(&format!("/api/companies/{copy}/transactions?status=all&sort=effectiveDate.asc")).await;
    let items = txs.body["items"].as_array().unwrap();
    assert_eq!(items.len(), 3, "{}", txs.text);
    assert_eq!(items[0]["input"]["note"], "+1 call me");
    assert_eq!(items[0]["input"]["certificateId"], "-CS-1");
    assert_eq!((items[1]["status"].as_str(), items[1]["voidReason"].as_str()), (Some("voided"), Some("-typo in quantity")));
    assert_eq!(items[1]["voidedBy"]["displayName"], "admin (test)");
    assert_eq!(items[2]["status"], "active");
    // Second export of the copy matches the first on every column but seq/ref.
    let csv2 = t.get(&format!("/api/companies/{copy}/transactions.csv")).await.text;
    let strip = |s: &str| -> Vec<Vec<String>> {
        let mut rdr = csv::ReaderBuilder::new().from_reader(s.as_bytes());
        rdr.records().map(|r| r.unwrap().iter().enumerate().filter(|(i, _)| *i != 27).map(|(_, c)| c.to_string()).collect()).collect()
    };
    assert_eq!(strip(&csv), strip(&csv2));
}

/// Review #3: the login throttle key ignores client-controlled X-Forwarded-For entries.
#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn login_throttle_trusts_only_configured_proxy_hops(pool: PgPool) {
    let hash = tranche_server::auth::hash_password("tranche-demo").unwrap();
    user_session(&pool, "admin", "admin", &hash).await;
    async fn attempt(t: &T, xff: String) -> StatusCode {
        let req = axum::http::Request::builder()
            .method(Method::POST)
            .uri("/api/auth/login")
            .header("origin", ORIGIN)
            .header("content-type", "application/json")
            .header("x-forwarded-for", xff)
            .body(axum::body::Body::from(json!({"username": "admin", "password": "wrong"}).to_string()))
            .unwrap();
        t.raw(req).await.status
    }
    // 0 hops (default): rotating X-Forwarded-For doesn't buy fresh buckets.
    let t = T { app: app_with(&pool, Config::for_tests("unused")), pool: pool.clone(), cookie: String::new(), user: uuid::Uuid::nil() };
    for i in 0..5 {
        assert_eq!(attempt(&t, format!("10.0.0.{i}")).await, StatusCode::UNAUTHORIZED);
    }
    assert_eq!(attempt(&t, "10.0.0.99".into()).await, StatusCode::TOO_MANY_REQUESTS);
    // 1 hop (nginx): the rightmost entry is the client; spoofed entries to its left are ignored.
    let mut cfg = Config::for_tests("unused");
    cfg.trusted_proxy_hops = 1;
    let t = T { app: app_with(&pool, cfg), pool: pool.clone(), cookie: String::new(), user: uuid::Uuid::nil() };
    for i in 0..5 {
        assert_eq!(attempt(&t, format!("10.0.0.{i}, 198.51.100.7")).await, StatusCode::UNAUTHORIZED);
    }
    assert_eq!(attempt(&t, "10.0.0.99, 198.51.100.7".into()).await, StatusCode::TOO_MANY_REQUESTS);
    // A different real client has its own bucket.
    assert_eq!(attempt(&t, "198.51.100.8".into()).await, StatusCode::UNAUTHORIZED);
}

/// Review #4: GET /companies carries a weak ETag and answers 304 to If-None-Match.
#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn list_companies_etag_and_not_modified(pool: PgPool) {
    let t = setup(pool).await;
    let (nw, _) = t.demo().await;
    let r = t.get("/api/companies").await;
    let tag = r.etag();
    assert!(tag.starts_with("W/\"c2-"), "{tag}");
    let r = t.send(Method::GET, "/api/companies", None, &[("if-none-match", &tag)]).await;
    assert_eq!((r.status, r.etag(), r.text.as_str()), (StatusCode::NOT_MODIFIED, tag.clone(), ""));
    // Strong form of the same tag and a list of tags also match (weak comparison).
    let strong = tag.trim_start_matches("W/").to_string();
    assert_eq!(t.send(Method::GET, "/api/companies", None, &[("if-none-match", &format!("\"x\", {strong}"))]).await.status, StatusCode::NOT_MODIFIED);
    // Any write that changes a company changes the tag.
    t.new_holder(&nw, "New Holder", "employee").await;
    let r = t.send(Method::GET, "/api/companies", None, &[("if-none-match", &tag)]).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_ne!(r.etag(), tag);
    assert_eq!(r.body["items"][1]["stakeholderCount"], 19);
    let tag2 = r.etag();
    t.small_company("Third Co").await;
    let r = t.send(Method::GET, "/api/companies", None, &[("if-none-match", &tag2)]).await;
    assert_eq!((r.status, r.body["total"].as_i64()), (StatusCode::OK, Some(3)));
    assert!(r.etag().starts_with("W/\"c3-"));
}

/// Review #5: when the server slides a session's expiry it re-issues the cookie, capped by the
/// 30-day absolute limit.
#[sqlx::test(migrator = "tranche_server::MIGRATOR")]
async fn sliding_session_reissues_cookie(pool: PgPool) {
    let t = setup(pool.clone()).await;
    let token = t.cookie.trim_start_matches("tranche_session=").to_string();
    let max_age = |r: &Resp| -> Option<i64> {
        let c = r.headers.get_all("set-cookie").iter().map(|v| v.to_str().unwrap().to_string()).find(|c| c.starts_with("tranche_session="))?;
        assert!(c.starts_with(&format!("tranche_session={token};")), "{c}");
        assert!(c.contains("HttpOnly") && c.contains("SameSite=Lax") && c.contains("Path=/") && c.contains("Expires=") && c.contains(" GMT"), "{c}");
        c.split(';').find_map(|kv| kv.trim().strip_prefix("Max-Age=")).map(|v| v.parse().unwrap())
    };
    // Fresh activity (last seen < 5 min ago): no refresh, no cookie.
    assert_eq!(max_age(&t.get("/api/auth/me").await), None);
    // Idle for 10 minutes, created a day ago: extended to now + 7 days, and the cookie follows.
    sqlx::query("UPDATE sessions SET last_seen_at = now() - interval '10 minutes', created_at = now() - interval '1 day'").execute(&pool).await.unwrap();
    let r = t.get("/api/auth/me").await;
    assert_eq!(r.status, StatusCode::OK);
    let secs = max_age(&r).expect("refreshed cookie");
    assert!((7 * 86_400 - 60..=7 * 86_400).contains(&secs), "{secs}");
    // Right after, no refresh again.
    assert_eq!(max_age(&t.get("/api/companies").await), None);
    // Near the 30-day absolute limit: capped at created_at + 30 days (12 hours left).
    sqlx::query("UPDATE sessions SET last_seen_at = now() - interval '10 minutes', created_at = now() - interval '29 days 12 hours'").execute(&pool).await.unwrap();
    let secs = max_age(&t.get("/api/companies").await).expect("refreshed cookie");
    assert!((43_200 - 60..=43_200).contains(&secs), "{secs}");
    // Logout clears the cookie and is not overridden by a refresh.
    sqlx::query("UPDATE sessions SET last_seen_at = now() - interval '10 minutes'").execute(&pool).await.unwrap();
    let r = t.send(Method::POST, "/api/auth/logout", None, &[]).await;
    let cookies: Vec<String> = r.headers.get_all("set-cookie").iter().map(|v| v.to_str().unwrap().to_string()).collect();
    assert_eq!(cookies.len(), 1, "{cookies:?}");
    assert!(cookies[0].contains("Max-Age=0"));
}
