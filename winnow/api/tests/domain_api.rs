//! Domain API integration tests: a happy and an error path for every operation, each response
//! validated against handoff/arch/openapi.yaml (`expect`). The template DB holds the seeded demo
//! (WINNOW_CORPUS_SIZE=400 by default in tests): corpus, saved searches, a partly coded batch, a
//! trained model and one finished production.

mod common;

use axum::body::Body;
use axum::http::{header, Method, Request};
use common::{expect, TestApp, ORIGIN};
use serde_json::{json, Value};

async fn scalar(app: &TestApp, sql: &str) -> i64 {
    sqlx::query_scalar::<_, i64>(sql)
        .fetch_one(&app.pool)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"))
}

async fn reviewer() -> TestApp {
    let mut app = TestApp::new().await;
    app.login_as("riley.tan@winnow.example", "winnow-review-2026")
        .await;
    app
}

#[tokio::test]
async fn matter_summary_reindex_jobs_audit() {
    let anon = TestApp::new().await;
    expect("GET", "/api/matter", &anon.get("/api/matter").await, 401);
    let app = TestApp::authed().await;
    let r = app.get("/api/matter").await;
    expect("GET", "/api/matter", &r, 200);
    assert_eq!(r.body["corpus_kind"], "generated");
    let s = app.get("/api/matter/summary").await;
    expect("GET", "/api/matter/summary", &s, 200);
    let b = &s.body;
    assert_eq!(b["messages"], 400);
    assert!(b["exact_dup_copies"].as_i64().unwrap() > 0 && b["threads"].as_i64().unwrap() > 0);
    assert!(
        b["near_dup_groups"].as_i64().unwrap() > 0
            && b["privilege_suggested"].as_i64().unwrap() > 0
    );
    assert_eq!(b["index"]["stale"], false);
    let r = app.call(Method::POST, "/api/matter/reindex", None).await;
    expect("POST", "/api/matter/reindex", &r, 202);
    let job = app.wait_job(r.body["id"].as_i64().unwrap()).await;
    assert_eq!(job["status"], "succeeded", "{job}");
    expect(
        "GET",
        "/api/jobs/{jobId}",
        &app.get(&format!("/api/jobs/{}", job["id"])).await,
        200,
    );
    expect(
        "GET",
        "/api/jobs/{jobId}",
        &app.get("/api/jobs/999999").await,
        404,
    );
    sqlx::query(
        "INSERT INTO jobs (matter_id, kind, status) SELECT id, 'reindex', 'running' FROM matters",
    )
    .execute(&app.pool)
    .await
    .unwrap();
    expect(
        "POST",
        "/api/matter/reindex",
        &app.call(Method::POST, "/api/matter/reindex", None).await,
        409,
    );
    let rev = reviewer().await;
    expect(
        "POST",
        "/api/matter/reindex",
        &rev.call(Method::POST, "/api/matter/reindex", None).await,
        403,
    );
    let a = app.get("/api/audit?action=reindex&limit=5").await;
    expect("GET", "/api/audit", &a, 200);
    assert_eq!(a.body["items"][0]["action"], "reindex");
    let page = app.get("/api/audit?limit=2").await;
    let next = page.body["next_cursor"]
        .as_str()
        .expect("more pages")
        .to_string();
    expect(
        "GET",
        "/api/audit",
        &app.get(&format!("/api/audit?limit=2&cursor={next}")).await,
        200,
    );
    expect(
        "GET",
        "/api/audit",
        &app.get("/api/audit?action=nope").await,
        422,
    );
    expect(
        "GET",
        "/api/matter/summary",
        &anon.get("/api/matter/summary").await,
        401,
    );
    sqlx::query("DELETE FROM production_docs")
        .execute(&app.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM matters")
        .execute(&app.pool)
        .await
        .unwrap();
    expect("GET", "/api/matter", &app.get("/api/matter").await, 404);
}

#[tokio::test]
async fn search_filters_facets_and_errors() {
    let app = TestApp::authed().await;
    let r = app
        .post("/api/search", json!({"q": "containers", "limit": 5}))
        .await;
    expect("POST", "/api/search", &r, 200);
    let total = r.body["total"].as_i64().unwrap();
    assert!(total > 0 && r.body["hits"].as_array().unwrap().len() <= 5);
    let hit = &r.body["hits"][0];
    assert!(
        !hit["snippet"]["highlights"].as_array().unwrap().is_empty(),
        "{hit}"
    );
    let months = r.body["facets"]["month"].as_array().unwrap();
    assert!(months.len() >= 12, "zero-filled month span");
    let r2 = app
        .post(
            "/api/search",
            json!({"q": "containers", "collapse_duplicates": false}),
        )
        .await;
    expect("POST", "/api/search", &r2, 200);
    assert!(r2.body["total"].as_i64().unwrap() >= total);
    let all = app
        .post(
            "/api/search",
            json!({"filters": {"coding_status": ["responsive"]}, "sort": "date_desc"}),
        )
        .await;
    expect("POST", "/api/search", &all, 200);
    assert!(all.body["total"].as_i64().unwrap() > 0);
    assert!(all.body["hits"]
        .as_array()
        .unwrap()
        .iter()
        .all(|h| h["codes"]["status"] == "responsive"));
    let cust = all.body["facets"]["custodian"][0]["value"]
        .as_str()
        .unwrap()
        .to_string();
    let f = app
        .post("/api/search", json!({"q": "", "filters": {"custodian_ids": [cust.parse::<i64>().unwrap()], "has_attachment": true, "date_from": "2024-01-01", "date_to": "2025-12-31"}, "inclusive_only": true, "sort": "score"}))
        .await;
    expect("POST", "/api/search", &f, 200);
    let p = app
        .post(
            "/api/search",
            json!({"q": "", "filters": {"privileged": ["suggested"]}, "limit": 1}),
        )
        .await;
    expect("POST", "/api/search", &p, 200);
    assert!(p.body["total"].as_i64().unwrap() > 0 && p.body["next_cursor"].is_string());
    let bad = app.post("/api/search", json!({"q": "subject:("})).await;
    expect("POST", "/api/search", &bad, 422);
    assert!(bad.body["errors"]["q"].is_array());
    expect(
        "POST",
        "/api/search",
        &app.post(
            "/api/search",
            json!({"filters": {"date_from": "yesterday"}}),
        )
        .await,
        422,
    );
    expect(
        "POST",
        "/api/search",
        &app.post("/api/search", json!({"bogus": 1})).await,
        422,
    );
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/search")
        .header(header::ORIGIN, ORIGIN)
        .header(header::COOKIE, app.cookie.clone().unwrap())
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{"))
        .unwrap();
    expect("POST", "/api/search", &app.send(req).await, 400);
}

#[tokio::test]
async fn saved_searches_and_batches() {
    let app = TestApp::authed().await;
    let l = app.get("/api/saved-searches").await;
    expect("GET", "/api/saved-searches", &l, 200);
    assert!(l.body.as_array().unwrap().len() >= 4);
    let c = app
        .post(
            "/api/saved-searches",
            json!({"name": "Reefer", "q": "reefer", "filters": {"has_attachment": false}}),
        )
        .await;
    expect("POST", "/api/saved-searches", &c, 201);
    let sid = c.body["id"].as_i64().unwrap();
    expect(
        "POST",
        "/api/saved-searches",
        &app.post("/api/saved-searches", json!({"name": "Reefer"}))
            .await,
        409,
    );
    expect(
        "POST",
        "/api/saved-searches",
        &app.post("/api/saved-searches", json!({"name": ""})).await,
        422,
    );
    let b = app
        .post(
            "/api/batches",
            json!({"name": "Reefer batch", "saved_search_id": sid}),
        )
        .await;
    expect("POST", "/api/batches", &b, 201);
    assert_eq!(b.body["kind"], "search");
    let ids: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM documents WHERE is_primary ORDER BY id LIMIT 3")
            .fetch_all(&app.pool)
            .await
            .unwrap();
    let m = app
        .post(
            "/api/batches",
            json!({"name": "Manual", "document_ids": ids}),
        )
        .await;
    expect("POST", "/api/batches", &m, 201);
    assert_eq!(m.body["item_count"], 3);
    let s = app
        .post(
            "/api/batches",
            json!({"name": "Adhoc", "search": {"q": "invoice"}}),
        )
        .await;
    expect("POST", "/api/batches", &s, 201);
    expect(
        "POST",
        "/api/batches",
        &app.post(
            "/api/batches",
            json!({"name": "x", "document_ids": [99999999]}),
        )
        .await,
        404,
    );
    expect(
        "POST",
        "/api/batches",
        &app.post(
            "/api/batches",
            json!({"name": "x", "saved_search_id": sid, "document_ids": [1]}),
        )
        .await,
        422,
    );
    let list = app.get("/api/batches").await;
    expect("GET", "/api/batches", &list, 200);
    let seeded = list
        .body
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["name"] == "Shipment delays - first pass")
        .expect("seeded batch")
        .clone();
    assert!(
        seeded["coded_count"].as_i64().unwrap() > 0
            && seeded["coded_count"].as_i64() < seeded["item_count"].as_i64()
    );
    let q = app
        .get(&format!("/api/batches/{}/queue?limit=2", seeded["id"]))
        .await;
    expect("GET", "/api/batches/{id}/queue", &q, 200);
    let cur = q.body["next_cursor"].as_str().unwrap().to_string();
    let q2 = app
        .get(&format!(
            "/api/batches/{}/queue?limit=2&cursor={cur}",
            seeded["id"]
        ))
        .await;
    expect("GET", "/api/batches/{id}/queue", &q2, 200);
    assert_eq!(q2.body["items"][0]["position"], 2);
    expect(
        "GET",
        "/api/batches/{id}/queue",
        &app.get("/api/batches/999999/queue").await,
        404,
    );
    expect(
        "DELETE",
        "/api/saved-searches/{id}",
        &app.delete(&format!("/api/saved-searches/{sid}")).await,
        204,
    );
    expect(
        "DELETE",
        "/api/saved-searches/{id}",
        &app.delete(&format!("/api/saved-searches/{sid}")).await,
        404,
    );
}

#[tokio::test]
async fn queues_and_next_document() {
    let app = TestApp::authed().await;
    let p = app.get("/api/queue/prioritized?limit=3").await;
    expect("GET", "/api/queue/prioritized", &p, 200);
    let scores: Vec<f64> = p.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["score"].as_f64().unwrap())
        .collect();
    assert!(scores.windows(2).all(|w| w[0] >= w[1]), "{scores:?}");
    expect(
        "GET",
        "/api/queue/prioritized",
        &TestApp::new().await.get("/api/queue/prioritized").await,
        401,
    );
    let n = app.get("/api/queue/next?q=containers").await;
    expect("GET", "/api/queue/next", &n, 200);
    let first = n.body["item"]["doc_id"].as_i64().unwrap();
    assert_eq!(n.body["document"]["id"], first);
    assert_eq!(first, p.body["items"][0]["doc_id"].as_i64().unwrap());
    let n2 = app
        .get(&format!("/api/queue/next?after_doc_id={first}"))
        .await;
    expect("GET", "/api/queue/next", &n2, 200);
    assert_eq!(n2.body["item"]["doc_id"], p.body["items"][1]["doc_id"]);
    let back = app
        .get(&format!(
            "/api/queue/next?after_doc_id={}&direction=prev",
            n2.body["item"]["doc_id"]
        ))
        .await;
    assert_eq!(back.body["item"]["doc_id"], first);
    let bid = scalar(&app, "SELECT id FROM batches ORDER BY id LIMIT 1").await;
    let nb = app
        .get(&format!("/api/queue/next?batch_id={bid}&uncoded_only=true"))
        .await;
    expect("GET", "/api/queue/next", &nb, 200);
    assert_eq!(nb.body["item"]["codes"]["status"], "uncoded");
    let last = scalar(&app, &format!("SELECT document_id FROM batch_items WHERE batch_id = {bid} ORDER BY position DESC LIMIT 1")).await;
    let done = app
        .get(&format!(
            "/api/queue/next?batch_id={bid}&after_doc_id={last}"
        ))
        .await;
    expect("GET", "/api/queue/next", &done, 200);
    assert!(done.body["item"].is_null() && done.body["document"].is_null());
    expect(
        "GET",
        "/api/queue/next",
        &app.get("/api/queue/next?batch_id=999999").await,
        404,
    );
}

#[tokio::test]
async fn document_pane_codes_and_family() {
    let app = TestApp::authed().await;
    let id = scalar(&app, "SELECT d.id FROM documents d WHERE d.is_primary AND d.has_attachments AND NOT EXISTS (SELECT 1 FROM codes c WHERE c.document_id = d.id) ORDER BY d.id LIMIT 1").await;
    let d = app.get(&format!("/api/documents/{id}?q=the")).await;
    expect("GET", "/api/documents/{id}", &d, 200);
    assert!(d.body["family"]["members"].as_array().unwrap().len() >= 2);
    assert!(!d.body["highlights"].as_array().unwrap().is_empty());
    expect(
        "GET",
        "/api/documents/{id}",
        &app.get("/api/documents/99999999").await,
        404,
    );
    let w = json!({"responsive": true, "privileged": null, "hot": true, "note": "key", "tags": ["phase-1"], "apply_to_family": true, "version": 0});
    let r = app
        .put(&format!("/api/documents/{id}/codes"), w.clone())
        .await;
    expect("PUT", "/api/documents/{id}/codes", &r, 200);
    assert_eq!(r.body["codes"]["version"], 1);
    assert!(!r.body["family_applied"].as_array().unwrap().is_empty());
    expect(
        "PUT",
        "/api/documents/{id}/codes",
        &app.put(&format!("/api/documents/{id}/codes"), w.clone())
            .await,
        409,
    );
    let mut bad = w.clone();
    bad["tags"] = json!(["Bad Tag"]);
    expect(
        "PUT",
        "/api/documents/{id}/codes",
        &app.put(&format!("/api/documents/{id}/codes"), bad).await,
        422,
    );
    expect(
        "PUT",
        "/api/documents/{id}/codes",
        &app.put("/api/documents/99999999/codes", w.clone()).await,
        404,
    );
    // Privileged code auto-creates a privilege log line.
    let mut p = w.clone();
    p["privileged"] = json!("work_product");
    p["version"] = json!(1);
    p["apply_to_family"] = json!(false);
    expect(
        "PUT",
        "/api/documents/{id}/codes",
        &app.put(&format!("/api/documents/{id}/codes"), p).await,
        200,
    );
    assert_eq!(
        scalar(
            &app,
            &format!("SELECT COUNT(*) FROM privilege_log WHERE document_id = {id}")
        )
        .await,
        1
    );
    // A copy reads its primary's codes.
    let copy = scalar(
        &app,
        "SELECT d.id FROM documents d WHERE NOT d.is_primary ORDER BY d.id LIMIT 1",
    )
    .await;
    let c = app.get(&format!("/api/documents/{copy}")).await;
    expect("GET", "/api/documents/{id}", &c, 200);
    assert!(c.body["dup_copy_count"].as_i64().unwrap() >= 2);
}

#[tokio::test]
async fn thread_near_dups_diff_why() {
    let app = TestApp::authed().await;
    let t = scalar(&app, "SELECT d.id FROM documents d JOIN threads t ON t.id = d.thread_id WHERE d.is_primary AND t.message_count >= 3 ORDER BY d.id LIMIT 1").await;
    let r = app.get(&format!("/api/documents/{t}/thread")).await;
    expect("GET", "/api/documents/{id}/thread", &r, 200);
    let nodes = r.body["nodes"].as_array().unwrap();
    assert!(
        nodes.len() >= 3
            && nodes.iter().any(|n| n["inclusive"] == true)
            && nodes.iter().any(|n| n["inclusive"] == false)
    );
    let lone = scalar(&app, "SELECT id FROM documents WHERE thread_id IS NULL AND kind = 'message' AND is_primary ORDER BY id LIMIT 1").await;
    let r = app.get(&format!("/api/documents/{lone}/thread")).await;
    expect("GET", "/api/documents/{id}/thread", &r, 200);
    assert!(r.body["thread_id"].is_null() && r.body["nodes"].as_array().unwrap().len() == 1);
    expect(
        "GET",
        "/api/documents/{id}/thread",
        &app.get("/api/documents/99999999/thread").await,
        404,
    );
    let nd = scalar(&app, "SELECT d.id FROM documents d JOIN near_dup_groups n ON n.id = d.near_dup_group_id WHERE d.id <> n.pivot_document_id ORDER BY d.id LIMIT 1").await;
    let r = app.get(&format!("/api/documents/{nd}/near-dups")).await;
    expect("GET", "/api/documents/{id}/near-dups", &r, 200);
    assert!(r.body["members"].as_array().unwrap().len() >= 2);
    let none = scalar(&app, "SELECT id FROM documents WHERE near_dup_group_id IS NULL AND is_primary ORDER BY id LIMIT 1").await;
    let r0 = app.get(&format!("/api/documents/{none}/near-dups")).await;
    expect("GET", "/api/documents/{id}/near-dups", &r0, 200);
    assert!(r0.body["group_id"].is_null());
    expect(
        "GET",
        "/api/documents/{id}/near-dups",
        &app.get("/api/documents/99999999/near-dups").await,
        404,
    );
    let df = app.get(&format!("/api/documents/{nd}/diff")).await;
    expect("GET", "/api/documents/{id}/diff", &df, 200);
    assert!(df.body["jaccard"].as_f64().unwrap() >= 0.8);
    let body: String =
        sqlx::query_scalar(&format!("SELECT body_text FROM documents WHERE id = {nd}"))
            .fetch_one(&app.pool)
            .await
            .unwrap();
    let mine: String = df.body["ops"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["op"] != "del")
        .map(|o| o["text"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(mine, body);
    expect(
        "GET",
        "/api/documents/{id}/diff",
        &app.get(&format!("/api/documents/{none}/diff")).await,
        422,
    );
    expect(
        "GET",
        "/api/documents/{id}/diff",
        &app.get(&format!("/api/documents/{none}/diff?against={nd}"))
            .await,
        200,
    );
    expect(
        "GET",
        "/api/documents/{id}/diff",
        &app.get(&format!("/api/documents/{nd}/diff?against=99999999"))
            .await,
        404,
    );
    let ph = scalar(
        &app,
        "SELECT document_id FROM privilege_hits WHERE field = 'body' ORDER BY id LIMIT 1",
    )
    .await;
    let w = app.get(&format!("/api/documents/{ph}/why")).await;
    expect("GET", "/api/documents/{id}/why", &w, 200);
    let hits = w.body["privilege_hits"].as_array().unwrap();
    assert!(hits.iter().any(|h| h["line"].is_i64()));
    assert!(w.body["ranking"]["terms"]
        .as_array()
        .is_some_and(|t| !t.is_empty() && t.len() <= 8));
    let wt = app.get(&format!("/api/documents/{t}/why")).await;
    expect("GET", "/api/documents/{id}/why", &wt, 200);
    assert!(wt.body["thread"]["explanation"].as_str().unwrap().len() > 10);
    expect(
        "GET",
        "/api/documents/{id}/why",
        &app.get(&format!("/api/documents/{nd}/why")).await,
        200,
    );
    expect(
        "GET",
        "/api/documents/{id}/why",
        &app.get("/api/documents/99999999/why").await,
        404,
    );
}

#[tokio::test]
async fn privilege_queue_and_log() {
    let app = TestApp::authed().await;
    let s = app
        .get("/api/privilege/documents?status=suggested&limit=2")
        .await;
    expect("GET", "/api/privilege/documents", &s, 200);
    assert!(
        s.body["total"].as_i64().unwrap() > 0
            && !s.body["items"][0]["rules"].as_array().unwrap().is_empty()
    );
    let c = app.get("/api/privilege/documents?status=confirmed").await;
    expect("GET", "/api/privilege/documents", &c, 200);
    expect(
        "GET",
        "/api/privilege/documents",
        &app.get("/api/privilege/documents?status=maybe").await,
        422,
    );
    let doc = s.body["items"][0]["doc_id"].as_i64().unwrap();
    let r = app.post("/api/privilege/log", json!({"document_id": doc, "basis": "attorney_client", "description": "Request for legal advice on the MSA."})).await;
    expect("POST", "/api/privilege/log", &r, 201);
    assert_eq!(r.body["version"], 1);
    expect(
        "POST",
        "/api/privilege/log",
        &app.post(
            "/api/privilege/log",
            json!({"document_id": doc, "basis": "attorney_client", "description": "x"}),
        )
        .await,
        409,
    );
    expect(
        "POST",
        "/api/privilege/log",
        &app.post(
            "/api/privilege/log",
            json!({"document_id": 99999999, "basis": "attorney_client", "description": "x"}),
        )
        .await,
        404,
    );
    expect(
        "POST",
        "/api/privilege/log",
        &app.post(
            "/api/privilege/log",
            json!({"document_id": doc, "basis": "maybe", "description": ""}),
        )
        .await,
        422,
    );
    let u = app
        .patch(
            &format!("/api/privilege/log/{doc}"),
            json!({"description": "=Edited, with \"quotes\"", "version": 1}),
        )
        .await;
    expect("PATCH", "/api/privilege/log/{docId}", &u, 200);
    assert_eq!(u.body["version"], 2);
    expect(
        "PATCH",
        "/api/privilege/log/{docId}",
        &app.patch(&format!("/api/privilege/log/{doc}"), json!({"version": 1}))
            .await,
        409,
    );
    expect(
        "PATCH",
        "/api/privilege/log/{docId}",
        &app.patch("/api/privilege/log/99999999", json!({"version": 1}))
            .await,
        404,
    );
    expect(
        "PATCH",
        "/api/privilege/log/{docId}",
        &app.patch(
            &format!("/api/privilege/log/{doc}"),
            json!({"basis": "x", "version": 2}),
        )
        .await,
        422,
    );
    let l = app.get("/api/privilege/log").await;
    expect("GET", "/api/privilege/log", &l, 200);
    assert!(l
        .body
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x["document_id"] == doc));
    let csv = app.get("/api/privilege/log?format=csv").await;
    assert_eq!(csv.status, 200);
    assert!(csv.headers[header::CONTENT_TYPE]
        .to_str()
        .unwrap()
        .starts_with("text/csv"));
    let text = csv.body.as_str().unwrap();
    assert!(
        text.starts_with("date,author,recipients,basis,description,doc_id\r\n")
            && text.contains("\"'=Edited, with \"\"quotes\"\"\""),
        "{text}"
    );
    let anon = TestApp::new().await;
    expect(
        "GET",
        "/api/privilege/log",
        &anon.get("/api/privilege/log").await,
        401,
    );
    expect(
        "DELETE",
        "/api/privilege/log/{docId}",
        &app.delete(&format!("/api/privilege/log/{doc}")).await,
        204,
    );
    expect(
        "DELETE",
        "/api/privilege/log/{docId}",
        &app.delete(&format!("/api/privilege/log/{doc}")).await,
        404,
    );
}

#[tokio::test]
async fn productions_preview_build_download() {
    let app = TestApp::authed().await;
    let l = app.get("/api/productions").await;
    expect("GET", "/api/productions", &l, 200);
    let seeded = &l.body[0];
    assert_eq!(seeded["status"], "complete");
    assert_eq!(seeded["bates_begin"], "WIN000001");
    let dl = app
        .get(&format!("/api/productions/{}/download", seeded["id"]))
        .await;
    expect("GET", "/api/productions/{id}/download", &dl, 200);
    assert!(dl.headers[header::CONTENT_DISPOSITION]
        .to_str()
        .unwrap()
        .contains("WIN_000001-"));
    // Tag a few responsive documents and produce them under a new prefix.
    sqlx::query("UPDATE codes SET tags = ARRAY['vol2'] WHERE document_id IN (SELECT document_id FROM codes WHERE responsive ORDER BY document_id LIMIT 5)")
        .execute(&app.pool)
        .await
        .unwrap();
    let src = json!({"kind": "tag", "tag": "vol2"});
    let p = app
        .post(
            "/api/productions/preview",
            json!({"source": src, "bates_prefix": "HBF", "start_number": 10}),
        )
        .await;
    expect("POST", "/api/productions/preview", &p, 200);
    let b = &p.body;
    let sum = b["responsive_in_source"].as_i64().unwrap()
        - b["privileged_removed"].as_i64().unwrap()
        + b["family_added"].as_i64().unwrap()
        - b["duplicates_removed"].as_i64().unwrap();
    assert_eq!(sum, b["to_produce"].as_i64().unwrap());
    assert_eq!(b["bates_begin"], "HBF000010");
    expect(
        "POST",
        "/api/productions/preview",
        &app.post(
            "/api/productions/preview",
            json!({"source": src, "bates_prefix": "hb", "start_number": 1}),
        )
        .await,
        422,
    );
    expect("POST", "/api/productions/preview", &app.post("/api/productions/preview", json!({"source": {"kind": "saved_search", "saved_search_id": 999999}, "bates_prefix": "HBF", "start_number": 1})).await, 404);
    let c = app
        .post(
            "/api/productions",
            json!({"name": "Volume 002", "source": src, "bates_prefix": "HBF", "start_number": 10}),
        )
        .await;
    expect("POST", "/api/productions", &c, 202);
    let pid = c.body["production"]["id"].as_i64().unwrap();
    let job = app.wait_job(c.body["job"]["id"].as_i64().unwrap()).await;
    assert_eq!(job["status"], "succeeded", "{job}");
    assert_eq!(job["result_id"], pid);
    let z = app.get(&format!("/api/productions/{pid}/download")).await;
    expect("GET", "/api/productions/{id}/download", &z, 200);
    assert!(z.body.as_str().unwrap().starts_with("PK"));
    expect(
        "POST",
        "/api/productions",
        &app.post(
            "/api/productions",
            json!({"name": "Overlap", "source": src, "bates_prefix": "HBF", "start_number": 10}),
        )
        .await,
        409,
    );
    expect(
        "POST",
        "/api/productions",
        &app.post(
            "/api/productions",
            json!({"name": "", "source": src, "bates_prefix": "HBF", "start_number": 900}),
        )
        .await,
        422,
    );
    expect("POST", "/api/productions", &app.post("/api/productions", json!({"name": "Missing", "source": {"kind": "saved_search", "saved_search_id": 999999}, "bates_prefix": "ZZ", "start_number": 1})).await, 404);
    // Complete productions are immutable.
    assert!(sqlx::query(&format!(
        "UPDATE productions SET name = 'x' WHERE id = {pid}"
    ))
    .execute(&app.pool)
    .await
    .is_err());
    sqlx::query("INSERT INTO productions (matter_id, name, source_kind, tag, bates_prefix, start_number, preview) SELECT id, 'b', 'tag', 't', 'QQ', 1, '{}' FROM matters").execute(&app.pool).await.unwrap();
    let building = scalar(&app, "SELECT id FROM productions WHERE bates_prefix = 'QQ'").await;
    expect(
        "GET",
        "/api/productions/{id}/download",
        &app.get(&format!("/api/productions/{building}/download"))
            .await,
        409,
    );
    expect(
        "GET",
        "/api/productions/{id}/download",
        &app.get("/api/productions/999999/download").await,
        404,
    );
}

#[tokio::test]
async fn model_card_and_training() {
    let app = TestApp::authed().await;
    let m = app.get("/api/model").await;
    expect("GET", "/api/model", &m, 200);
    assert_eq!(m.body["status"], "ready");
    assert_eq!(m.body["histogram"].as_array().unwrap().len(), 20);
    let t = app.call(Method::POST, "/api/model/train", None).await;
    expect("POST", "/api/model/train", &t, 202);
    expect(
        "POST",
        "/api/model/train",
        &app.call(Method::POST, "/api/model/train", None).await,
        409,
    );
    let job = app.wait_job(t.body["id"].as_i64().unwrap()).await;
    assert_eq!(job["status"], "succeeded", "{job}");
    assert!(job["result_id"].is_i64());
    sqlx::query("DELETE FROM codes")
        .execute(&app.pool)
        .await
        .unwrap();
    expect(
        "POST",
        "/api/model/train",
        &app.call(Method::POST, "/api/model/train", None).await,
        422,
    );
    expect(
        "GET",
        "/api/model",
        &TestApp::new().await.get("/api/model").await,
        401,
    );
}

#[tokio::test]
async fn elusion_validation_flow() {
    let app = TestApp::authed().await;
    expect(
        "GET",
        "/api/validations",
        &app.get("/api/validations").await,
        200,
    );
    expect(
        "POST",
        "/api/validations",
        &app.post("/api/validations", json!({"sample_size": 5000}))
            .await,
        422,
    );
    expect(
        "POST",
        "/api/validations",
        &app.post("/api/validations", json!({"sample_size": 3}))
            .await,
        422,
    );
    let v = app
        .post(
            "/api/validations",
            json!({"sample_size": 10, "cutoff": 0.5}),
        )
        .await;
    expect("POST", "/api/validations", &v, 201);
    let vid = v.body["id"].as_i64().unwrap();
    assert!(v.body["result"].is_null() && v.body["null_set_size"].as_i64().unwrap() >= 10);
    let items: Vec<i64> = sqlx::query_scalar(&format!(
        "SELECT document_id FROM validation_items WHERE validation_id = {vid} ORDER BY position"
    ))
    .fetch_all(&app.pool)
    .await
    .unwrap();
    expect(
        "PUT",
        "/api/validations/{id}/items/{docId}",
        &app.put(
            &format!("/api/validations/{vid}/items/99999999"),
            json!({"responsive": false}),
        )
        .await,
        404,
    );
    expect(
        "PUT",
        "/api/validations/{id}/items/{docId}",
        &app.put(
            &format!("/api/validations/{vid}/items/{}", items[0]),
            json!({"responsive": "no"}),
        )
        .await,
        422,
    );
    let mut last = Value::Null;
    for (i, d) in items.iter().enumerate() {
        let r = app
            .put(
                &format!("/api/validations/{vid}/items/{d}"),
                json!({"responsive": i == 0}),
            )
            .await;
        expect("PUT", "/api/validations/{id}/items/{docId}", &r, 200);
        last = r.body;
    }
    assert_eq!(last["status"], "complete");
    assert_eq!(last["hits"], 1);
    let res = &last["result"];
    assert!(
        (res["elusion_rate"].as_f64().unwrap() - 0.1).abs() < 1e-9
            && res["recall_low"].as_f64() <= res["recall_high"].as_f64()
    );
    assert_eq!(last["actual_recall"]["label"], "demo corpus only");
    expect(
        "PUT",
        "/api/validations/{id}/items/{docId}",
        &app.put(
            &format!("/api/validations/{vid}/items/{}", items[0]),
            json!({"responsive": false}),
        )
        .await,
        409,
    );
    expect(
        "GET",
        "/api/validations/{id}",
        &app.get(&format!("/api/validations/{vid}")).await,
        200,
    );
    expect(
        "GET",
        "/api/validations/{id}",
        &app.get("/api/validations/999999").await,
        404,
    );
    let ui = app.get("/api/validations").await;
    assert_eq!(ui.body.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn demo_reviewer() {
    let app = TestApp::authed().await;
    let before = scalar(&app, "SELECT COUNT(*) FROM codes").await;
    let r = app
        .post(
            "/api/demo/auto-review",
            json!({"count": 30, "error_rate": 0.1}),
        )
        .await;
    expect("POST", "/api/demo/auto-review", &r, 202);
    let job = app.wait_job(r.body["id"].as_i64().unwrap()).await;
    assert_eq!(job["status"], "succeeded", "{job}");
    assert_eq!(
        scalar(&app, "SELECT COUNT(*) FROM codes").await,
        before + 30
    );
    assert!(
        scalar(
            &app,
            "SELECT COUNT(*) FROM code_events WHERE actor = 'demo-reviewer'"
        )
        .await
            >= 30
    );
    expect(
        "POST",
        "/api/demo/auto-review",
        &app.post("/api/demo/auto-review", json!({"count": 0})).await,
        422,
    );
    sqlx::query("UPDATE matters SET is_demo = false")
        .execute(&app.pool)
        .await
        .unwrap();
    expect(
        "POST",
        "/api/demo/auto-review",
        &app.post("/api/demo/auto-review", json!({"count": 5})).await,
        409,
    );
}

#[tokio::test]
async fn maildir_import_fixture() {
    let app = TestApp::new().await;
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/maildir"
    ));
    let corpus = winnow_api::ingest::read_maildir(root, "Fixture import").unwrap();
    assert_eq!(corpus.custodians.len(), 2);
    assert_eq!(corpus.messages.len(), 12);
    let mut tx = app.pool.begin().await.unwrap();
    let s = winnow_api::ingest::ingest(&mut tx, &corpus, false, None)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(s.messages, 12);
    assert!(s.unique < s.documents, "the cc'd copy collapses");
    assert!(s.threads >= 1);
    let n = scalar(
        &app,
        &format!(
            "SELECT COUNT(*) FROM documents WHERE matter_id = {} AND kind = 'attachment'",
            s.matter_id
        ),
    )
    .await;
    assert_eq!(n, 1);
    assert_eq!(
        scalar(
            &app,
            &format!(
                "SELECT COUNT(*) FROM corpus_truth WHERE matter_id = {}",
                s.matter_id
            )
        )
        .await,
        0
    );
}
