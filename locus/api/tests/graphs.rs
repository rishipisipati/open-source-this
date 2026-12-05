//! Graph library, autosave, duplicate, thumbnail and sharing endpoints (happy + error paths).
//! Every checked response is validated against handoff/arch/openapi.yaml (`expect`).

mod common;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use common::{expect, TestApp, ORIGIN};
use serde_json::{json, Value};

async fn id_of(app: &TestApp, title: &str) -> i64 {
    sqlx::query_scalar("SELECT id FROM graphs WHERE title = $1").bind(title).fetch_one(&app.pool).await.unwrap()
}

/// A graph owned by another user.
async fn foreign_graph(app: &TestApp) -> i64 {
    let uid: i64 = sqlx::query_scalar(
        "INSERT INTO users (email, name, password_hash) VALUES ('other@locus.dev', 'Other', '$argon2id$x') RETURNING id",
    )
    .fetch_one(&app.pool)
    .await
    .unwrap();
    sqlx::query_scalar(
        r#"INSERT INTO graphs (owner_id, title, state) VALUES ($1, 'Secret',
           '{"schema_version":1,"expressions":[],"viewport":{"xmin":-1,"xmax":1,"ymin":-1,"ymax":1},"settings":{"grid":true,"axis_labels":true}}')
           RETURNING id"#,
    )
    .bind(uid)
    .fetch_one(&app.pool)
    .await
    .unwrap()
}

fn sample_state() -> Value {
    json!({
        "schema_version": 1,
        "expressions": [
            {"id": "e1", "text": "a = 2", "slider": {"min": -5, "max": 5, "step": 0.1}},
            {"id": "e2", "text": "y = a sin(x)", "color": 1}
        ],
        "viewport": {"xmin": -10, "xmax": 10, "ymin": -6.25, "ymax": 6.25},
        "settings": {"grid": true, "axis_labels": true, "degrees": false}
    })
}

#[tokio::test]
async fn list_search_and_paginate() {
    let app = TestApp::authed().await;
    let r = app.get("/api/graphs").await;
    expect("GET", "/api/graphs", &r, 200);
    let items = r.body["items"].as_array().unwrap();
    assert_eq!(items.len(), 12, "seeded demo graphs");
    assert!(r.body["next_cursor"].is_null());
    assert_eq!(items.iter().filter(|g| g["share_slug"].is_string()).count(), 3, "three shared");
    assert!(items[0]["thumbnail_url"].as_str().unwrap().contains("?v="));
    let r = app.get("/api/graphs?q=TEA").await;
    expect("GET", "/api/graphs", &r, 200);
    assert_eq!(r.body["items"].as_array().unwrap().len(), 1);
    assert_eq!(r.body["items"][0]["sample"], true);
    let r = app.get("/api/graphs?q=%25").await;
    assert_eq!(r.body["items"].as_array().unwrap().len(), 0, "LIKE wildcards are escaped");
    let p1 = app.get("/api/graphs?limit=5").await;
    expect("GET", "/api/graphs", &p1, 200);
    let cursor = p1.body["next_cursor"].as_str().unwrap().to_string();
    let p2 = app.get(&format!("/api/graphs?limit=5&cursor={cursor}")).await;
    expect("GET", "/api/graphs", &p2, 200);
    assert_ne!(p1.body["items"][0]["id"], p2.body["items"][0]["id"]);
    let p3 = app.get(&format!("/api/graphs?limit=5&cursor={}", p2.body["next_cursor"].as_str().unwrap())).await;
    assert_eq!(p3.body["items"].as_array().unwrap().len(), 2);
    assert!(p3.body["next_cursor"].is_null());
    expect("GET", "/api/graphs", &app.get("/api/graphs?limit=0").await, 400);
    expect("GET", "/api/graphs", &app.get("/api/graphs?cursor=bogus").await, 400);
    let anon = TestApp::new().await;
    expect("GET", "/api/graphs", &anon.get("/api/graphs").await, 401);
}

#[tokio::test]
async fn create_get_and_errors() {
    let app = TestApp::authed().await;
    let r = app.post("/api/graphs", json!({})).await;
    expect("POST", "/api/graphs", &r, 201);
    assert_eq!(r.body["title"], "Untitled graph");
    assert_eq!(r.body["revision"], 1);
    assert_eq!(r.body["state"]["expressions"], json!([]));
    let loc = r.headers.get(header::LOCATION).unwrap().to_str().unwrap().to_string();
    let got = app.get(&loc).await;
    expect("GET", "/api/graphs/{id}", &got, 200);
    let r = app.post("/api/graphs", json!({"title": "  From example ", "state": sample_state(), "sample": true})).await;
    expect("POST", "/api/graphs", &r, 201);
    assert_eq!((r.body["title"].as_str(), r.body["sample"].as_bool()), (Some("From example"), Some(true)));
    assert_eq!(r.body["state"]["expressions"][0]["slider"]["max"], 5.0);
    let r = app.post("/api/graphs", json!({"title": "   "})).await;
    expect("POST", "/api/graphs", &r, 422);
    assert!(r.body["errors"]["title"].is_array());
    let mut bad = sample_state();
    bad["expressions"][1]["id"] = json!("e1");
    bad["viewport"]["xmax"] = json!(-20);
    let r = app.post("/api/graphs", json!({"state": bad})).await;
    expect("POST", "/api/graphs", &r, 422);
    assert!(r.body["errors"]["state.expressions[1].id"].is_array() && r.body["errors"]["state.viewport"].is_array());
    let r = app.post("/api/graphs", json!({"state": {"expressions": "nope"}})).await;
    expect("POST", "/api/graphs", &r, 422);
    let huge = json!({"title": "x".repeat(1 << 20)});
    expect("POST", "/api/graphs", &app.post("/api/graphs", huge).await, 413);
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/graphs")
        .header(header::COOKIE, app.cookie.clone().unwrap())
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{}"))
        .unwrap();
    expect("POST", "/api/graphs", &app.send(req).await, 403);
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/graphs")
        .header(header::ORIGIN, ORIGIN)
        .header(header::COOKIE, app.cookie.clone().unwrap())
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{not json"))
        .unwrap();
    expect("POST", "/api/graphs", &app.send(req).await, 400);
    let anon = TestApp::new().await;
    expect("POST", "/api/graphs", &anon.post("/api/graphs", json!({})).await, 401);
    expect("GET", "/api/graphs/{id}", &app.get("/api/graphs/999999").await, 404);
    expect("GET", "/api/graphs/{id}", &app.get("/api/graphs/abc").await, 404);
    let other = foreign_graph(&app).await;
    expect("GET", "/api/graphs/{id}", &app.get(&format!("/api/graphs/{other}")).await, 404);
    expect("GET", "/api/graphs/{id}", &anon.get(&format!("/api/graphs/{other}")).await, 401);
}

#[tokio::test]
async fn autosave_checkpoints_and_conflicts() {
    let app = TestApp::authed().await;
    let g = app.post("/api/graphs", json!({"title": "Draft", "state": sample_state()})).await;
    let id = g.body["id"].as_i64().unwrap();
    let url = format!("/api/graphs/{id}");
    let r = app.patch(&url, json!({"base_revision": 1, "title": "Renamed"})).await;
    expect("PATCH", "/api/graphs/{id}", &r, 200);
    assert_eq!((r.body["revision"].as_i64(), r.body["title"].as_str()), (Some(2), Some("Renamed")));
    assert!(r.body["checkpoint"].is_null(), "title-only saves never checkpoint");
    let mut s = sample_state();
    s["expressions"][0]["text"] = json!("a = 3");
    let r = app.patch(&url, json!({"base_revision": 2, "state": s})).await;
    expect("PATCH", "/api/graphs/{id}", &r, 200);
    assert_eq!(r.body["checkpoint"]["kind"], "auto", "first state change checkpoints the pre-save state");
    assert_eq!(r.body["checkpoint"]["seq"], 1);
    let v1 = app.get(&format!("{url}/versions/1")).await;
    assert_eq!(v1.body["state"]["expressions"][0]["text"], "a = 2");
    s["expressions"][0]["text"] = json!("a = 4");
    let r = app.patch(&url, json!({"base_revision": 3, "state": s})).await;
    expect("PATCH", "/api/graphs/{id}", &r, 200);
    assert!(r.body["checkpoint"].is_null(), "newest version is younger than 10 minutes");
    // make the newest version old: the next change checkpoints again
    sqlx::query("UPDATE graph_versions SET created_at = now() - interval '11 minutes' WHERE graph_id = $1")
        .bind(id)
        .execute(&app.pool)
        .await
        .unwrap();
    s["expressions"][0]["text"] = json!("a = 5");
    let r = app.patch(&url, json!({"base_revision": 4, "state": s})).await;
    assert_eq!(r.body["checkpoint"]["seq"], 2);
    let stale = app.patch(&url, json!({"base_revision": 2, "title": "Late"})).await;
    expect("PATCH", "/api/graphs/{id}", &stale, 409);
    assert_eq!(stale.body["current_revision"], 5);
    assert!(stale.body["type"].as_str().unwrap().ends_with("stale-revision"));
    expect("PATCH", "/api/graphs/{id}", &app.patch(&url, json!({"base_revision": 5})).await, 422);
    expect("PATCH", "/api/graphs/{id}", &app.patch(&url, json!({"base_revision": 5, "title": ""})).await, 422);
    expect("PATCH", "/api/graphs/{id}", &app.patch("/api/graphs/999999", json!({"base_revision": 1, "title": "x"})).await, 404);
    let other = foreign_graph(&app).await;
    let r = app.patch(&format!("/api/graphs/{other}"), json!({"base_revision": 1, "title": "Mine now"})).await;
    expect("PATCH", "/api/graphs/{id}", &r, 404);
}

#[tokio::test]
async fn delete_and_duplicate() {
    let app = TestApp::authed().await;
    let id = id_of(&app, "Sine transformations").await;
    let r = app.call(Method::POST, &format!("/api/graphs/{id}/duplicate"), None).await;
    expect("POST", "/api/graphs/{id}/duplicate", &r, 201);
    assert_eq!(r.body["title"], "Copy of Sine transformations");
    assert!(r.body["share_slug"].is_null());
    assert_eq!(r.body["revision"], 1);
    let copy = r.body["id"].as_i64().unwrap();
    let hist = app.get(&format!("/api/graphs/{copy}/versions")).await;
    assert_eq!(hist.body, json!([]), "no history on a duplicate");
    let r = app.call(Method::POST, "/api/graphs/999999/duplicate", None).await;
    expect("POST", "/api/graphs/{id}/duplicate", &r, 404);
    let r = app.delete(&format!("/api/graphs/{copy}")).await;
    expect("DELETE", "/api/graphs/{id}", &r, 204);
    expect("GET", "/api/graphs/{id}", &app.get(&format!("/api/graphs/{copy}")).await, 404);
    expect("DELETE", "/api/graphs/{id}", &app.delete(&format!("/api/graphs/{copy}")).await, 404);
    // deleting a graph removes its history
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM graph_versions WHERE graph_id = $1").bind(id).fetch_one(&app.pool).await.unwrap();
    assert_eq!(n, 4);
    expect("DELETE", "/api/graphs/{id}", &app.delete(&format!("/api/graphs/{id}")).await, 204);
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM graph_versions WHERE graph_id = $1").bind(id).fetch_one(&app.pool).await.unwrap();
    assert_eq!(n, 0);
    let other = foreign_graph(&app).await;
    expect("DELETE", "/api/graphs/{id}", &app.delete(&format!("/api/graphs/{other}")).await, 404);
}

#[tokio::test]
async fn thumbnails_render_store_and_theme() {
    let app = TestApp::authed().await;
    let list = app.get("/api/graphs").await;
    for g in list.body["items"].as_array().unwrap() {
        let r = app.get(g["thumbnail_url"].as_str().unwrap()).await;
        expect("GET", "/api/graphs/{id}/thumbnail.svg", &r, 200);
        let svg = r.body.as_str().unwrap();
        assert!(svg.starts_with("<svg") && svg.contains("<style>") && svg.contains("#fcfcfe"), "{}", g["title"]);
        assert_eq!(r.headers.get(header::CACHE_CONTROL).unwrap(), "private, max-age=86400");
    }
    let id = id_of(&app, "Implicit heart").await;
    let stored: Option<i64> = sqlx::query_scalar("SELECT thumbnail_revision FROM graphs WHERE id = $1").bind(id).fetch_one(&app.pool).await.unwrap();
    assert_eq!(stored, Some(1), "rendered thumbnails are stored without bumping the revision");
    let r = app.get(&format!("/api/graphs/{id}/thumbnail.svg?theme=dark&v=1")).await;
    expect("GET", "/api/graphs/{id}/thumbnail.svg", &r, 200);
    assert!(r.body.as_str().unwrap().contains("#0b0c10"));
    expect("GET", "/api/graphs/{id}/thumbnail.svg", &app.get("/api/graphs/999999/thumbnail.svg").await, 404);
    let anon = TestApp::new().await;
    expect("GET", "/api/graphs/{id}/thumbnail.svg", &anon.get(&format!("/api/graphs/{id}/thumbnail.svg")).await, 401);
}

#[tokio::test]
async fn sharing_on_off_and_public_view() {
    let mut app = TestApp::authed().await;
    let id = id_of(&app, "Implicit heart").await;
    let url = format!("/api/graphs/{id}/share");
    let r = app.put(&url, json!({"public": true})).await;
    expect("PUT", "/api/graphs/{id}/share", &r, 200);
    let slug = r.body["share_slug"].as_str().unwrap().to_string();
    assert_eq!(slug.len(), 16);
    let again = app.put(&url, json!({"public": true})).await;
    assert_eq!(again.body["share_slug"], slug.as_str(), "turning on again keeps the slug");
    // same database, no cookie: the public view needs no session
    let cookie = app.cookie.take();
    let p = app.get(&format!("/api/public/graphs/{slug}")).await;
    app.cookie = cookie;
    expect("GET", "/api/public/graphs/{slug}", &p, 200);
    assert_eq!(p.body["title"], "Implicit heart");
    assert!(p.body.get("owner_id").is_none());
    let rev: i64 = sqlx::query_scalar("SELECT revision FROM graphs WHERE id = $1").bind(id).fetch_one(&app.pool).await.unwrap();
    assert_eq!(rev, 1, "sharing never bumps the revision");
    let off = app.put(&url, json!({"public": false})).await;
    expect("PUT", "/api/graphs/{id}/share", &off, 200);
    assert!(off.body["share_slug"].is_null());
    let cookie = app.cookie.take();
    expect("GET", "/api/public/graphs/{slug}", &app.get(&format!("/api/public/graphs/{slug}")).await, 404);
    expect("GET", "/api/public/graphs/{slug}", &app.get("/api/public/graphs/not-a-slug").await, 404);
    app.cookie = cookie;
    let on = app.put(&url, json!({"public": true})).await;
    assert_ne!(on.body["share_slug"], slug.as_str(), "a fresh slug after turning off");
    expect("PUT", "/api/graphs/{id}/share", &app.put(&url, json!({"public": "yes"})).await, 422);
    assert_eq!(on.body["profile"], json!({"mode": "view", "disabled": []}));
    expect("PUT", "/api/graphs/{id}/share", &app.put("/api/graphs/999999/share", json!({"public": true})).await, 404);
    let anon = TestApp::new().await;
    let r = anon.put(&url, json!({"public": true})).await;
    expect("PUT", "/api/graphs/{id}/share", &r, 401);
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn share_profile_set_kept_and_validated() {
    let app = TestApp::authed().await;
    let id = id_of(&app, "Implicit heart").await;
    let url = format!("/api/graphs/{id}/share");
    let profile = json!({"mode": "explore", "disabled": ["implicit", "points_of_interest"]});
    let r = app.put(&url, json!({"public": true, "profile": profile})).await;
    expect("PUT", "/api/graphs/{id}/share", &r, 200);
    assert_eq!(r.body["profile"], profile);
    let slug = r.body["share_slug"].as_str().unwrap().to_string();
    // omitted profile = unchanged; turning sharing off keeps it
    let off = app.put(&url, json!({"public": false})).await;
    assert_eq!(off.body["profile"], profile);
    let g = app.get(&format!("/api/graphs/{id}")).await;
    expect("GET", "/api/graphs/{id}", &g, 200);
    assert_eq!(g.body["share_profile"], profile);
    let on = app.put(&url, json!({"public": true})).await;
    let slug2 = on.body["share_slug"].as_str().unwrap().to_string();
    assert_ne!(slug, slug2);
    let p = app.get(&format!("/api/public/graphs/{slug2}")).await;
    expect("GET", "/api/public/graphs/{slug}", &p, 200);
    assert_eq!(p.body["profile"], profile);
    for bad in [
        json!({"mode": "edit", "disabled": []}),
        json!({"mode": "view", "disabled": ["sliders"]}),
        json!({"mode": "view", "disabled": ["tables", "tables"]}),
        json!({"mode": "view"}),
    ] {
        let r = app.put(&url, json!({"public": true, "profile": bad})).await;
        expect("PUT", "/api/graphs/{id}/share", &r, 422);
    }
    assert_eq!(app.put(&url, json!({"public": true})).await.body["profile"], profile, "rejected profiles change nothing");
}
