//! Contract test: the utoipa-generated spec must expose exactly the frozen contract's
//! paths, methods, operationIds and response status codes (handoff/arch/openapi.yaml).

use std::collections::BTreeSet;

use serde_json::Value;
use utoipa::OpenApi;

const METHODS: [&str; 5] = ["get", "post", "put", "patch", "delete"];

fn operations(spec: &Value) -> BTreeSet<(String, String, String, String)> {
    let mut out = BTreeSet::new();
    let paths = spec["paths"].as_object().expect("paths");
    for (path, item) in paths {
        for m in METHODS {
            if let Some(op) = item.get(m) {
                let id = op["operationId"].as_str().unwrap_or("").to_string();
                let codes: BTreeSet<String> =
                    op["responses"].as_object().map(|r| r.keys().map(|k| k.to_uppercase()).collect()).unwrap_or_default();
                out.insert((path.clone(), m.to_string(), id, codes.into_iter().collect::<Vec<_>>().join(",")));
            }
        }
    }
    out
}

#[test]
fn generated_spec_matches_contract() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../handoff/arch/openapi.yaml");
    let text = std::fs::read_to_string(path).expect("read openapi.yaml");
    let contract: Value = serde_yaml::from_str(&text).expect("parse yaml");
    let generated: Value = serde_json::to_value(cairn_api::openapi::ApiDoc::openapi()).expect("spec");

    let want = operations(&contract);
    let got = operations(&generated);
    assert_eq!(want.len(), 22, "contract has 22 operations");
    let missing: Vec<_> = want.difference(&got).collect();
    let extra: Vec<_> = got.difference(&want).collect();
    assert!(missing.is_empty() && extra.is_empty(), "missing from API: {missing:#?}\nextra in API: {extra:#?}");
}

#[test]
fn healthz_is_not_in_the_spec() {
    let generated = serde_json::to_value(cairn_api::openapi::ApiDoc::openapi()).expect("spec");
    assert!(generated["paths"].get("/healthz").is_none());
}
