//! Contract test: the implemented routes (paths, methods, status codes) must match
//! handoff/arch/openapi.yaml exactly, and the real router must serve each of them.
//! Mutating cookie routes list 403 (CSRF guard) in both (handoff/arch/changes.md, item 1).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use axum::http::{Method, StatusCode};
use common::*;
use fogline_server::contract::ROUTES;
use serde_json::Value;
use sqlx::PgPool;
use std::collections::{BTreeMap, BTreeSet};

type Ops = BTreeMap<(String, String), BTreeSet<u16>>;

fn spec_ops() -> Ops {
    let mut out = Ops::new();
    let paths = spec()["paths"].as_object().expect("paths");
    for (path, item) in paths {
        for (method, op) in item.as_object().expect("path item") {
            if !["get", "post", "put", "patch", "delete"].contains(&method.as_str()) {
                continue;
            }
            let statuses = op["responses"]
                .as_object()
                .expect("responses")
                .keys()
                .map(|k| k.parse::<u16>().expect("status"))
                .collect();
            out.insert((method.to_uppercase(), path.clone()), statuses);
        }
    }
    out
}

fn impl_ops() -> Ops {
    ROUTES
        .iter()
        .map(|r| {
            let s: BTreeSet<u16> = r.statuses.iter().copied().collect();
            ((r.method.to_string(), r.path.to_string()), s)
        })
        .collect()
}

#[test]
fn routes_and_status_codes_match_openapi() {
    let spec = spec_ops();
    let ours = impl_ops();
    assert_eq!(spec.len(), 25, "the frozen contract has 25 operations");
    let spec_keys: BTreeSet<_> = spec.keys().collect();
    let our_keys: BTreeSet<_> = ours.keys().collect();
    assert_eq!(spec_keys, our_keys, "paths/methods differ");
    for (k, statuses) in &spec {
        assert_eq!(
            Some(statuses),
            ours.get(k),
            "status codes differ for {} {}",
            k.0,
            k.1
        );
    }
}

#[test]
fn every_response_schema_ref_exists() {
    let comps = spec()["components"]["schemas"].as_object().unwrap();
    let text = serde_json::to_string(&spec()["paths"]).unwrap();
    for part in text.split("#/components/schemas/").skip(1) {
        let name: String = part.chars().take_while(|c| c.is_alphanumeric()).collect();
        assert!(comps.contains_key(&name), "missing schema {name}");
    }
}

/// Every operation is routed (never 404/405) and its unauthenticated or empty-body answer
/// is one of its documented statuses.
#[sqlx::test(migrations = "./migrations")]
async fn router_serves_every_operation(pool: PgPool) {
    let (app, _state) = app(pool).await;
    for r in ROUTES {
        let path = r.path.replace("{id}", "1");
        let method = Method::from_bytes(r.method.as_bytes()).unwrap();
        let body = if method == Method::GET {
            None
        } else {
            Some(Value::Object(Default::default()))
        };
        let res = send(&app, method.clone(), &path, None, body).await;
        assert_ne!(
            res.status,
            StatusCode::NOT_FOUND,
            "{} {} not routed",
            r.method,
            r.path
        );
        assert_ne!(
            res.status,
            StatusCode::METHOD_NOT_ALLOWED,
            "{} {} wrong method",
            r.method,
            r.path
        );
        assert!(
            r.statuses.contains(&res.status.as_u16()),
            "{} {} answered {} (documented {:?})",
            r.method,
            r.path,
            res.status,
            r.statuses
        );
        if res.status.as_u16() >= 400 {
            assert_eq!(
                res.headers
                    .get("content-type")
                    .and_then(|v| v.to_str().ok()),
                Some("application/problem+json")
            );
        }
    }
    // Unknown routes are problem+json 404s too.
    let res = send(&app, Method::GET, "/api/nope", None, None).await;
    assert_eq!(res.status, StatusCode::NOT_FOUND);
}
