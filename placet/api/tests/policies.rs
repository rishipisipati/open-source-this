//! Policy endpoints: list, detail, draft lifecycle, replay, publish; role checks.

mod common;

use common::{expect, TestApp, NURSE, PHYSICIAN};
use serde_json::{json, Value};

async fn policy_id(app: &TestApp, slug: &str) -> i64 {
    sqlx::query_scalar("SELECT id FROM policies WHERE slug = $1").bind(slug).fetch_one(&app.pool).await.unwrap()
}

/// Set `matcher.min` of the leaf `key` anywhere in the tree.
fn set_min(tree: &mut Value, key: &str, min: i64) {
    if tree["key"] == key {
        tree["matcher"]["min"] = json!(min);
    }
    if let Some(children) = tree["children"].as_array_mut() {
        for c in children {
            set_min(c, key, min);
        }
    }
}

#[tokio::test]
async fn list_and_detail() {
    let app = TestApp::authed_as(NURSE).await;
    let r = app.get("/api/policies").await;
    expect("GET", "/api/policies", &r, 200);
    let list = r.body.as_array().unwrap();
    assert_eq!(list.len(), 6);
    let names: Vec<&str> = list.iter().map(|p| p["name"].as_str().unwrap()).collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted, "ordered by name");
    let lumbar = list.iter().find(|p| p["name"] == "Lumbar spine MRI").unwrap();
    assert_eq!((lumbar["published_version"].as_i64(), lumbar["has_draft"].as_bool()), (Some(2), Some(true)));
    let total_open: i64 = list.iter().map(|p| p["open_case_count"].as_i64().unwrap()).sum();
    assert_eq!(total_open, 39);

    let id = lumbar["id"].as_i64().unwrap();
    let r = app.get(&format!("/api/policies/{id}")).await;
    expect("GET", "/api/policies/{policyId}", &r, 200);
    assert_eq!(r.body["can_edit"], false, "nurses get the read-only view");
    assert_eq!(r.body["disclaimer"], "Sample policy for demonstration, not clinical guidance");
    assert_eq!(r.body["published"]["state"], "published");
    assert_eq!(r.body["draft"]["state"], "draft");
    assert_eq!(r.body["draft"]["version"], 3);
    expect("GET", "/api/policies/{policyId}", &app.get("/api/policies/999999").await, 404);
    let anon = TestApp::new().await;
    expect("GET", "/api/policies", &anon.get("/api/policies").await, 401);
}

#[tokio::test]
async fn draft_lifecycle_and_roles() {
    let mut app = TestApp::authed_as(NURSE).await;
    let knee = policy_id(&app, "total-knee-arthroplasty").await;
    let url = format!("/api/policies/{knee}/draft");
    expect("POST", "/api/policies/{policyId}/draft", &app.call(axum::http::Method::POST, &url, None).await, 403);
    expect("DELETE", "/api/policies/{policyId}/draft", &app.delete(&url).await, 403);

    app.login_as(PHYSICIAN).await;
    let r = app.call(axum::http::Method::POST, &url, None).await;
    expect("POST", "/api/policies/{policyId}/draft", &r, 201);
    assert_eq!((r.body["version"].as_i64(), r.body["revision"].as_i64(), r.body["state"].as_str()), (Some(3), Some(1), Some("draft")));
    assert_eq!(r.body["updated_by"]["role"], "physician");
    let r2 = app.call(axum::http::Method::POST, &url, None).await;
    expect("POST", "/api/policies/{policyId}/draft", &r2, 409);
    assert!(r2.body["type"].as_str().unwrap().ends_with("/draft-exists"));
    expect("POST", "/api/policies/{policyId}/draft", &app.call(axum::http::Method::POST, "/api/policies/999999/draft", None).await, 404);

    let mut tree = r.body["tree"].clone();
    set_min(&mut tree, "pt-12wk", 8);
    let r = app.put(&url, json!({"revision": 1, "tree": tree})).await;
    expect("PUT", "/api/policies/{policyId}/draft", &r, 200);
    assert_eq!(r.body["revision"], 2);
    let stale = app.put(&url, json!({"revision": 1, "tree": tree})).await;
    expect("PUT", "/api/policies/{policyId}/draft", &stale, 409);
    assert!(stale.body["type"].as_str().unwrap().ends_with("/stale-revision"));
    let mut bad = tree.clone();
    bad["children"][3]["n"] = json!(9);
    set_min(&mut bad, "pt-12wk", 0);
    let r = app.put(&url, json!({"revision": 2, "tree": bad})).await;
    expect("PUT", "/api/policies/{policyId}/draft", &r, 422);
    let errs = r.body["errors"].as_object().unwrap();
    assert!(errs.contains_key("tree.children[3].n") && errs.contains_key("tree.children[3].children[0].matcher.min"), "{errs:?}");
    let r = app.put(&url, json!({"revision": 2, "tree": {"type": "criterion"}})).await;
    expect("PUT", "/api/policies/{policyId}/draft", &r, 422);

    let r = app.delete(&url).await;
    expect("DELETE", "/api/policies/{policyId}/draft", &r, 204);
    expect("DELETE", "/api/policies/{policyId}/draft", &app.delete(&url).await, 404);
    expect("PUT", "/api/policies/{policyId}/draft", &app.put(&url, json!({"revision": 2, "tree": tree})).await, 404);
    app.login_as(NURSE).await;
    expect("PUT", "/api/policies/{policyId}/draft", &app.put(&url, json!({"revision": 2, "tree": tree})).await, 403);
}

#[tokio::test]
async fn replay_and_publish() {
    let mut app = TestApp::authed().await;
    let lumbar = policy_id(&app, "lumbar-spine-mri").await;
    let detail = app.get(&format!("/api/policies/{lumbar}")).await;
    let draft = detail.body["draft"].clone();
    let replay_url = format!("/api/policies/{lumbar}/draft/replay");

    // A much stricter PT rule flips cases that relied on physical therapy.
    let mut strict = draft["tree"].clone();
    set_min(&mut strict, "pt-6wk", 52);
    let r = app.post(&replay_url, json!({"tree": strict})).await;
    expect("POST", "/api/policies/{policyId}/draft/replay", &r, 200);
    assert_eq!(r.body["window_days"], 90);
    assert_eq!(r.body["truncated"], false);
    let evaluated = r.body["evaluated"].as_i64().unwrap();
    assert!(evaluated >= 6, "{}", r.body);
    assert!(r.body["changed"].as_i64().unwrap() >= 1, "{}", r.body);
    let counts: Vec<i64> = r.body["transitions"].as_array().unwrap().iter().map(|t| t["count"].as_i64().unwrap()).collect();
    assert!(counts.windows(2).all(|w| w[0] >= w[1]), "sorted by count desc");
    assert_eq!(counts.iter().sum::<i64>(), r.body["changed"].as_i64().unwrap());

    // The same tree as the published one changes nothing.
    let published = detail.body["published"]["tree"].clone();
    let r = app.post(&replay_url, json!({"tree": published})).await;
    expect("POST", "/api/policies/{policyId}/draft/replay", &r, 200);
    assert_eq!(r.body["changed"], 0);
    assert_eq!(r.body["transitions"], json!([]));

    let mut bad = strict.clone();
    bad["key"] = json!("Root!");
    expect("POST", "/api/policies/{policyId}/draft/replay", &app.post(&replay_url, json!({"tree": bad})).await, 422);
    expect("POST", "/api/policies/{policyId}/draft/replay", &app.post("/api/policies/999999/draft/replay", json!({"tree": strict})).await, 404);

    // Publish: stale revision first, then the real one moves every open case.
    let publish_url = format!("/api/policies/{lumbar}/draft/publish");
    let rev = draft["revision"].as_i64().unwrap();
    let r = app.post(&publish_url, json!({"revision": rev + 5})).await;
    expect("POST", "/api/policies/{policyId}/draft/publish", &r, 409);
    let open = detail.body["open_case_count"].as_i64().unwrap();
    let r = app.post(&publish_url, json!({"revision": rev})).await;
    expect("POST", "/api/policies/{policyId}/draft/publish", &r, 200);
    assert_eq!(r.body["version"]["state"], "published");
    assert_eq!(r.body["version"]["version"], 3);
    assert_eq!(r.body["moved_open_cases"], open);
    let after = app.get(&format!("/api/policies/{lumbar}")).await;
    assert!(after.body["draft"].is_null());
    assert_eq!(after.body["published"]["version"], 3);
    let pinned: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM cases c JOIN policy_versions v ON v.id = c.policy_version_id
         WHERE c.policy_id = $1 AND c.decided_at IS NULL AND v.version <> 3",
    )
    .bind(lumbar)
    .fetch_one(&app.pool)
    .await
    .unwrap();
    assert_eq!(pinned, 0, "every undecided case moved");
    // list recommendation == live detail recommendation for a moved case
    let moved: i64 = sqlx::query_scalar("SELECT id FROM cases WHERE policy_id = $1 AND decided_at IS NULL LIMIT 1")
        .bind(lumbar)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let d = app.get(&format!("/api/cases/{moved}")).await;
    let stored: String = sqlx::query_scalar("SELECT recommendation::text FROM cases WHERE id = $1").bind(moved).fetch_one(&app.pool).await.unwrap();
    assert_eq!(d.body["evaluation"]["recommendation"], stored);
    assert_eq!(d.body["policy"]["version"], 3);
    let audit: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM audit_log WHERE action = 'policy_published' AND policy_id = $1")
        .bind(lumbar)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(audit, 2, "seeded v2 + this publish");
    expect("POST", "/api/policies/{policyId}/draft/publish", &app.post(&publish_url, json!({"revision": rev})).await, 404);

    // An invalid saved draft cannot be published.
    let cpap = policy_id(&app, "cpap-osa").await;
    let created = app.call(axum::http::Method::POST, &format!("/api/policies/{cpap}/draft"), None).await;
    assert_eq!(created.status.as_u16(), 201);
    sqlx::query("UPDATE policy_versions SET tree = jsonb_set(tree, '{children,0,matcher,within_months}', '0') WHERE policy_id = $1 AND state = 'draft'")
        .bind(cpap)
        .execute(&app.pool)
        .await
        .unwrap();
    let r = app.post(&format!("/api/policies/{cpap}/draft/publish"), json!({"revision": 1})).await;
    expect("POST", "/api/policies/{policyId}/draft/publish", &r, 422);

    app.login_as(NURSE).await;
    expect("POST", "/api/policies/{policyId}/draft/replay", &app.post(&replay_url, json!({"tree": strict})).await, 403);
    expect("POST", "/api/policies/{policyId}/draft/publish", &app.post(&publish_url, json!({"revision": 1})).await, 403);
}
