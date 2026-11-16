//! Integration tests: every /api/v1 endpoint, happy path + error path, against a real Postgres (sqlx::test).

mod common;

use axum::http::{Method, StatusCode};
use common::*;
use serde_json::{json, Value};
use sqlx::PgPool;
use uuid::Uuid;

// ------------------------------------------------------------------ auth

#[sqlx::test(migrations = "./migrations")]
async fn login_me_logout(pool: PgPool) {
    let t = T::seeded(pool).await;
    let r = t.send(Req::new(Method::POST, "/api/v1/auth/login").json(json!({"email": "ADMIN@lintel.dev ", "password": ADMIN_PW}))).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["redirect_to"], "/overview");
    assert_eq!(r.body["user"]["is_admin"], true);
    let set = r.headers.get("set-cookie").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    assert!(set.contains("HttpOnly") && set.contains("SameSite=Lax") && set.contains("Path=/"), "{set}");
    let c = r.cookie().unwrap();
    let me = t.get("/api/v1/auth/me", &c).await;
    assert_eq!((me.status, me.body["email"].as_str()), (StatusCode::OK, Some(ADMIN)));
    // session token is stored hashed, never raw
    let raw = c.trim_start_matches("lintel_session=");
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions WHERE token_hash = convert_to($1, 'UTF8')").bind(raw).fetch_one(&t.pool).await.unwrap();
    assert_eq!(n, 0);
    let out = t.send(Req::new(Method::POST, "/api/v1/auth/logout").cookie(&c)).await;
    assert_eq!(out.status, StatusCode::NO_CONTENT);
    assert!(out.headers.get("set-cookie").and_then(|v| v.to_str().ok()).unwrap_or("").contains("Max-Age=0"));
    let me = t.get("/api/v1/auth/me", &c).await;
    assert_eq!((me.status, me.problem().as_str()), (StatusCode::UNAUTHORIZED, "unauthenticated"));
    assert_eq!(me.headers.get("content-type").and_then(|v| v.to_str().ok()), Some("application/problem+json"));
}

#[sqlx::test(migrations = "./migrations")]
async fn login_errors(pool: PgPool) {
    let t = T::seeded(pool).await;
    let login = |email: &str, pw: &str| Req::new(Method::POST, "/api/v1/auth/login").json(json!({"email": email, "password": pw}));
    let r = t.send(login(ADMIN, "wrong-password")).await;
    assert_eq!((r.status, r.problem().as_str()), (StatusCode::UNAUTHORIZED, "unauthenticated"));
    let r = t.send(login("nobody@example.com", "whatever-pass")).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    let r = t.send(login("not-an-email", "x")).await;
    assert_eq!((r.status, r.problem().as_str()), (StatusCode::UNPROCESSABLE_ENTITY, "validation"));
    assert!(r.body["errors"]["email"].is_string());
    // non-admin console sign-in
    let (_, email) = t.member_only_of("Sales", true).await;
    let r = t.send(login(&email, USER_PW)).await;
    assert_eq!((r.status, r.problem().as_str()), (StatusCode::FORBIDDEN, "not-admin"));
    assert!(r.cookie().is_none());
    // CSRF: missing / foreign Origin
    let r = t.send(login(ADMIN, ADMIN_PW).no_origin()).await;
    assert_eq!((r.status, r.problem().as_str()), (StatusCode::FORBIDDEN, "csrf"));
    let r = t.send(login(ADMIN, ADMIN_PW).origin("https://evil.example")).await;
    assert_eq!(r.problem(), "csrf");
    // form body on a JSON endpoint
    let r = t.send(Req::new(Method::POST, "/api/v1/auth/login").form("email=a&password=b")).await;
    assert_eq!(r.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    // return_to must be a same-origin authorize URL
    let r = t.send(Req::new(Method::POST, "/api/v1/auth/login").json(json!({"email": ADMIN, "password": ADMIN_PW, "return_to": "https://evil.example/"}))).await;
    assert!(r.body["errors"]["return_to"].is_string());
}

#[sqlx::test(migrations = "./migrations")]
async fn login_rate_limited_per_email(pool: PgPool) {
    let t = T::seeded(pool).await;
    for _ in 0..5 {
        let r = t.send(Req::new(Method::POST, "/api/v1/auth/login").json(json!({"email": ADMIN, "password": "nope-nope"}))).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    }
    let r = t.send(Req::new(Method::POST, "/api/v1/auth/login").json(json!({"email": ADMIN, "password": ADMIN_PW}))).await;
    assert_eq!((r.status, r.problem().as_str()), (StatusCode::TOO_MANY_REQUESTS, "rate-limited"));
    assert!(r.headers.get("retry-after").is_some());
}

#[sqlx::test(migrations = "./migrations")]
async fn login_rate_limited_per_ip(pool: PgPool) {
    let t = T::seeded(pool).await;
    for i in 0..20 {
        let r = t.send(Req::new(Method::POST, "/api/v1/auth/login").json(json!({"email": format!("u{i}@x.io"), "password": "p"})).ip([10, 1, 1, 1])).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    }
    let r = t.send(Req::new(Method::POST, "/api/v1/auth/login").json(json!({"email": ADMIN, "password": ADMIN_PW})).ip([10, 1, 1, 1])).await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
    // another IP is unaffected
    let r = t.send(Req::new(Method::POST, "/api/v1/auth/login").json(json!({"email": ADMIN, "password": ADMIN_PW})).ip([10, 1, 1, 2])).await;
    assert_eq!(r.status, StatusCode::OK);
}

#[sqlx::test(migrations = "./migrations")]
async fn sliding_session_reissues_cookie(pool: PgPool) {
    let t = T::seeded(pool).await;
    let c = t.admin().await;
    sqlx::query("UPDATE sessions SET last_seen_at = now() - interval '10 minutes', expires_at = now() + interval '1 hour'").execute(&t.pool).await.unwrap();
    let r = t.get("/api/v1/auth/me", &c).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.cookie().is_some(), "cookie re-issued on bump");
    let left: f64 = sqlx::query_scalar("SELECT extract(epoch FROM expires_at - now())::float8 FROM sessions").fetch_one(&t.pool).await.unwrap();
    assert!(left > 11.0 * 3600.0);
    let r = t.get("/api/v1/auth/me", &c).await;
    assert!(r.cookie().is_none(), "no re-issue within 5 minutes");
    sqlx::query("UPDATE sessions SET expires_at = now() - interval '1 second'").execute(&t.pool).await.unwrap();
    assert_eq!(t.get("/api/v1/auth/me", &c).await.status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrations = "./migrations")]
async fn mfa_approve_errors(pool: PgPool) {
    let t = T::seeded(pool).await;
    let c = t.admin().await;
    let r = t.post("/api/v1/auth/mfa", &c, json!({"interaction_id": Uuid::now_v7()})).await;
    assert_eq!((r.status, r.problem().as_str()), (StatusCode::NOT_FOUND, "not-found"));
    let r = t.send(Req::new(Method::POST, "/api/v1/auth/mfa").json(json!({"interaction_id": Uuid::now_v7()}))).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    let r = t.post("/api/v1/auth/mfa", &c, json!({"interaction_id": "nope"})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
}

// ------------------------------------------------------------------ overview + audit

#[sqlx::test(migrations = "./migrations")]
async fn overview_and_audit(pool: PgPool) {
    let t = T::seeded(pool).await;
    let c = t.admin().await;
    let r = t.get("/api/v1/overview", &c).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["counts"], json!({"users": 120, "groups": 8, "apps": 10, "policies": 2}));
    assert_eq!(r.body["signins_24h"].as_array().map(Vec::len), Some(24));
    assert_eq!(r.body["pending_drafts"][0]["name"], "Standard access");
    assert_eq!(r.headers.get("cache-control").and_then(|v| v.to_str().ok()), Some("no-store"));

    let r = t.get("/api/v1/audit-events?outcome=deny&limit=10", &c).await;
    assert_eq!(r.status, StatusCode::OK);
    let items = r.body["items"].as_array().unwrap();
    assert_eq!(items.len(), 10);
    assert!(items.iter().all(|e| e["outcome"] == "deny" && e["trace"]["pre_checks"].is_array()));
    let next = r.body["next_cursor"].as_str().unwrap().to_string();
    let r2 = t.get(&format!("/api/v1/audit-events?outcome=deny&limit=10&cursor={next}"), &c).await;
    let first_ids: Vec<&Value> = items.iter().map(|e| &e["id"]).collect();
    assert!(r2.body["items"].as_array().unwrap().iter().all(|e| !first_ids.contains(&&e["id"])));
    let t0 = items[9]["occurred_at"].as_str().unwrap();
    let t1 = r2.body["items"][0]["occurred_at"].as_str().unwrap();
    assert!(t1 <= t0);

    let uid = items[0]["user"]["id"].as_str().unwrap();
    let r = t.get(&format!("/api/v1/audit-events?user_id={uid}"), &c).await;
    assert!(r.body["items"].as_array().unwrap().iter().all(|e| e["user"]["id"] == uid));
}

#[sqlx::test(migrations = "./migrations")]
async fn overview_and_audit_errors(pool: PgPool) {
    let t = T::seeded(pool).await;
    assert_eq!(t.send(Req::new(Method::GET, "/api/v1/overview")).await.status, StatusCode::UNAUTHORIZED);
    let c = t.admin().await;
    let r = t.get("/api/v1/audit-events?cursor=%%%", &c).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    let r = t.get("/api/v1/audit-events?limit=0", &c).await;
    assert!(r.body["errors"]["limit"].is_string());
    let r = t.get("/api/v1/audit-events?outcome=maybe", &c).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    let r = t.get("/api/v1/nope", &c).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

// ------------------------------------------------------------------ users

#[sqlx::test(migrations = "./migrations")]
async fn users_list_filters_and_pages(pool: PgPool) {
    let t = T::seeded(pool).await;
    let c = t.admin().await;
    let r = t.get("/api/v1/users?limit=50", &c).await;
    assert_eq!((r.status, r.body["total"].as_i64()), (StatusCode::OK, Some(120)));
    let mut seen = std::collections::HashSet::new();
    let mut cursor = r.body["next_cursor"].as_str().map(str::to_string);
    for u in r.body["items"].as_array().unwrap() {
        seen.insert(u["id"].as_str().unwrap().to_string());
    }
    while let Some(cur) = cursor {
        let p = t.get(&format!("/api/v1/users?limit=50&cursor={cur}"), &c).await;
        for u in p.body["items"].as_array().unwrap() {
            assert!(seen.insert(u["id"].as_str().unwrap().to_string()), "duplicate across pages");
        }
        cursor = p.body["next_cursor"].as_str().map(str::to_string);
    }
    assert_eq!(seen.len(), 120);
    let eng = t.group("Finance").await;
    let r = t.get(&format!("/api/v1/users?group_id={eng}"), &c).await;
    assert_eq!(r.body["total"], 10);
    let r = t.get("/api/v1/users?status=suspended", &c).await;
    assert_eq!(r.body["total"], 3);
    let r = t.get("/api/v1/users?q=ADMIN%40lintel", &c).await;
    assert_eq!(r.body["items"][0]["email"], ADMIN);
    let r = t.get("/api/v1/users?q=%25", &c).await;
    assert_eq!(r.body["total"], 0, "LIKE wildcards are escaped");
}

#[sqlx::test(migrations = "./migrations")]
async fn users_list_requires_admin(pool: PgPool) {
    let t = T::seeded(pool).await;
    let (_, email) = t.member_only_of("Sales", true).await;
    // hosted sign-in gives a non-admin a session; it must not reach the console API
    let r = t.send(Req::new(Method::POST, "/api/v1/auth/login").json(json!({"email": email, "password": USER_PW, "return_to": "/oidc/authorize?client_id=x"}))).await;
    assert_eq!(r.status, StatusCode::OK);
    let c = r.cookie().unwrap();
    assert_eq!(t.get("/api/v1/auth/me", &c).await.body["is_admin"], false);
    let r = t.get("/api/v1/users", &c).await;
    assert_eq!((r.status, r.problem().as_str()), (StatusCode::FORBIDDEN, "not-admin"));
}

#[sqlx::test(migrations = "./migrations")]
async fn user_create_get_patch(pool: PgPool) {
    let t = T::seeded(pool).await;
    let c = t.admin().await;
    let fin = t.group("Finance").await;
    let r = t.post("/api/v1/users", &c, json!({"email": "Sam.Lee@Example.com", "display_name": "Sam Lee", "department": "Finance",
        "country": "US", "password": "a-long-password", "group_ids": [fin]})).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    assert_eq!(r.body["email"], "sam.lee@example.com");
    assert_eq!(r.body["has_password"], true);
    assert_eq!(r.body["groups"][0]["name"], "Finance");
    assert_eq!(r.body["factors"], json!([]));
    let id = r.body["id"].as_str().unwrap().to_string();
    let r = t.get(&format!("/api/v1/users/{id}"), &c).await;
    assert_eq!((r.status, r.body["display_name"].as_str()), (StatusCode::OK, Some("Sam Lee")));
    let r = t.patch(&format!("/api/v1/users/{id}"), &c, json!({"factors": ["totp", "webauthn"], "department": "FP&A"})).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["factors"], json!(["totp", "webauthn"]));
    assert_eq!(r.body["department"], "FP&A");
    let r = t.patch(&format!("/api/v1/users/{id}"), &c, json!({"is_admin": true})).await;
    assert_eq!(r.body["is_admin"], true);
    // the new admin can sign in to the console
    let sc = t.login_as("sam.lee@example.com", "a-long-password").await;
    // suspend kills their sessions
    let r = t.patch(&format!("/api/v1/users/{id}"), &c, json!({"status": "suspended"})).await;
    assert_eq!(r.body["status"], "suspended");
    assert_eq!(t.get("/api/v1/auth/me", &sc).await.status, StatusCode::UNAUTHORIZED);
    let r = t.patch(&format!("/api/v1/users/{id}"), &c, json!({"status": "active"})).await;
    assert_eq!(r.body["status"], "active");
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE type = 'admin' AND action IN ('user.suspended', 'user.activated')")
        .fetch_one(&t.pool).await.unwrap();
    assert_eq!(n, 2);
}

#[sqlx::test(migrations = "./migrations")]
async fn user_errors(pool: PgPool) {
    let t = T::seeded(pool).await;
    let c = t.admin().await;
    let base = json!({"email": ADMIN, "display_name": "Dup", "department": "", "country": "US"});
    let r = t.post("/api/v1/users", &c, base).await;
    assert_eq!((r.status, r.problem().as_str()), (StatusCode::CONFLICT, "email-taken"));
    let r = t.post("/api/v1/users", &c, json!({"email": "x@example.com", "display_name": "", "department": "", "country": "usa", "password": "short"})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    for k in ["display_name", "country", "password"] {
        assert!(r.body["errors"][k].is_string(), "{k}: {:?}", r.body);
    }
    let r = t.post("/api/v1/users", &c, json!({"email": "y@example.com", "display_name": "Y", "department": "", "country": "US", "group_ids": [Uuid::now_v7()]})).await;
    assert!(r.body["errors"]["group_ids"].is_string());
    let missing = Uuid::now_v7();
    assert_eq!(t.get(&format!("/api/v1/users/{missing}"), &c).await.status, StatusCode::NOT_FOUND);
    assert_eq!(t.get("/api/v1/users/not-a-uuid", &c).await.status, StatusCode::NOT_FOUND);
    assert_eq!(t.patch(&format!("/api/v1/users/{missing}"), &c, json!({"department": "x"})).await.status, StatusCode::NOT_FOUND);
    let me = t.get("/api/v1/auth/me", &c).await.body["id"].as_str().unwrap().to_string();
    let r = t.patch(&format!("/api/v1/users/{me}"), &c, json!({"status": "suspended", "is_admin": false})).await;
    assert!(r.body["errors"]["status"].is_string() && r.body["errors"]["is_admin"].is_string());
    let r = t.patch(&format!("/api/v1/users/{me}"), &c, json!({"password": "short"})).await;
    assert!(r.body["errors"]["password"].is_string(), "password minimum enforced on PATCH");
    let r = t.patch(&format!("/api/v1/users/{me}"), &c, json!({})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    let other = t.member_only_of("Sales", true).await.0;
    let r = t.patch(&format!("/api/v1/users/{other}"), &c, json!({"email": ADMIN})).await;
    assert_eq!(r.problem(), "email-taken");
}

#[sqlx::test(migrations = "./migrations")]
async fn user_access(pool: PgPool) {
    let t = T::seeded(pool).await;
    let c = t.admin().await;
    let (fin, _) = t.member_only_of("Finance", true).await;
    let r = t.get(&format!("/api/v1/users/{fin}/access"), &c).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["context"]["platform"], "windows");
    let apps: Vec<&str> = r.body["items"].as_array().unwrap().iter().map(|i| i["app"]["display_name"].as_str().unwrap()).collect();
    assert!(apps.contains(&"Payroll") && apps.contains(&"Wiki") && !apps.contains(&"Code Hosting"), "{apps:?}");
    let payroll = r.body["items"].as_array().unwrap().iter().find(|i| i["app"]["display_name"] == "Payroll").unwrap();
    assert_eq!(payroll["via_groups"], json!(["Finance"]));
    assert_eq!(payroll["policy"]["version"], 2);
    assert_eq!(payroll["decision"]["outcome"], "mfa");
    assert_eq!(t.get(&format!("/api/v1/users/{}/access", Uuid::now_v7()), &c).await.status, StatusCode::NOT_FOUND);
}

// ------------------------------------------------------------------ groups

#[sqlx::test(migrations = "./migrations")]
async fn groups_crud_and_members(pool: PgPool) {
    let t = T::seeded(pool).await;
    let c = t.admin().await;
    let r = t.get("/api/v1/groups", &c).await;
    assert_eq!(r.body["items"].as_array().map(Vec::len), Some(8));
    assert_eq!(r.body["items"][0]["name"], "Contractors");
    let r = t.post("/api/v1/groups", &c, json!({"name": "Interns", "description": "Summer"})).await;
    assert_eq!(r.status, StatusCode::CREATED);
    assert_eq!((r.body["member_count"].as_i64(), r.body["apps"].as_array().map(Vec::len)), (Some(0), Some(0)));
    let gid = r.body["id"].as_str().unwrap().to_string();
    let wiki = t.app_id("Wiki").await;
    let crm = t.app_id("CRM").await;
    let r = t.patch(&format!("/api/v1/groups/{gid}"), &c, json!({"app_ids": [wiki, crm], "name": "Interns 2027"})).await;
    assert_eq!((r.status, r.body["app_count"].as_i64()), (StatusCode::OK, Some(2)));
    let r = t.patch(&format!("/api/v1/groups/{gid}"), &c, json!({"app_ids": [crm]})).await;
    assert_eq!(r.body["apps"][0]["display_name"], "CRM");
    assert_eq!(r.body["name"], "Interns 2027");
    let r = t.get(&format!("/api/v1/groups/{gid}"), &c).await;
    assert_eq!(r.body["app_count"], 1);

    let u1 = t.member_only_of("Sales", true).await.0;
    let u2 = t.member_only_of("Support", true).await.0;
    let r = t.post(&format!("/api/v1/groups/{gid}/members"), &c, json!({"user_ids": [u1, u2]})).await;
    assert_eq!(r.body, json!({"added": 2, "member_count": 2}));
    let r = t.post(&format!("/api/v1/groups/{gid}/members"), &c, json!({"user_ids": [u1]})).await;
    assert_eq!(r.body, json!({"added": 0, "member_count": 2}));
    let r = t.get(&format!("/api/v1/groups/{gid}/members?limit=1"), &c).await;
    assert_eq!((r.body["total"].as_i64(), r.body["items"].as_array().map(Vec::len)), (Some(2), Some(1)));
    assert!(r.body["next_cursor"].is_string());
    let r = t.delete(&format!("/api/v1/groups/{gid}/members/{u1}"), &c).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let r = t.delete(&format!("/api/v1/groups/{gid}/members/{u1}"), &c).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "idempotent");
    assert_eq!(t.get(&format!("/api/v1/groups/{gid}"), &c).await.body["member_count"], 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn group_errors(pool: PgPool) {
    let t = T::seeded(pool).await;
    let c = t.admin().await;
    assert_eq!(t.send(Req::new(Method::GET, "/api/v1/groups")).await.status, StatusCode::UNAUTHORIZED);
    let r = t.post("/api/v1/groups", &c, json!({"name": "engineering"})).await;
    assert_eq!((r.status, r.problem().as_str()), (StatusCode::CONFLICT, "name-taken"));
    let r = t.post("/api/v1/groups", &c, json!({"name": ""})).await;
    assert!(r.body["errors"]["name"].is_string());
    let missing = Uuid::now_v7();
    assert_eq!(t.get(&format!("/api/v1/groups/{missing}"), &c).await.status, StatusCode::NOT_FOUND);
    assert_eq!(t.patch(&format!("/api/v1/groups/{missing}"), &c, json!({"name": "Q"})).await.status, StatusCode::NOT_FOUND);
    assert_eq!(t.get(&format!("/api/v1/groups/{missing}/members"), &c).await.status, StatusCode::NOT_FOUND);
    let fin = t.group("Finance").await;
    let r = t.patch(&format!("/api/v1/groups/{fin}"), &c, json!({"app_ids": [missing]})).await;
    assert!(r.body["errors"]["app_ids"].is_string());
    let r = t.patch(&format!("/api/v1/groups/{fin}"), &c, json!({"name": "Sales"})).await;
    assert_eq!(r.problem(), "name-taken");
    let r = t.post(&format!("/api/v1/groups/{fin}/members"), &c, json!({"user_ids": [missing]})).await;
    assert!(r.body["errors"]["user_ids"].is_string());
    let r = t.post(&format!("/api/v1/groups/{fin}/members"), &c, json!({"user_ids": []})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(t.post(&format!("/api/v1/groups/{missing}/members"), &c, json!({"user_ids": [missing]})).await.status, StatusCode::NOT_FOUND);
    assert_eq!(t.delete(&format!("/api/v1/groups/{missing}/members/{missing}"), &c).await.status, StatusCode::NOT_FOUND);
    assert_eq!(t.delete(&format!("/api/v1/groups/{fin}/members/{missing}"), &c).await.status, StatusCode::NOT_FOUND);
}

// ------------------------------------------------------------------ apps + zones

#[sqlx::test(migrations = "./migrations")]
async fn apps_and_zones(pool: PgPool) {
    let t = T::seeded(pool).await;
    let c = t.admin().await;
    let r = t.get("/api/v1/apps", &c).await;
    let items = r.body["items"].as_array().unwrap();
    assert_eq!(items.len(), 10);
    assert!(items.iter().all(|a| a["client_id"].as_str().unwrap().starts_with("lnt_") && a.get("client_secret").is_none()));
    let pol = t.policy("Standard access").await;
    let eng = t.group("Engineering").await;
    let r = t.post("/api/v1/apps", &c, json!({"display_name": "Test App", "redirect_uris": ["http://localhost:9000/cb"], "policy_id": pol, "group_ids": [eng]})).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    assert!(r.body["client_secret"].as_str().unwrap().starts_with("lsec_"));
    assert_eq!(r.body["group_ids"], json!([eng]));
    let id = r.body["id"].as_str().unwrap().to_string();
    let secret = r.body["client_secret"].as_str().unwrap().to_string();
    let stored: Vec<u8> = sqlx::query_scalar("SELECT client_secret_hash FROM apps WHERE id = $1::uuid").bind(&id).fetch_one(&t.pool).await.unwrap();
    assert_ne!(stored, secret.as_bytes(), "secret stored hashed");
    let sens = t.policy("Sensitive data").await;
    let r = t.patch(&format!("/api/v1/apps/{id}"), &c, json!({"policy_id": sens, "group_ids": [], "redirect_uris": ["https://t.example.com/cb"]})).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!((r.body["policy"]["name"].as_str(), r.body["group_ids"].as_array().map(Vec::len)), (Some("Sensitive data"), Some(0)));
    assert!(r.body.get("client_secret").is_none());

    let r = t.get("/api/v1/network-zones", &c).await;
    let zones = r.body["items"].as_array().unwrap();
    assert_eq!(zones.len(), 3);
    assert!(zones.iter().any(|z| z["name"] == "Anywhere" && z["is_default"] == true));
    assert!(zones.iter().any(|z| z["name"] == "VPN" && z["cidrs"].as_array().map(Vec::len) == Some(2)));
}

#[sqlx::test(migrations = "./migrations")]
async fn app_and_zone_errors(pool: PgPool) {
    let t = T::seeded(pool).await;
    let c = t.admin().await;
    assert_eq!(t.send(Req::new(Method::GET, "/api/v1/apps")).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(t.send(Req::new(Method::GET, "/api/v1/network-zones")).await.status, StatusCode::UNAUTHORIZED);
    let pol = t.policy("Standard access").await;
    let r = t.post("/api/v1/apps", &c, json!({"display_name": "wiki", "redirect_uris": ["https://w.example.com/cb"], "policy_id": pol})).await;
    assert_eq!((r.status, r.problem().as_str()), (StatusCode::CONFLICT, "name-taken"));
    let r = t.post("/api/v1/apps", &c, json!({"display_name": "X", "redirect_uris": ["http://evil.example/cb"], "policy_id": Uuid::now_v7()})).await;
    assert!(r.body["errors"]["redirect_uris.0"].is_string(), "{:?}", r.body);
    let r = t.post("/api/v1/apps", &c, json!({"display_name": "X", "redirect_uris": ["https://x.example/cb"], "policy_id": Uuid::now_v7()})).await;
    assert!(r.body["errors"]["policy_id"].is_string());
    let r = t.post("/api/v1/apps", &c, json!({"display_name": "X", "redirect_uris": [], "policy_id": pol})).await;
    assert!(r.body["errors"]["redirect_uris"].is_string());
    let missing = Uuid::now_v7();
    assert_eq!(t.patch(&format!("/api/v1/apps/{missing}"), &c, json!({"display_name": "Q"})).await.status, StatusCode::NOT_FOUND);
    let wiki = t.app_id("Wiki").await;
    assert_eq!(t.patch(&format!("/api/v1/apps/{wiki}"), &c, json!({"display_name": "CRM"})).await.problem(), "name-taken");
}

// ------------------------------------------------------------------ policies

fn rule(id: Uuid, name: &str, conditions: Value, action: Value) -> Value {
    json!({"id": id, "name": name, "enabled": true, "conditions": conditions, "action": action})
}

#[sqlx::test(migrations = "./migrations")]
async fn policies_list_create_get(pool: PgPool) {
    let t = T::seeded(pool).await;
    let c = t.admin().await;
    let r = t.get("/api/v1/policies", &c).await;
    let std = r.body["items"].as_array().unwrap().iter().find(|p| p["name"] == "Standard access").unwrap().clone();
    assert_eq!((std["app_count"].as_i64(), std["published_version"].as_i64()), (Some(7), Some(3)));
    assert_eq!(std["draft_change_count"], 4);
    let r = t.post("/api/v1/policies", &c, json!({"name": "Lab", "default_action": {"type": "deny"}})).await;
    assert_eq!(r.status, StatusCode::CREATED);
    assert_eq!(r.body["published"]["version"], 1);
    assert_eq!(r.body["draft"], json!({"based_on_version": 1, "revision": 0, "has_changes": false, "updated_at": null,
        "rules": [], "default_action": {"type": "deny"}, "changes": []}));
    let id = std["id"].as_str().unwrap();
    let r = t.get(&format!("/api/v1/policies/{id}"), &c).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["apps"].as_array().map(Vec::len), Some(7));
    assert_eq!(r.body["draft"]["has_changes"], true);
    let kinds: Vec<&str> = r.body["draft"]["changes"].as_array().unwrap().iter().map(|c| c["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, vec!["added", "edited", "added", "disabled"]);
    assert_eq!(r.body["draft"]["updated_by"]["display_name"], "Lintel Admin");
}

#[sqlx::test(migrations = "./migrations")]
async fn policy_errors(pool: PgPool) {
    let t = T::seeded(pool).await;
    let c = t.admin().await;
    assert_eq!(t.send(Req::new(Method::GET, "/api/v1/policies")).await.status, StatusCode::UNAUTHORIZED);
    let r = t.post("/api/v1/policies", &c, json!({"name": "standard ACCESS"})).await;
    assert_eq!((r.status, r.problem().as_str()), (StatusCode::CONFLICT, "name-taken"));
    let r = t.post("/api/v1/policies", &c, json!({"name": "Bad", "default_action": {"type": "mfa"}})).await;
    assert!(r.body["errors"]["default_action"].is_string());
    let r = t.post("/api/v1/policies", &c, json!({"name": "Bad", "default_action": {"type": "maybe"}})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(t.get(&format!("/api/v1/policies/{}", Uuid::now_v7()), &c).await.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = "./migrations")]
async fn draft_save_discard_and_conflicts(pool: PgPool) {
    let t = T::seeded(pool).await;
    let c = t.admin().await;
    let id = t.policy("Sensitive data").await;
    let path = format!("/api/v1/policies/{id}/draft");
    let r1 = Uuid::now_v7();
    let rules = json!([rule(r1, "Block high risk", json!([{"field": "risk", "op": "gte", "values": ["high"]}]), json!({"type": "deny"}))]);
    let r = t.put(&path, &c, json!({"revision": 0, "rules": rules, "default_action": {"type": "allow"}})).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!((r.body["revision"].as_i64(), r.body["has_changes"].as_bool()), (Some(1), Some(true)));
    assert!(r.body["changes"].as_array().unwrap().iter().any(|c| c["kind"] == "default_changed"));
    let r = t.put(&path, &c, json!({"revision": 1, "rules": rules, "default_action": {"type": "deny"}})).await;
    assert_eq!(r.body["revision"], 2);
    // stale revision
    let r = t.put(&path, &c, json!({"revision": 1, "rules": rules, "default_action": {"type": "deny"}})).await;
    assert_eq!((r.status, r.problem().as_str()), (StatusCode::CONFLICT, "draft-conflict"));
    // grammar violations carry field paths
    let bad = json!([rule(Uuid::now_v7(), "x", json!([{"field": "group", "op": "in", "values": ["nope"]}]), json!({"type": "allow"}))]);
    let r = t.put(&path, &c, json!({"revision": 2, "rules": bad, "default_action": {"type": "deny"}})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(r.body["errors"]["rules.0.conditions.0"].is_string(), "{:?}", r.body);
    let r = t.put(&path, &c, json!({"revision": 2, "rules": [{"id": "x"}], "default_action": {"type": "deny"}})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(t.put(&format!("/api/v1/policies/{}/draft", Uuid::now_v7()), &c, json!({"revision": 0, "rules": [], "default_action": {"type": "deny"}})).await.status, StatusCode::NOT_FOUND);
    // discard
    let r = t.delete(&path, &c).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!((r.body["revision"].as_i64(), r.body["has_changes"].as_bool()), (Some(0), Some(false)));
    assert_eq!(r.body["rules"].as_array().map(Vec::len), Some(5));
    assert_eq!(t.delete(&format!("/api/v1/policies/{}/draft", Uuid::now_v7()), &c).await.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = "./migrations")]
async fn publish_history_revert(pool: PgPool) {
    let t = T::seeded(pool).await;
    let c = t.admin().await;
    let id = t.policy("Standard access").await;
    let base = format!("/api/v1/policies/{id}/versions");
    // version conflict
    let r = t.post(&base, &c, json!({"based_on_version": 2, "draft_revision": 3})).await;
    assert_eq!((r.status, r.problem().as_str()), (StatusCode::CONFLICT, "version-conflict"));
    // stale draft revision
    let r = t.post(&base, &c, json!({"based_on_version": 3, "draft_revision": 2})).await;
    assert_eq!(r.problem(), "draft-conflict");
    let r = t.post(&base, &c, json!({"based_on_version": 3})).await;
    assert!(r.body["errors"]["draft_revision"].is_string());
    // publish the seeded draft
    let r = t.post(&base, &c, json!({"based_on_version": 3, "draft_revision": 3})).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.body);
    assert_eq!((r.body["version"].as_i64(), r.body["change_count"].as_i64()), (Some(4), Some(4)));
    assert_eq!(r.body["rules"].as_array().map(Vec::len), Some(6));
    assert_eq!(r.body["published_by"]["display_name"], "Lintel Admin");
    let p = t.get(&format!("/api/v1/policies/{id}"), &c).await;
    assert_eq!((p.body["published"]["version"].as_i64(), p.body["draft"]["revision"].as_i64()), (Some(4), Some(0)));
    // nothing left to publish
    let r = t.post(&base, &c, json!({"based_on_version": 4, "draft_revision": 0})).await;
    assert_eq!((r.status, r.problem().as_str()), (StatusCode::UNPROCESSABLE_ENTITY, "no-changes"));
    // history newest first, paginated
    let r = t.get(&format!("{base}?limit=2"), &c).await;
    let vs: Vec<i64> = r.body["items"].as_array().unwrap().iter().map(|v| v["version"].as_i64().unwrap()).collect();
    assert_eq!(vs, vec![4, 3]);
    let cur = r.body["next_cursor"].as_str().unwrap();
    let r = t.get(&format!("{base}?limit=2&cursor={cur}"), &c).await;
    let vs: Vec<i64> = r.body["items"].as_array().unwrap().iter().map(|v| v["version"].as_i64().unwrap()).collect();
    assert_eq!((vs, r.body["next_cursor"].clone()), (vec![2, 1], Value::Null));
    // one version
    let r = t.get(&format!("{base}/3"), &c).await;
    assert_eq!((r.status, r.body["rules"].as_array().map(Vec::len)), (StatusCode::OK, Some(4)));
    assert_eq!(t.get(&format!("{base}/99"), &c).await.status, StatusCode::NOT_FOUND);
    assert_eq!(t.get(&format!("/api/v1/policies/{}/versions", Uuid::now_v7()), &c).await.status, StatusCode::NOT_FOUND);
    // revert to v3 = new v5 with v3's rules
    let r = t.post(&base, &c, json!({"based_on_version": 4, "source_version": 3})).await;
    assert_eq!(r.status, StatusCode::CREATED);
    assert_eq!((r.body["version"].as_i64(), r.body["source_version"].as_i64()), (Some(5), Some(3)));
    assert!(r.body["summary"].as_str().unwrap().starts_with("Reverted to v3"));
    let r = t.post(&base, &c, json!({"based_on_version": 5, "source_version": 42})).await;
    assert!(r.body["errors"]["source_version"].is_string());
    assert_eq!(t.post(&format!("/api/v1/policies/{}/versions", Uuid::now_v7()), &c, json!({"based_on_version": 1})).await.status, StatusCode::NOT_FOUND);
    // versions are immutable at the database level
    assert!(sqlx::query("UPDATE policy_versions SET summary = 'x'").execute(&t.pool).await.is_err());
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_events WHERE action = 'policy.published'").fetch_one(&t.pool).await.unwrap();
    assert_eq!(n, 2);
}

#[sqlx::test(migrations = "./migrations")]
async fn simulate(pool: PgPool) {
    let t = T::seeded(pool).await;
    let c = t.admin().await;
    let id = t.policy("Standard access").await;
    let (user, _) = t.member_only_of("Contractors", true).await;
    let wiki = t.app_id("Wiki").await;
    let anywhere = t.zone("Anywhere").await;
    let ctx = json!({"user_id": user, "app_id": wiki, "zone_id": anywhere, "country": "DE", "platform": "windows", "risk": "low"});
    let path = format!("/api/v1/policies/{id}/simulate");
    // stored draft: contractors off-network blocked; published: MFA
    let r = t.post(&path, &c, json!({"context": ctx})).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!((r.body["evaluated"].as_str(), r.body["app_uses_policy"].as_bool()), (Some("draft"), Some(true)));
    assert_eq!(r.body["decision"]["outcome"], "deny");
    assert_eq!(r.body["decision"]["matched_rule_name"], "Contractors off-network blocked");
    assert_eq!(r.body["published"]["outcome"], "mfa");
    assert_eq!(r.body["published"]["version"], 3);
    let steps = r.body["trace"]["steps"].as_array().unwrap();
    assert_eq!(steps.last().unwrap()["status"], "matched");
    assert_eq!(steps[1]["conditions"][0]["actual"], "DE");
    // published
    let r = t.post(&path, &c, json!({"against": "published", "context": ctx})).await;
    assert_eq!((r.body["evaluated"].as_str(), r.body["decision"]["outcome"].as_str()), (Some("published"), Some("mfa")));
    assert!(r.body.get("published").is_none());
    // unsaved rules from the request
    let r = t.post(&path, &c, json!({"rules": [], "default_action": {"type": "allow"}, "context": ctx})).await;
    assert_eq!((r.body["evaluated"].as_str(), r.body["decision"]["reason"].as_str()), (Some("request"), Some("default_rule")));
    // app guarded by another policy -> hypothetical
    let payroll = t.app_id("Payroll").await;
    let mut ctx2 = ctx.clone();
    ctx2["app_id"] = json!(payroll);
    let r = t.post(&path, &c, json!({"context": ctx2})).await;
    assert_eq!((r.body["app_uses_policy"].as_bool(), r.body["decision"]["reason"].as_str()), (Some(false), Some("not_assigned")));
}

#[sqlx::test(migrations = "./migrations")]
async fn simulate_errors(pool: PgPool) {
    let t = T::seeded(pool).await;
    let c = t.admin().await;
    let id = t.policy("Standard access").await;
    let wiki = t.app_id("Wiki").await;
    let ctx = json!({"user_id": Uuid::now_v7(), "app_id": wiki, "zone_id": Uuid::now_v7(), "country": "de", "platform": "windows", "risk": "low"});
    let r = t.post(&format!("/api/v1/policies/{id}/simulate"), &c, json!({"context": ctx})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    for k in ["context.user_id", "context.zone_id", "context.country"] {
        assert!(r.body["errors"][k].is_string(), "{k}");
    }
    let r = t.post(&format!("/api/v1/policies/{id}/simulate"), &c, json!({"context": {"platform": "beos"}})).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    let r = t.post(&format!("/api/v1/policies/{}/simulate", Uuid::now_v7()), &c, json!({"context": ctx})).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = "./migrations")]
async fn impact(pool: PgPool) {
    let t = T::seeded(pool).await;
    let c = t.admin().await;
    let id = t.policy("Standard access").await;
    let con = t.group("Contractors").await;
    let path = format!("/api/v1/policies/{id}/impact");
    let r = t.post(&path, &c, json!({"expand_group_ids": [con]})).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.body);
    assert_eq!(r.body["baseline_version"], 3);
    assert_eq!(r.body["apps"].as_array().map(Vec::len), Some(7));
    assert_eq!(r.body["groups"].as_array().map(Vec::len), Some(8));
    let counters = &r.body["counters"];
    assert!(counters["newly_denied"].as_i64().unwrap() > 0, "{counters}");
    assert!(counters["newly_mfa"].as_i64().unwrap() > 0, "{counters}");
    assert_eq!(counters["evaluated_pairs"], 120 * 7);
    let con_row = r.body["groups"].as_array().unwrap().iter().find(|g| g["name"] == "Contractors").unwrap();
    assert_eq!(con_row["cells"].as_array().map(Vec::len), Some(7));
    assert_eq!(r.body["expanded"][0]["group_id"], json!(con));
    assert_eq!(r.body["expanded"][0]["users"].as_array().map(Vec::len), Some(14));
    assert_eq!(r.body["context"]["platform"], "windows");
    assert!(r.body["computed_ms"].is_i64());
    // request rules identical to published -> no change
    let published = t.get(&format!("/api/v1/policies/{id}/versions/3"), &c).await;
    let r = t.post(&path, &c, json!({"rules": published.body["rules"], "default_action": published.body["default_action"],
        "context": {"platform": "ios", "risk": "medium", "country": "GB"}})).await;
    assert_eq!(r.body["counters"]["changed_pairs"], 0);
    assert_eq!(r.body["context"]["country"], "GB");
}

#[sqlx::test(migrations = "./migrations")]
async fn impact_errors(pool: PgPool) {
    let t = T::seeded(pool).await;
    let c = t.admin().await;
    let id = t.policy("Standard access").await;
    let ids: Vec<Uuid> = (0..11).map(|_| Uuid::now_v7()).collect();
    let r = t.post(&format!("/api/v1/policies/{id}/impact"), &c, json!({"expand_group_ids": ids})).await;
    assert!(r.body["errors"]["expand_group_ids"].is_string());
    let r = t.post(&format!("/api/v1/policies/{id}/impact"), &c, json!({"context": {"zone_id": Uuid::now_v7()}})).await;
    assert!(r.body["errors"]["context.zone_id"].is_string());
    let r = t.post(&format!("/api/v1/policies/{id}/impact"), &c, json!({"rules": [rule(Uuid::now_v7(), "", json!([]), json!({"type": "allow"}))]})).await;
    assert!(r.body["errors"]["rules.0.name"].is_string());
    assert_eq!(t.post(&format!("/api/v1/policies/{}/impact", Uuid::now_v7()), &c, json!({})).await.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = "./migrations")]
async fn empty_database_works(pool: PgPool) {
    // No seed: bootstrap an admin directly, then exercise the empty states.
    let t = T::new(pool).await;
    let hash = lintel_api::crypto::hash_password("bootstrap-password").unwrap();
    sqlx::query("INSERT INTO users (id, email, display_name, country, is_admin, password_hash) VALUES ($1, 'root@example.com', 'Root', 'US', true, $2)")
        .bind(Uuid::now_v7()).bind(hash).execute(&t.pool).await.unwrap();
    let c = t.login_as("root@example.com", "bootstrap-password").await;
    let r = t.get("/api/v1/overview", &c).await;
    assert_eq!(r.body["counts"]["apps"], 0);
    let p = t.post("/api/v1/policies", &c, json!({"name": "Only"})).await;
    let pid = p.body["id"].as_str().unwrap();
    let r = t.post(&format!("/api/v1/policies/{pid}/impact"), &c, json!({})).await;
    assert_eq!((r.status, r.body["counters"]["evaluated_pairs"].as_i64()), (StatusCode::OK, Some(0)));
    assert_eq!(t.get("/api/v1/audit-events", &c).await.body["items"], json!([]));
}
