//! Domain integration tests: a happy path and an error path for every Wayfold operation, each
//! response validated against handoff/arch/openapi.yaml via `expect`.

mod common;

use axum::http::{header, Method};
use common::{expect, TestApp};
use serde_json::{json, Value};

async fn trip_id(app: &TestApp, title: &str) -> i64 {
    sqlx::query_scalar("SELECT id FROM trips WHERE title = $1").bind(title).fetch_one(&app.pool).await.expect("trip")
}

async fn place_id(app: &TestApp, name: &str) -> i64 {
    sqlx::query_scalar("SELECT id FROM places WHERE name = $1").bind(name).fetch_one(&app.pool).await.expect("place")
}

fn week(open: i64, close: i64) -> Value {
    json!((0..7).map(|_| json!([{"open_min": open, "close_min": close}])).collect::<Vec<_>>())
}

fn new_place(name: &str) -> Value {
    json!({
        "name": name, "kind": "food", "district_id": 1, "lat": 40.15, "lon": -70.0, "tags": ["food", "local"],
        "price_level": 2, "typical_cost_cents": 2200, "duration_min": 60, "rating_tenths": 44, "hours": week(600, 1320)
    })
}

fn layout_of(plan: &Value) -> Value {
    plan["layout"].clone()
}

#[tokio::test]
async fn map_geometry() {
    let app = TestApp::authed().await;
    let r = app.get("/api/map").await;
    expect("GET", "/api/map", &r, 200);
    assert_eq!(r.body["city"], "Port Calloway");
    assert_eq!(r.body["districts"].as_array().map(Vec::len), Some(8));
    assert!(r.body["roads"].as_array().is_some_and(|v| v.len() >= 6));
    assert!(r.body["parks"].as_array().is_some_and(|v| !v.is_empty()));
    let cc = r.headers.get(header::CACHE_CONTROL).and_then(|v| v.to_str().ok()).unwrap_or("");
    assert!(cc.contains("max-age=3600"), "{cc}");
    let anon = TestApp::new().await;
    expect("GET", "/api/map", &anon.get("/api/map").await, 401);
}

#[tokio::test]
async fn places_list_filters_sort_and_errors() {
    let app = TestApp::authed().await;
    let all = app.get("/api/places?limit=500").await;
    expect("GET", "/api/places", &all, 200);
    let total = all.body["total"].as_i64().unwrap_or(0);
    assert!((130..=150).contains(&total), "{total}");
    // Every place sits inside the map and inside its district's bounding box.
    let map = app.get("/api/map").await.body;
    for p in all.body["items"].as_array().into_iter().flatten() {
        let d = map["districts"].as_array().and_then(|ds| ds.iter().find(|d| d["id"] == p["district_id"])).expect("district");
        let xs: Vec<i64> = d["polygon"].as_array().into_iter().flatten().filter_map(|pt| pt[0].as_i64()).collect();
        let ys: Vec<i64> = d["polygon"].as_array().into_iter().flatten().filter_map(|pt| pt[1].as_i64()).collect();
        let (x, y) = (p["x_m"].as_i64().unwrap_or(-1), p["y_m"].as_i64().unwrap_or(-1));
        assert!(xs.iter().min() <= Some(&x) && xs.iter().max() >= Some(&x), "{}", p["name"]);
        assert!(ys.iter().min() <= Some(&y) && ys.iter().max() >= Some(&y), "{}", p["name"]);
        assert_eq!(p["hours"].as_array().map(Vec::len), Some(7));
    }
    let r = app.get("/api/places?kind=food&kind=night&tag=music&tag=markets&sort=-rating&limit=5&offset=1").await;
    expect("GET", "/api/places", &r, 200);
    let items = r.body["items"].as_array().cloned().unwrap_or_default();
    assert!(items.len() <= 5 && !items.is_empty());
    assert!(items.iter().all(|p| p["kind"] == "food" || p["kind"] == "night"));
    let ratings: Vec<i64> = items.iter().filter_map(|p| p["rating_tenths"].as_i64()).collect();
    assert!(ratings.windows(2).all(|w| w[0] >= w[1]), "{ratings:?}");
    let r = app.get("/api/places?q=gull&kind=stay").await;
    expect("GET", "/api/places", &r, 200);
    assert_eq!(r.body["items"][0]["name"], "Gull Point Family Suites");
    let r = app.get("/api/places?q=100%25").await;
    expect("GET", "/api/places", &r, 200);
    assert_eq!(r.body["total"], 0);
    let r = app.get("/api/places?kind=boat&max_price=9&sort=size").await;
    expect("GET", "/api/places", &r, 422);
    assert!(r.body["errors"]["kind"].is_array() && r.body["errors"]["max_price"].is_array() && r.body["errors"]["sort"].is_array());
    let anon = TestApp::new().await;
    expect("GET", "/api/places", &anon.get("/api/places").await, 401);
}

#[tokio::test]
async fn place_create_update_delete() {
    let app = TestApp::authed().await;
    let r = app.post("/api/places", new_place("Harbour Hot Pot")).await;
    expect("POST", "/api/places", &r, 201);
    let id = r.body["id"].as_i64().unwrap_or(0);
    assert_eq!(r.body["district_name"], "Old Harbour");
    assert_eq!(r.body["hours"][3][0]["close_min"], 1320);
    let dup = app.post("/api/places", new_place("harbour hot pot")).await;
    expect("POST", "/api/places", &dup, 409);
    let bad = app.post("/api/places", json!({"name": "", "kind": "boat", "tags": ["x"], "hours": []})).await;
    expect("POST", "/api/places", &bad, 422);
    for f in ["name", "kind", "district_id", "lat", "tags", "hours", "price_level"] {
        assert!(bad.body["errors"][f].is_array(), "{f}: {}", bad.body);
    }
    let overlap = json!({"hours": [[{"open_min": 600, "close_min": 900}, {"open_min": 800, "close_min": 1000}], [], [], [], [], [], []]});
    let r = app.patch(&format!("/api/places/{id}"), overlap).await;
    expect("PATCH", "/api/places/{placeId}", &r, 422);
    assert!(r.body["errors"]["hours[0]"].is_array());
    let late = json!({"rating_tenths": 49, "hours": [[], [{"open_min": 1080, "close_min": 1560}], [], [], [], [], []]});
    let r = app.patch(&format!("/api/places/{id}"), late).await;
    expect("PATCH", "/api/places/{placeId}", &r, 200);
    assert_eq!(r.body["rating_tenths"], 49);
    assert_eq!(r.body["name"], "Harbour Hot Pot");
    assert_eq!(r.body["hours"][0], json!([]));
    assert_eq!(r.body["hours"][1][0]["close_min"], 1560);
    let r = app.patch(&format!("/api/places/{id}"), json!({"name": "Oyster & Ash"})).await;
    expect("PATCH", "/api/places/{placeId}", &r, 409);
    expect("PATCH", "/api/places/{placeId}", &app.patch(&format!("/api/places/{id}"), json!({})).await, 422);
    expect("PATCH", "/api/places/{placeId}", &app.patch("/api/places/99999", json!({"rating_tenths": 1})).await, 404);
    // Deleting a place used in a saved plan removes it and bumps that plan's version.
    let design = trip_id(&app, "Two-day design sprint").await;
    let before = app.get(&format!("/api/trips/{design}/plan")).await.body;
    let museum = place_id(&app, "Foundry Design Museum").await;
    let r = app.delete(&format!("/api/places/{museum}")).await;
    expect("DELETE", "/api/places/{placeId}", &r, 204);
    let after = app.get(&format!("/api/trips/{design}/plan")).await.body;
    assert_eq!(after["version"].as_i64(), before["version"].as_i64().map(|v| v + 1));
    assert_eq!(after["evaluation"]["totals"]["stops"], 11);
    expect("DELETE", "/api/places/{placeId}", &app.delete(&format!("/api/places/{museum}")).await, 404);
    expect("DELETE", "/api/places/{placeId}", &app.delete(&format!("/api/places/{id}")).await, 204);
}

#[tokio::test]
async fn trips_list_create_get_patch_delete() {
    let app = TestApp::authed().await;
    let r = app.get("/api/trips").await;
    expect("GET", "/api/trips", &r, 200);
    let items = r.body["items"].as_array().cloned().unwrap_or_default();
    assert_eq!(items.len(), 3);
    let family = items.iter().find(|t| t["title"] == "Family harbour days").cloned().unwrap_or_default();
    assert_eq!(family["members"].as_array().map(Vec::len), Some(4));
    assert_eq!(family["conflict_count"], Value::Null);
    let design = items.iter().find(|t| t["title"] == "Two-day design sprint").cloned().unwrap_or_default();
    assert_eq!(design["conflict_count"], 1);
    assert_eq!(design["end_date"], "2026-04-14");
    let stay = place_id(&app, "Quayside Grand").await;
    let body = json!({"title": "Quay weekend", "start_date": "2026-05-01", "days": 3, "daily_budget_cents": 15000,
                      "pace": "balanced", "mode": "walk", "stay_place_id": stay});
    let r = app.post("/api/trips", body).await;
    expect("POST", "/api/trips", &r, 201);
    let id = r.body["id"].as_i64().unwrap_or(0);
    assert_eq!((r.body["plan_version"].clone(), r.body["stay_name"].clone()), (json!(1), json!("Quayside Grand")));
    let r = app.post("/api/trips", json!({"title": " ", "start_date": "May 1", "days": 9, "pace": "slow", "mode": "car"})).await;
    expect("POST", "/api/trips", &r, 422);
    for f in ["title", "start_date", "days", "daily_budget_cents", "pace", "mode"] {
        assert!(r.body["errors"][f].is_array(), "{f}");
    }
    let r = app.get(&format!("/api/trips/{id}")).await;
    expect("GET", "/api/trips/{tripId}", &r, 200);
    expect("GET", "/api/trips/{tripId}", &app.get("/api/trips/99999").await, 404);
    expect("GET", "/api/trips/{tripId}", &app.get("/api/trips/abc").await, 404);
    // Party trip: intent is the max weight per tag, sorted.
    let fam = trip_id(&app, "Family harbour days").await;
    let r = app.get(&format!("/api/trips/{fam}")).await;
    expect("GET", "/api/trips/{tripId}", &r, 200);
    assert_eq!(r.body["intent"][0]["weight"], 3);
    // Lowering days drops stops on removed days and bumps the plan version.
    let design_id = trip_id(&app, "Two-day design sprint").await;
    let r = app.patch(&format!("/api/trips/{design_id}"), json!({"days": 1, "stay_place_id": null})).await;
    expect("PATCH", "/api/trips/{tripId}", &r, 200);
    assert_eq!((r.body["days"].clone(), r.body["plan_version"].clone(), r.body["stop_count"].clone()), (json!(1), json!(3), json!(6)));
    assert_eq!(r.body["stay_place_id"], Value::Null);
    let museum = place_id(&app, "Tidehall Gallery").await;
    let r = app.patch(&format!("/api/trips/{design_id}"), json!({"stay_place_id": museum})).await;
    expect("PATCH", "/api/trips/{tripId}", &r, 422);
    assert!(r.body["errors"]["stay_place_id"].is_array());
    expect("PATCH", "/api/trips/{tripId}", &app.patch("/api/trips/99999", json!({"title": "x"})).await, 404);
    expect("DELETE", "/api/trips/{tripId}", &app.delete(&format!("/api/trips/{id}")).await, 204);
    expect("DELETE", "/api/trips/{tripId}", &app.delete(&format!("/api/trips/{id}")).await, 404);
}

#[tokio::test]
async fn other_users_trips_are_not_found() {
    let mut app = TestApp::authed().await;
    let fam = trip_id(&app, "Family harbour days").await;
    let hash = wayfold_api::http::auth::hash_new_password("another-secret-pw").expect("hash");
    wayfold_api::store::users::insert(&app.pool, "other@wayfold.dev", "Other", &hash).await.expect("user");
    let r = app.post("/api/auth/login", json!({"email": "other@wayfold.dev", "password": "another-secret-pw"})).await;
    app.cookie = r.headers.get(header::SET_COOKIE).and_then(|v| v.to_str().ok()).and_then(|c| c.split(';').next()).map(str::to_string);
    let r = app.get("/api/trips").await;
    expect("GET", "/api/trips", &r, 200);
    assert_eq!(r.body["items"], json!([]));
    expect("GET", "/api/trips/{tripId}", &app.get(&format!("/api/trips/{fam}")).await, 404);
    expect("POST", "/api/trips/{tripId}/evaluate", &app.post(&format!("/api/trips/{fam}/evaluate"), json!({"layout": {"days": []}})).await, 404);
    expect("DELETE", "/api/trips/{tripId}", &app.delete(&format!("/api/trips/{fam}")).await, 404);
    let anon = TestApp::new().await;
    expect("GET", "/api/trips", &anon.get("/api/trips").await, 401);
}

#[tokio::test]
async fn members_add_edit_remove() {
    let app = TestApp::authed().await;
    let food = trip_id(&app, "Slow food weekend").await;
    let r = app.post(&format!("/api/trips/{food}/members"), json!({"name": "Kit", "interests": {"music": 2, "art": 0}})).await;
    expect("POST", "/api/trips/{tripId}/members", &r, 201);
    let kit = r.body["id"].as_i64().unwrap_or(0);
    assert_eq!((r.body["color_index"].clone(), r.body["earliest_start_min"].clone(), r.body["max_walk_m"].clone()), (json!(3), json!(540), json!(8000)));
    assert_eq!(r.body["interests"], json!({"music": 2}));
    let r = app.post(&format!("/api/trips/{food}/members"), json!({"name": "X", "max_walk_m": 50, "interests": {"surfing": 1}})).await;
    expect("POST", "/api/trips/{tripId}/members", &r, 422);
    assert!(r.body["errors"]["max_walk_m"].is_array() && r.body["errors"]["interests.surfing"].is_array());
    expect("POST", "/api/trips/{tripId}/members", &app.post("/api/trips/99999/members", json!({"name": "Z"})).await, 404);
    for n in ["A", "B", "C"] {
        let r = app.post(&format!("/api/trips/{food}/members"), json!({"name": n})).await;
        expect("POST", "/api/trips/{tripId}/members", &r, 201);
    }
    let full = app.post(&format!("/api/trips/{food}/members"), json!({"name": "Seventh"})).await;
    expect("POST", "/api/trips/{tripId}/members", &full, 409);
    let path = format!("/api/trips/{food}/members/{kit}");
    let r = app.patch(&path, json!({"interests": {"food": 3, "music": 0}, "earliest_start_min": 600})).await;
    expect("PATCH", "/api/trips/{tripId}/members/{memberId}", &r, 200);
    assert_eq!(r.body["interests"], json!({"food": 3}));
    assert_eq!((r.body["name"].clone(), r.body["earliest_start_min"].clone()), (json!("Kit"), json!(600)));
    expect("PATCH", "/api/trips/{tripId}/members/{memberId}", &app.patch(&path, json!({"color_index": 9})).await, 422);
    let other = format!("/api/trips/{}/members/{kit}", trip_id(&app, "Family harbour days").await);
    expect("PATCH", "/api/trips/{tripId}/members/{memberId}", &app.patch(&other, json!({"name": "Y"})).await, 404);
    expect("DELETE", "/api/trips/{tripId}/members/{memberId}", &app.delete(&other).await, 404);
    expect("DELETE", "/api/trips/{tripId}/members/{memberId}", &app.delete(&path).await, 204);
    let t = app.get(&format!("/api/trips/{food}")).await;
    assert_eq!(t.body["members"].as_array().map(Vec::len), Some(5));
    // Member writes refresh the saved plan's conflict count.
    assert!(t.body["conflict_count"].is_i64());
}

#[tokio::test]
async fn plan_get_save_and_stale_version() {
    let app = TestApp::authed().await;
    let design = trip_id(&app, "Two-day design sprint").await;
    let r = app.get(&format!("/api/trips/{design}/plan")).await;
    expect("GET", "/api/trips/{tripId}/plan", &r, 200);
    let version = r.body["version"].as_i64().unwrap_or(0);
    let conflicts = r.body["evaluation"]["conflicts"].as_array().cloned().unwrap_or_default();
    assert_eq!(conflicts.len(), 1, "{conflicts:?}");
    assert_eq!(conflicts[0]["code"], "closed");
    assert_eq!(conflicts[0]["severity"], "error");
    assert_eq!(r.body["layout"]["days"][1]["stops"][5]["pinned_start_min"], 1200);
    expect("GET", "/api/trips/{tripId}/plan", &app.get("/api/trips/99999/plan").await, 404);
    // Fix the conflict: move the museum to Tuesday (open) and save.
    let mut layout = layout_of(&r.body);
    let museum = layout["days"][0]["stops"].as_array_mut().map(|s| s.remove(1)).unwrap_or(Value::Null);
    if let Some(s) = layout["days"][1]["stops"].as_array_mut() {
        s.insert(1, museum);
    }
    let r = app.put(&format!("/api/trips/{design}/plan"), json!({"version": version, "layout": layout})).await;
    expect("PUT", "/api/trips/{tripId}/plan", &r, 200);
    assert_eq!(r.body["version"].as_i64(), Some(version + 1));
    assert!(r.body["saved_at"].is_string());
    assert_eq!(r.body["evaluation"]["totals"]["errors"], 0);
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM trip_stops WHERE trip_id = $1").bind(design).fetch_one(&app.pool).await.expect("count");
    assert_eq!(n, 12);
    let trip = app.get(&format!("/api/trips/{design}")).await;
    assert_eq!(trip.body["conflict_count"], r.body["evaluation"]["totals"]["warnings"]);
    // The old version is stale now.
    let stale = app.put(&format!("/api/trips/{design}/plan"), json!({"version": version, "layout": layout})).await;
    expect("PUT", "/api/trips/{tripId}/plan", &stale, 409);
    assert!(stale.body["type"].as_str().is_some_and(|t| t.ends_with("stale-plan")));
    // Bad layouts: wrong number of days, a stay as a stop, a duplicate.
    let stay = place_id(&app, "Foundry Loft Hotel").await;
    let bad = json!({"version": version + 1, "layout": {"days": [{"stops": [{"place_id": stay}]}]}});
    let r = app.put(&format!("/api/trips/{design}/plan"), bad).await;
    expect("PUT", "/api/trips/{tripId}/plan", &r, 422);
    assert!(r.body["errors"]["layout.days"].is_array());
    let dup = json!({"version": version + 1, "layout": {"days": [{"stops": [{"place_id": stay}]}, {"stops": [{"place_id": 99999}, {"place_id": 99999}]}]}});
    let r = app.put(&format!("/api/trips/{design}/plan"), dup).await;
    expect("PUT", "/api/trips/{tripId}/plan", &r, 422);
    assert!(r.body["errors"]["layout.days[1].stops[1].place_id"].is_array());
    expect("PUT", "/api/trips/{tripId}/plan", &app.put("/api/trips/99999/plan", json!({"version": 1, "layout": {"days": []}})).await, 404);
}

#[tokio::test]
async fn evaluate_draft_layouts() {
    let app = TestApp::authed().await;
    let design = trip_id(&app, "Two-day design sprint").await;
    let museum = place_id(&app, "Foundry Design Museum").await;
    let cafe = place_id(&app, "Anvil Coffee Roasters").await;
    let body = json!({"layout": {"days": [
        {"stops": [{"place_id": cafe, "pinned_start_min": 480}, {"place_id": museum}]},
        {"stops": [{"place_id": museum}]}
    ]}});
    // A place twice is a 422 even for drafts.
    expect("POST", "/api/trips/{tripId}/evaluate", &app.post(&format!("/api/trips/{design}/evaluate"), body).await, 422);
    let body = json!({"layout": {"days": [{"stops": [{"place_id": cafe, "pinned_start_min": 480}, {"place_id": museum}]}, {"stops": []}]}});
    let r = app.post(&format!("/api/trips/{design}/evaluate"), body).await;
    expect("POST", "/api/trips/{tripId}/evaluate", &r, 200);
    let codes: Vec<&str> = r.body["conflicts"].as_array().into_iter().flatten().filter_map(|c| c["code"].as_str()).collect();
    assert_eq!(codes.first(), Some(&"closed"), "{codes:?}");
    assert!(codes.contains(&"early_start"), "{codes:?}");
    let day = &r.body["days"][0];
    assert_eq!(day["date"], "2026-04-13");
    assert_eq!(day["legs"].as_array().map(Vec::len), Some(3));
    assert_eq!(day["legs"][0]["from_place_id"], Value::Null);
    assert_eq!(r.body["satisfaction"].as_array().map(Vec::len), Some(2));
    assert!(r.body["least_happy_member_id"].is_i64());
    // Nothing was saved.
    let plan = app.get(&format!("/api/trips/{design}/plan")).await;
    assert_eq!(plan.body["evaluation"]["totals"]["stops"], 12);
    let r = app.post(&format!("/api/trips/{design}/evaluate"), json!({"layout": {"days": "nope"}})).await;
    expect("POST", "/api/trips/{tripId}/evaluate", &r, 422);
    let r = app.post("/api/trips/99999/evaluate", json!({"layout": {"days": [{"stops": []}]}})).await;
    expect("POST", "/api/trips/{tripId}/evaluate", &r, 404);
    // CSRF: unsafe method without Origin is refused.
    let mut req = app.request(Method::POST, &format!("/api/trips/{design}/evaluate"), Some(json!({"layout": {"days": []}})));
    req.headers_mut().remove(header::ORIGIN);
    assert_eq!(app.send(req).await.status.as_u16(), 403);
}

#[tokio::test]
async fn rank_with_breakdown() {
    let app = TestApp::authed().await;
    let food = trip_id(&app, "Slow food weekend").await;
    let r = app.get(&format!("/api/trips/{food}/rank?limit=20")).await;
    expect("GET", "/api/trips/{tripId}/rank", &r, 200);
    assert_eq!(r.body["party_has_interests"], true);
    let items = r.body["items"].as_array().cloned().unwrap_or_default();
    assert_eq!(items.len(), 20);
    assert!(r.body["total"].as_i64().unwrap_or(0) > 100);
    let scores: Vec<i64> = items.iter().filter_map(|i| i["score"].as_i64()).collect();
    assert!(scores.windows(2).all(|w| w[0] >= w[1]), "{scores:?}");
    for it in &items {
        assert_ne!(it["place"]["kind"], "stay");
        let pts: i64 = it["breakdown"]["terms"].as_array().into_iter().flatten().filter_map(|t| t["points"].as_i64()).sum();
        assert_eq!(pts, it["score"].as_i64().unwrap_or(-1));
        assert_eq!(it["breakdown"]["members"].as_array().map(Vec::len), Some(2));
        assert!(it["distance_m"].is_i64());
    }
    let r = app.get(&format!("/api/trips/{food}/rank?kind=stay")).await;
    expect("GET", "/api/trips/{tripId}/rank", &r, 200);
    assert_eq!(r.body["total"], 0);
    let r = app.get(&format!("/api/trips/{food}/rank?sort=distance&tag=coffee&district_id=1")).await;
    expect("GET", "/api/trips/{tripId}/rank", &r, 200);
    let d: Vec<i64> = r.body["items"].as_array().into_iter().flatten().filter_map(|i| i["distance_m"].as_i64()).collect();
    assert!(!d.is_empty() && d.windows(2).all(|w| w[0] <= w[1]), "{d:?}");
    expect("GET", "/api/trips/{tripId}/rank", &app.get(&format!("/api/trips/{food}/rank?sort=best&limit=0")).await, 422);
    expect("GET", "/api/trips/{tripId}/rank", &app.get("/api/trips/99999/rank").await, 404);
    // A new trip without members or stay: no interests, neutral distance.
    let t = app.post("/api/trips", json!({"title": "Solo", "start_date": "2026-06-01", "days": 1, "daily_budget_cents": 5000, "pace": "relaxed", "mode": "walk"})).await;
    let r = app.get(&format!("/api/trips/{}/rank?limit=3", t.body["id"])).await;
    expect("GET", "/api/trips/{tripId}/rank", &r, 200);
    assert_eq!(r.body["party_has_interests"], false);
    assert_eq!(r.body["items"][0]["distance_m"], Value::Null);
}

#[tokio::test]
async fn solve_proposes_feasible_deterministic_plans() {
    let app = TestApp::authed().await;
    let fam = trip_id(&app, "Family harbour days").await;
    let path = format!("/api/trips/{fam}/solve");
    let a = app.call(Method::POST, &path, None).await;
    expect("POST", "/api/trips/{tripId}/solve", &a, 200);
    let days = a.body["layout"]["days"].as_array().cloned().unwrap_or_default();
    assert_eq!(days.len(), 4);
    assert!(days.iter().all(|d| d["stops"].as_array().is_some_and(|s| !s.is_empty() && s.len() <= 3)));
    assert_eq!(a.body["evaluation"]["totals"]["errors"], 0);
    assert_eq!(a.body["stats"]["candidates"], 60);
    let b = app.post(&path, json!({"seed": 0})).await;
    expect("POST", "/api/trips/{tripId}/solve", &b, 200);
    assert_eq!(a.body["layout"], b.body["layout"]);
    // Not saved; the proposal evaluates the same through /evaluate.
    let e = app.post(&format!("/api/trips/{fam}/evaluate"), json!({"layout": a.body["layout"]})).await;
    expect("POST", "/api/trips/{tripId}/evaluate", &e, 200);
    assert_eq!(e.body["satisfaction"], a.body["evaluation"]["satisfaction"]);
    assert_eq!(app.get(&format!("/api/trips/{fam}/plan")).await.body["evaluation"]["totals"]["stops"], 0);
    expect("POST", "/api/trips/{tripId}/solve", &app.post(&path, json!({"seed": -1})).await, 422);
    expect("POST", "/api/trips/{tripId}/solve", &app.post("/api/trips/99999/solve", json!({})).await, 404);
    // Nothing to visit -> 422 infeasible.
    sqlx::query("DELETE FROM places WHERE kind <> 'stay'").execute(&app.pool).await.expect("wipe");
    let r = app.post(&path, json!({"seed": 3})).await;
    expect("POST", "/api/trips/{tripId}/solve", &r, 422);
    assert!(r.body["type"].as_str().is_some_and(|t| t.ends_with("infeasible")));
}
