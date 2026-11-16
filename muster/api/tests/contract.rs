//! Contract test: the utoipa-generated spec must expose exactly the frozen contract's paths,
//! methods, status codes and operation ids (handoff/arch/openapi.yaml).

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use serde_json::Value;

type Surface = BTreeMap<(String, String), (Option<String>, BTreeSet<String>)>;

const METHODS: &[&str] = &["get", "put", "post", "delete", "options", "head", "patch", "trace"];

fn surface(doc: &Value) -> Surface {
    let mut out = Surface::new();
    let Some(paths) = doc.get("paths").and_then(Value::as_object) else { return out };
    for (path, item) in paths {
        let Some(item) = item.as_object() else { continue };
        for (method, op) in item {
            if !METHODS.contains(&method.as_str()) {
                continue;
            }
            let codes =
                op.get("responses").and_then(Value::as_object).map(|r| r.keys().cloned().collect()).unwrap_or_default();
            let op_id = op.get("operationId").and_then(Value::as_str).map(str::to_string);
            out.insert((path.clone(), method.clone()), (op_id, codes));
        }
    }
    out
}

#[test]
fn generated_spec_matches_frozen_contract() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../handoff/arch/openapi.yaml");
    let text = std::fs::read_to_string(path).expect("handoff/arch/openapi.yaml must exist next to api/");
    let contract: Value = serde_yaml::from_str(&text).expect("valid yaml");
    let generated: Value = serde_json::from_str(&muster_api::openapi::json()).expect("valid json");

    let want = surface(&contract);
    let got = surface(&generated);
    assert_eq!(want.len(), 34, "contract has 34 operations");

    let missing: Vec<_> = want.keys().filter(|k| !got.contains_key(*k)).collect();
    let extra: Vec<_> = got.keys().filter(|k| !want.contains_key(*k)).collect();
    assert!(missing.is_empty(), "operations missing from the implementation: {missing:?}");
    assert!(extra.is_empty(), "operations not in the contract: {extra:?}");

    for (key, (want_id, want_codes)) in &want {
        let (got_id, got_codes) = &got[key];
        assert_eq!(got_id, want_id, "operationId for {key:?}");
        assert_eq!(got_codes, want_codes, "status codes for {key:?}");
    }
}

#[test]
fn generated_spec_declares_both_security_schemes() {
    let generated: Value = serde_json::from_str(&muster_api::openapi::json()).expect("valid json");
    let schemes = &generated["components"]["securitySchemes"];
    assert_eq!(schemes["cookieAuth"]["in"], "cookie");
    assert_eq!(schemes["cookieAuth"]["name"], "muster_session");
    assert_eq!(schemes["deviceToken"]["scheme"], "bearer");
}
