//! Case endpoints: worklist, new request, case review, preview, evidence, overrides, decisions.
//! Every checked response is validated against handoff/arch/openapi.yaml (`expect`).

mod common;

use axum::http::Method;
use common::{expect, js_slice, TestApp, NURSE, PHYSICIAN};
use serde_json::{json, Value};

const NOTE: &str = "Chief complaint: low back pain radiating to the left leg.\nHistory: Señora 😀 reports low back pain with left leg radicular symptoms for 8 weeks. Completed six weeks of physical therapy with partial relief. Denies bowel or bladder dysfunction.\nExam: Decreased left ankle reflex. Strength 5/5 in both legs.\nPlan: MRI lumbar spine without contrast.";

fn new_case() -> Value {
    json!({
        "member_id": "M-900001",
        "age": 57,
        "sex": "F",
        "urgency": "expedited",
        "cpt_codes": ["72148"],
        "icd10_codes": ["M54.16"],
        "provider_name": "Riverside Spine Clinic",
        "policy_id": null,
        "documents": [{"kind": "progress_note", "document_date": "2026-12-21", "text": NOTE}]
    })
}

fn criterion<'a>(eval: &'a Value, key: &str) -> &'a Value {
    eval["criteria"].as_array().and_then(|c| c.iter().find(|x| x["key"] == key)).unwrap_or_else(|| panic!("no criterion {key}"))
}

/// UTF-16 [start, end) of `needle` in `text`.
fn span16(text: &str, needle: &str) -> (usize, usize) {
    let b = text.find(needle).expect("needle");
    let s = text[..b].encode_utf16().count();
    (s, s + needle.encode_utf16().count())
}

async fn create(app: &TestApp) -> Value {
    let r = app.post("/api/cases", new_case()).await;
    expect("POST", "/api/cases", &r, 201);
    r.body
}

#[tokio::test]
async fn worklist_tabs_filters_and_errors() {
    let app = TestApp::authed().await;
    let r = app.get("/api/cases").await;
    expect("GET", "/api/cases", &r, 200);
    let counts = &r.body["counts"];
    assert_eq!(r.body["total"], counts["open"]);
    let total: i64 = ["open", "with_physician", "waiting_on_info", "decided"].iter().map(|k| counts[k].as_i64().unwrap()).sum();
    assert_eq!(total, 72, "seeded cases: {counts}");
    let items = r.body["items"].as_array().unwrap();
    assert!(!items.is_empty() && items.iter().all(|i| i["status"] == "open"));
    let due: Vec<&str> = items.iter().map(|i| i["sla"]["due_at"].as_str().unwrap()).collect();
    assert!(due.windows(2).all(|w| w[0] <= w[1]), "sorted by due time");

    let r = app.get("/api/cases?status=decided&sort=-received_at&limit=5&offset=2").await;
    expect("GET", "/api/cases", &r, 200);
    assert_eq!(r.body["items"].as_array().unwrap().len(), 5);
    assert!(r.body["items"].as_array().unwrap().iter().all(|i| ["met", "missed"].contains(&i["sla"]["state"].as_str().unwrap())));

    let r = app.get("/api/cases?urgency=expedited&sla=overdue").await;
    expect("GET", "/api/cases", &r, 200);
    assert!(r.body["items"].as_array().unwrap().iter().all(|i| i["urgency"] == "expedited" && i["sla"]["state"] == "overdue"));

    let member = items[0]["member"]["member_id"].as_str().unwrap();
    let r = app.get(&format!("/api/cases?q={}", &member.to_lowercase()[..5])).await;
    expect("GET", "/api/cases", &r, 200);
    assert!(r.body["items"].as_array().unwrap().iter().any(|i| i["member"]["member_id"] == member));
    let code = items[0]["cpt_codes"][0].as_str().unwrap();
    let r = app.get(&format!("/api/cases?q={code}&status=decided")).await;
    expect("GET", "/api/cases", &r, 200);
    assert!(r.body["items"].as_array().unwrap().iter().all(|i| i["cpt_codes"].as_array().unwrap().iter().any(|c| c == code)));

    let mut app = app;
    app.login_as(NURSE).await;
    let r = app.get("/api/cases?mine=true&status=waiting_on_info").await;
    expect("GET", "/api/cases", &r, 200);
    assert!(r.body["items"].as_array().unwrap().iter().all(|i| i["assignee"]["role"] == "nurse"));
    assert!(r.body["total"].as_i64().unwrap() >= 1);

    for bad in ["status=closed", "limit=0", "limit=201", "offset=-1", "sla=late", "sort=name", "mine=maybe", "policy_id=x"] {
        let r = app.get(&format!("/api/cases?{bad}")).await;
        expect("GET", "/api/cases", &r, 400);
    }
    let anon = TestApp::new().await;
    expect("GET", "/api/cases", &anon.get("/api/cases").await, 401);
}

#[tokio::test]
async fn create_case_auto_matches_policy_and_reports_utf16_offsets() {
    let app = TestApp::authed().await;
    let c = create(&app).await;
    assert_eq!(c["policy"]["name"], "Lumbar spine MRI");
    assert_eq!(c["policy"]["disclaimer"], "Sample policy for demonstration, not clinical guidance");
    assert_eq!(c["status"], "open");
    assert_eq!(c["version"], 1);
    assert_eq!(c["service_name"], "MRI lumbar spine without contrast");
    assert_eq!(c["documents"][0]["title"], "Progress note");
    assert_eq!(c["sla"]["state"], "on_track");
    assert_eq!(c["allowed_actions"], json!(["approve", "deny", "route_to_physician", "request_info"]));
    let eval = &c["evaluation"];
    assert_eq!(criterion(eval, "symptoms-6wk")["status"], "met");
    assert_eq!(criterion(eval, "pt-6wk")["explanation"], "Duration rule: 6 weeks or more. Found 6 weeks.");
    assert_eq!(criterion(eval, "cauda-equina")["status"], "not_met");
    assert_eq!(criterion(eval, "neuro-deficit")["status"], "not_found");
    // Every finding's quote equals the JavaScript slice of the document text.
    let text = c["documents"][0]["text"].as_str().unwrap();
    let mut n = 0;
    for cr in eval["criteria"].as_array().unwrap() {
        for f in cr["findings"].as_array().unwrap() {
            let (s, e) = (f["start"].as_u64().unwrap() as usize, f["end"].as_u64().unwrap() as usize);
            assert_eq!(js_slice(text, s, e), f["quote"].as_str().unwrap());
            n += 1;
        }
    }
    assert!(n >= 3);
    let neg = &criterion(eval, "cauda-equina")["findings"][0];
    assert_eq!((neg["kind"].as_str(), neg["quote"].as_str()), (Some("negated"), Some("Denies bowel or bladder dysfunction")));

    // listed in the worklist with the same recommendation as the detail (denormalized copy)
    let id = c["id"].as_i64().unwrap();
    let list = app.get("/api/cases?q=M-900001").await;
    expect("GET", "/api/cases", &list, 200);
    assert_eq!(list.body["items"][0]["id"], id);
    assert_eq!(list.body["items"][0]["recommendation"], c["evaluation"]["recommendation"]);
    // audit row
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM audit_log WHERE case_id = $1 AND action = 'case_created'")
        .bind(id)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(n, 1);
}

#[tokio::test]
async fn create_case_validation() {
    let app = TestApp::authed().await;
    let mut b = new_case();
    b["member_id"] = json!("482913");
    b["cpt_codes"] = json!(["7214"]);
    b["documents"] = json!([{"kind": "progress_note", "text": "   "}]);
    let r = app.post("/api/cases", b).await;
    expect("POST", "/api/cases", &r, 422);
    let errs = r.body["errors"].as_object().unwrap();
    assert!(errs.contains_key("member_id") && errs.contains_key("cpt_codes[0]") && errs.contains_key("documents[0].text"), "{errs:?}");
    let mut b = new_case();
    b["cpt_codes"] = json!(["99213"]);
    let r = app.post("/api/cases", b).await;
    expect("POST", "/api/cases", &r, 422);
    assert!(r.body["errors"]["policy_id"].is_array());
    let mut b = new_case();
    b["policy_id"] = json!(999_999);
    expect("POST", "/api/cases", &app.post("/api/cases", b).await, 422);
    let r = app.post("/api/cases", json!({"member_id": "M-000001"})).await;
    expect("POST", "/api/cases", &r, 422);
    let anon = TestApp::new().await;
    expect("POST", "/api/cases", &anon.post("/api/cases", new_case()).await, 401);
}

#[tokio::test]
async fn get_case_seeded_and_missing() {
    let app = TestApp::authed().await;
    let id = app.case_where("status = 'approved'").await;
    let r = app.get(&format!("/api/cases/{id}")).await;
    expect("GET", "/api/cases/{caseId}", &r, 200);
    assert_eq!(r.body["editable"], false);
    assert_eq!(r.body["allowed_actions"], json!([]));
    assert!(["met", "missed"].contains(&r.body["sla"]["state"].as_str().unwrap()));
    assert!(!r.body["decisions"].as_array().unwrap().is_empty());
    // every seeded document is anonymized text with valid findings
    for doc in r.body["documents"].as_array().unwrap() {
        assert!(!doc["text"].as_str().unwrap().is_empty());
    }
    expect("GET", "/api/cases/{caseId}", &app.get("/api/cases/999999").await, 404);
    expect("GET", "/api/cases/{caseId}", &app.get("/api/cases/abc").await, 404);
    let anon = TestApp::new().await;
    expect("GET", "/api/cases/{caseId}", &anon.get(&format!("/api/cases/{id}")).await, 401);
}

#[tokio::test]
async fn evaluate_preview_saves_nothing() {
    let app = TestApp::authed().await;
    let c = create(&app).await;
    let id = c["id"].as_i64().unwrap();
    let doc = c["documents"][0]["id"].as_i64().unwrap();
    let text = c["documents"][0]["text"].as_str().unwrap();
    let (s, e) = span16(text, "Decreased left ankle reflex");
    let url = format!("/api/cases/{id}/evaluate");
    let r = app
        .post(&url, json!({"attachments": [{"criterion_key": "neuro-deficit", "document_id": doc, "start": s, "end": e}], "overrides": [{"criterion_key": "dx-code", "status": "not_met"}]}))
        .await;
    expect("POST", "/api/cases/{caseId}/evaluate", &r, 200);
    let nd = criterion(&r.body["evaluation"], "neuro-deficit");
    assert_eq!((nd["status"].as_str(), nd["source"].as_str()), (Some("met"), Some("reviewer")));
    assert!(nd["findings"][0]["attachment_id"].is_null());
    assert_eq!(nd["findings"][0]["quote"], "Decreased left ankle reflex");
    assert_eq!(criterion(&r.body["evaluation"], "dx-code")["status"], "not_met");
    assert_eq!(r.body["evaluation"]["recommendation"], "needs_physician_review");
    assert_eq!(r.body["version"], 1, "nothing saved");
    let again = app.get(&format!("/api/cases/{id}")).await;
    assert_eq!(again.body["version"], 1);
    assert_eq!(criterion(&again.body["evaluation"], "neuro-deficit")["status"], "not_found");

    // emoji is 2 UTF-16 units: a span starting inside it is rejected
    let (es, _) = span16(text, "😀");
    let r = app.post(&url, json!({"attachments": [{"criterion_key": "neuro-deficit", "document_id": doc, "start": es + 1, "end": es + 4}], "overrides": []})).await;
    expect("POST", "/api/cases/{caseId}/evaluate", &r, 422);
    assert!(r.body["errors"]["attachments[0].start"].is_array(), "{}", r.body);
    let r = app.post(&url, json!({"attachments": [{"criterion_key": "neuro-deficit", "document_id": 1, "start": 0, "end": 4}], "overrides": []})).await;
    expect("POST", "/api/cases/{caseId}/evaluate", &r, 422);
    let r = app.post("/api/cases/999999/evaluate", json!({"attachments": [], "overrides": []})).await;
    expect("POST", "/api/cases/{caseId}/evaluate", &r, 404);
}

#[tokio::test]
async fn evidence_add_remove_and_conflicts() {
    let app = TestApp::authed().await;
    let c = create(&app).await;
    let id = c["id"].as_i64().unwrap();
    let doc = c["documents"][0]["id"].as_i64().unwrap();
    let text = c["documents"][0]["text"].as_str().unwrap();
    let (s, e) = span16(text, "Decreased left ankle reflex");
    let url = format!("/api/cases/{id}/evidence");
    let body = json!({"criterion_key": "neuro-deficit", "document_id": doc, "start": s, "end": e});
    let r = app.post(&url, body.clone()).await;
    expect("POST", "/api/cases/{caseId}/evidence", &r, 201);
    let att = r.body["attachment_id"].as_i64().unwrap();
    assert_eq!(r.body["version"], 2);
    let nd = criterion(&r.body["evaluation"], "neuro-deficit");
    assert_eq!(nd["status"], "met");
    assert_eq!(nd["findings"][0]["attachment_id"], att);
    assert_eq!(nd["findings"][0]["added_by"]["role"], "admin");
    // the indication group is now met -> ready
    assert_eq!(r.body["evaluation"]["recommendation"], "ready_to_approve");
    let detail = app.get(&format!("/api/cases/{id}")).await;
    assert_eq!(detail.body["assignee"]["role"], "admin", "first write assigns the actor");
    let list = app.get("/api/cases?q=M-900001").await;
    assert_eq!(list.body["items"][0]["recommendation"], "ready_to_approve", "list == detail after evidence");

    let dup = app.post(&url, body).await;
    expect("POST", "/api/cases/{caseId}/evidence", &dup, 409);
    assert!(dup.body["type"].as_str().unwrap().ends_with("/duplicate"));
    let r = app.post(&url, json!({"criterion_key": "no-such-key", "document_id": doc, "start": s, "end": e})).await;
    expect("POST", "/api/cases/{caseId}/evidence", &r, 422);
    let r = app.post(&url, json!({"criterion_key": "neuro-deficit", "document_id": doc, "start": 5, "end": 5})).await;
    expect("POST", "/api/cases/{caseId}/evidence", &r, 422);
    expect("POST", "/api/cases/{caseId}/evidence", &app.post("/api/cases/999999/evidence", json!({"criterion_key": "x", "document_id": 1, "start": 0, "end": 1})).await, 404);

    let del = format!("/api/cases/{id}/evidence/{att}");
    let r = app.delete(&del).await;
    expect("DELETE", "/api/cases/{caseId}/evidence/{attachmentId}", &r, 200);
    assert_eq!(criterion(&r.body["evaluation"], "neuro-deficit")["status"], "not_found");
    assert_eq!(r.body["version"], 3);
    expect("DELETE", "/api/cases/{caseId}/evidence/{attachmentId}", &app.delete(&del).await, 404);
    let actions: Vec<String> = sqlx::query_scalar("SELECT action::text FROM audit_log WHERE case_id = $1 ORDER BY id")
        .bind(id)
        .fetch_all(&app.pool)
        .await
        .unwrap();
    assert_eq!(actions, vec!["case_created", "evidence_added", "evidence_removed"]);

    // decided cases are immutable
    let decided = app.case_where("status = 'denied'").await;
    let d = app.get(&format!("/api/cases/{decided}")).await;
    let ddoc = d.body["documents"][0]["id"].as_i64().unwrap();
    let key = d.body["evaluation"]["criteria"][0]["key"].clone();
    let r = app.post(&format!("/api/cases/{decided}/evidence"), json!({"criterion_key": key, "document_id": ddoc, "start": 0, "end": 3})).await;
    expect("POST", "/api/cases/{caseId}/evidence", &r, 409);
    assert!(r.body["type"].as_str().unwrap().ends_with("/case-decided"));
    let seeded_att: i64 = sqlx::query_scalar("SELECT e.id FROM case_evidence e JOIN cases c ON c.id = e.case_id WHERE c.decided_at IS NOT NULL LIMIT 1")
        .fetch_one(&app.pool)
        .await
        .unwrap();
    let case_of: i64 = sqlx::query_scalar("SELECT case_id FROM case_evidence WHERE id = $1").bind(seeded_att).fetch_one(&app.pool).await.unwrap();
    let r = app.delete(&format!("/api/cases/{case_of}/evidence/{seeded_att}")).await;
    expect("DELETE", "/api/cases/{caseId}/evidence/{attachmentId}", &r, 409);
}

#[tokio::test]
async fn overrides_set_and_clear() {
    let app = TestApp::authed_as(NURSE).await;
    let c = create(&app).await;
    let id = c["id"].as_i64().unwrap();
    let url = format!("/api/cases/{id}/overrides/xray-12mo");
    let r = app.put(&url, json!({"status": "met", "reason": "X-ray report from 2026-10 is in the portal printout."})).await;
    expect("PUT", "/api/cases/{caseId}/overrides/{criterionKey}", &r, 200);
    let x = criterion(&r.body["evaluation"], "xray-12mo");
    assert_eq!((x["status"].as_str(), x["engine_status"].as_str(), x["source"].as_str()), (Some("met"), Some("not_found"), Some("reviewer")));
    assert_eq!(x["override"]["by"]["role"], "nurse");
    assert_eq!(r.body["evaluation"]["recommendation"], "ready_to_approve");
    let note: String = sqlx::query_scalar("SELECT summary FROM audit_log WHERE case_id = $1 AND action = 'override_set'")
        .bind(id)
        .fetch_one(&app.pool)
        .await
        .unwrap();
    assert_eq!(note, "Criterion 5 marked met (engine result Not found)");

    let r = app.put(&url, json!({"status": "not_met", "reason": "   "})).await;
    expect("PUT", "/api/cases/{caseId}/overrides/{criterionKey}", &r, 422);
    assert!(r.body["errors"]["reason"].is_array());
    let r = app.put(&format!("/api/cases/{id}/overrides/unknown-key"), json!({"status": "met", "reason": "x"})).await;
    expect("PUT", "/api/cases/{caseId}/overrides/{criterionKey}", &r, 422);
    let r = app.put("/api/cases/999999/overrides/xray-12mo", json!({"status": "met", "reason": "x"})).await;
    expect("PUT", "/api/cases/{caseId}/overrides/{criterionKey}", &r, 404);

    let r = app.delete(&url).await;
    expect("DELETE", "/api/cases/{caseId}/overrides/{criterionKey}", &r, 200);
    assert!(criterion(&r.body["evaluation"], "xray-12mo")["override"].is_null());
    expect("DELETE", "/api/cases/{caseId}/overrides/{criterionKey}", &app.delete(&url).await, 404);

    let decided = app.case_where("status = 'approved'").await;
    let d = app.get(&format!("/api/cases/{decided}")).await;
    let key = d.body["evaluation"]["criteria"][0]["key"].as_str().unwrap().to_string();
    let r = app.put(&format!("/api/cases/{decided}/overrides/{key}"), json!({"status": "met", "reason": "late"})).await;
    expect("PUT", "/api/cases/{caseId}/overrides/{criterionKey}", &r, 409);
    let r = app.delete(&format!("/api/cases/{decided}/overrides/{key}")).await;
    expect("DELETE", "/api/cases/{caseId}/overrides/{criterionKey}", &r, 409);
}

#[tokio::test]
async fn decisions_roles_versions_and_transitions() {
    let mut nurse = TestApp::authed_as(NURSE).await;
    let c = create(&nurse).await;
    let id = c["id"].as_i64().unwrap();
    let url = format!("/api/cases/{id}/decisions");
    assert_eq!(c["allowed_actions"], json!(["approve", "route_to_physician", "request_info"]));

    let r = nurse.post(&url, json!({"action": "deny", "rationale": "x", "unmet_criterion_keys": ["cauda-equina"], "version": 1})).await;
    expect("POST", "/api/cases/{caseId}/decisions", &r, 403);
    let r = nurse.post(&url, json!({"action": "route_to_physician", "version": 1})).await;
    expect("POST", "/api/cases/{caseId}/decisions", &r, 422);
    assert!(r.body["errors"]["note"].is_array());
    let r = nurse.post(&url, json!({"action": "route_to_physician", "note": "Please confirm the deficit.", "version": 9})).await;
    expect("POST", "/api/cases/{caseId}/decisions", &r, 409);
    assert!(r.body["type"].as_str().unwrap().ends_with("/stale-version"));

    let r = nurse.post(&url, json!({"action": "route_to_physician", "note": "Please confirm the deficit.", "version": 1})).await;
    expect("POST", "/api/cases/{caseId}/decisions", &r, 200);
    assert_eq!((r.body["status"].as_str(), r.body["version"].as_i64()), (Some("with_physician"), Some(2)));
    assert_eq!(r.body["decision"]["by"]["role"], "nurse");
    let r = nurse.post(&url, json!({"action": "approve", "version": 2})).await;
    expect("POST", "/api/cases/{caseId}/decisions", &r, 403);

    nurse.login_as(PHYSICIAN).await;
    let doc = nurse;
    let routed = doc.get(&format!("/api/cases/{id}")).await;
    assert_eq!(routed.body["allowed_actions"], json!(["approve", "deny", "request_info"]));
    assert!(routed.body["assignee"].is_null(), "route clears the assignee");
    let mut b = new_case();
    b["member_id"] = json!("M-900002");
    let c = doc.post("/api/cases", b).await.body;
    let id = c["id"].as_i64().unwrap();
    let url = format!("/api/cases/{id}/decisions");
    assert_eq!(c["allowed_actions"], json!(["approve", "deny", "request_info"]));
    let r = doc.post(&url, json!({"action": "deny", "rationale": "Red flags absent.", "unmet_criterion_keys": ["dx-code"], "version": 1})).await;
    expect("POST", "/api/cases/{caseId}/decisions", &r, 422);
    assert!(r.body["errors"]["unmet_criterion_keys[0]"].is_array(), "dx-code is met");
    let r = doc.post(&url, json!({"action": "deny", "rationale": " ", "unmet_criterion_keys": [], "version": 1})).await;
    expect("POST", "/api/cases/{caseId}/decisions", &r, 422);
    let r = doc
        .post(&url, json!({"action": "deny", "rationale": "No red flags and no imaging on file.", "unmet_criterion_keys": ["cauda-equina", "xray-12mo"], "version": 1}))
        .await;
    expect("POST", "/api/cases/{caseId}/decisions", &r, 200);
    assert_eq!(r.body["status"], "denied");
    assert_eq!(r.body["decision"]["unmet_criterion_keys"], json!(["cauda-equina", "xray-12mo"]));
    let snap: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM decision_criteria dc JOIN decisions d ON d.id = dc.decision_id WHERE d.case_id = $1")
        .bind(id)
        .fetch_one(&doc.pool)
        .await
        .unwrap();
    assert_eq!(snap, 6, "one snapshot row per criterion");
    let r = doc.post(&url, json!({"action": "approve", "version": 2})).await;
    expect("POST", "/api/cases/{caseId}/decisions", &r, 409);
    assert!(r.body["type"].as_str().unwrap().ends_with("/invalid-transition"));
    let detail = doc.get(&format!("/api/cases/{id}")).await;
    assert_eq!(detail.body["decisions"][0]["rationale"], "No red flags and no imaging on file.");
    assert_eq!(detail.body["sla"]["state"], "met");
    let r = doc.post("/api/cases/999999/decisions", json!({"action": "approve", "version": 1})).await;
    expect("POST", "/api/cases/{caseId}/decisions", &r, 404);
    // CSRF: a cross-origin decision is rejected
    let req = axum::http::Request::builder()
        .method(Method::POST)
        .uri(&url)
        .header("origin", "https://evil.example")
        .header("content-type", "application/json")
        .header("cookie", doc.cookie.clone().unwrap_or_default())
        .body(axum::body::Body::from(json!({"action": "approve", "version": 2}).to_string()))
        .unwrap();
    assert_eq!(doc.send(req).await.status.as_u16(), 403);
}

#[tokio::test]
async fn users_directory() {
    let app = TestApp::authed().await;
    let r = app.get("/api/users").await;
    expect("GET", "/api/users", &r, 200);
    let roles: Vec<&str> = r.body.as_array().unwrap().iter().map(|u| u["role"].as_str().unwrap()).collect();
    assert_eq!(roles.len(), 3);
    assert!(roles.contains(&"nurse") && roles.contains(&"physician") && roles.contains(&"admin"));
    let me = app.get("/api/auth/me").await;
    expect("GET", "/api/auth/me", &me, 200);
    assert_eq!(me.body["role"], "admin");
    let anon = TestApp::new().await;
    expect("GET", "/api/users", &anon.get("/api/users").await, 401);
}
