//! Route coverage: every (method, path) in openapi.yaml is routed, and every route is in
//! openapi.yaml. No schema diff; just the operation set and a smoke request per route.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use sqlx::postgres::PgPoolOptions;

fn openapi_path() -> PathBuf {
    std::env::var("HEISEN_OPENAPI")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../handoff/arch/openapi.yaml")
        })
}

fn openapi_operations() -> BTreeSet<(String, String)> {
    let text = std::fs::read_to_string(openapi_path()).expect("openapi.yaml readable");
    let doc: serde_yaml::Value = serde_yaml::from_str(&text).expect("valid YAML");
    let paths = doc["paths"].as_mapping().expect("paths mapping");
    let mut ops = BTreeSet::new();
    for (path, item) in paths {
        let path = path.as_str().unwrap().to_string();
        for (key, _) in item.as_mapping().unwrap() {
            let key = key.as_str().unwrap();
            if ["get", "post", "put", "patch", "delete", "head", "options"].contains(&key) {
                ops.insert((key.to_uppercase(), path.clone()));
            }
        }
    }
    ops
}

fn routed_operations() -> BTreeSet<(String, String)> {
    heisen_api::route_table()
        .into_iter()
        .map(|(m, p)| (m.to_string(), p.to_string()))
        .collect()
}

#[test]
fn every_openapi_operation_is_routed_and_vice_versa() {
    let spec = openapi_operations();
    let routed = routed_operations();
    assert_eq!(spec.len(), 25, "contract lists 25 operations");
    let missing: Vec<_> = spec.difference(&routed).collect();
    let extra: Vec<_> = routed.difference(&spec).collect();
    assert!(
        missing.is_empty(),
        "in openapi.yaml but not routed: {missing:?}"
    );
    assert!(
        extra.is_empty(),
        "routed but not in openapi.yaml: {extra:?}"
    );
}

#[tokio::test]
async fn every_route_reaches_a_handler() {
    // No database needed: every route rejects an anonymous request before touching it,
    // except health, which reports 503 for the unreachable pool.
    let pool = PgPoolOptions::new()
        .acquire_timeout(Duration::from_millis(300))
        .connect_lazy("postgres://nobody@127.0.0.1:1/none")
        .unwrap();
    let app = common::TestApp {
        app: common::app_for(pool.clone()),
        pool,
        cookie: None,
    };
    for (method, path) in routed_operations() {
        let uri = path
            .replace("{p}", "acme-monorepo")
            .replace("{testId}", "1")
            .replace("{runId}", "1");
        let req = Request::builder()
            .method(Method::from_bytes(method.as_bytes()).unwrap())
            .uri(&uri)
            .body(Body::empty())
            .unwrap();
        let res = app.send(req).await;
        assert_ne!(res.status, StatusCode::METHOD_NOT_ALLOWED, "{method} {uri}");
        assert_ne!(res.body["detail"], "No such API route.", "{method} {uri}");
        assert!(
            res.status.is_client_error() || res.status.is_server_error(),
            "{method} {uri}: {}",
            res.status
        );
    }
    // And an unknown path really is the router's 404.
    let res = app.get("/api/v1/nope").await;
    common::assert_problem(&res, StatusCode::NOT_FOUND, "not-found");
    assert_eq!(res.body["detail"], "No such API route.");
    let res = app
        .send(Request::put("/api/v1/me").body(Body::empty()).unwrap())
        .await;
    common::assert_problem(&res, StatusCode::METHOD_NOT_ALLOWED, "method-not-allowed");
}
