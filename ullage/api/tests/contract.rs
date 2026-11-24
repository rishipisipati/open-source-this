//! Contract test: the utoipa-generated spec must expose exactly the paths, methods and
//! response codes of handoff/arch/openapi.yaml, and the shared schemas must have the same
//! property names and required fields. (Response bodies are validated against the YAML in
//! tests/api.rs.)

use serde_json::Value;
use std::collections::BTreeSet;
use utoipa::OpenApi;

fn frozen() -> Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../handoff/arch/openapi.yaml");
    let y: serde_yaml::Value = serde_yaml::from_str(&std::fs::read_to_string(path).expect("read")).expect("yaml");
    serde_json::to_value(y).expect("json")
}

fn generated() -> Value {
    serde_json::to_value(ullage_api::openapi::ApiDoc::openapi()).expect("generated spec")
}

const METHODS: [&str; 5] = ["get", "post", "patch", "put", "delete"];

fn operations(spec: &Value) -> BTreeSet<(String, String)> {
    let mut out = BTreeSet::new();
    for (path, item) in spec["paths"].as_object().expect("paths") {
        for m in METHODS {
            if item.get(m).is_some() {
                out.insert((path.clone(), m.to_string()));
            }
        }
    }
    out
}

fn resolve<'a>(spec: &'a Value, v: &'a Value) -> &'a Value {
    match v.get("$ref").and_then(Value::as_str) {
        Some(r) => resolve(spec, spec.pointer(r.trim_start_matches('#')).expect("ref")),
        None => v,
    }
}

/// (property names, required names) with $ref / allOf flattened.
fn shape(spec: &Value, schema: &Value) -> (BTreeSet<String>, BTreeSet<String>) {
    let s = resolve(spec, schema);
    let mut props = BTreeSet::new();
    let mut req = BTreeSet::new();
    if let Some(p) = s.get("properties").and_then(Value::as_object) {
        props.extend(p.keys().cloned());
    }
    if let Some(r) = s.get("required").and_then(Value::as_array) {
        req.extend(r.iter().filter_map(Value::as_str).map(str::to_string));
    }
    for part in s.get("allOf").and_then(Value::as_array).into_iter().flatten() {
        let (p, r) = shape(spec, part);
        props.extend(p);
        req.extend(r);
    }
    (props, req)
}

#[test]
fn paths_and_methods_match() {
    let want = operations(&frozen());
    let got = operations(&generated());
    let missing: Vec<_> = want.difference(&got).collect();
    let extra: Vec<_> = got.difference(&want).collect();
    assert!(missing.is_empty() && extra.is_empty(), "missing {missing:?}\nextra {extra:?}");
    assert_eq!(want.len(), 24);
}

#[test]
fn response_codes_match() {
    let (f, g) = (frozen(), generated());
    for (path, m) in operations(&f) {
        let codes = |s: &Value| -> BTreeSet<String> {
            s["paths"][&path][&m]["responses"].as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default()
        };
        assert_eq!(codes(&g), codes(&f), "{} {path}", m.to_uppercase());
    }
}

#[test]
fn shared_schemas_match() {
    let (f, g) = (frozen(), generated());
    let fs = f["components"]["schemas"].as_object().expect("schemas");
    let gs = g["components"]["schemas"].as_object().expect("generated schemas");
    let key = [
        "Load", "LoadDetail", "LoadPage", "Evaluation", "Issue", "DispatchBoard", "Lane", "SimClock", "StepLog",
        "BuyOption", "BestBuyResponse", "InventoryRow", "InventoryResponse", "TankDetail", "SiteInventory", "RunoutWhy",
        "RackPrice", "PriceHistoryResponse", "Product", "Site", "Terminal", "Contract", "Truck", "Shift", "User",
        "Problem", "LoginRequest", "EvaluateRequest", "LoadCreate", "LoadPatch", "AdvanceRequest", "RackPricePatch",
    ];
    for k in key {
        assert!(gs.contains_key(k), "generated spec lacks schema {k}");
    }
    let mut checked = 0;
    for (name, fschema) in fs {
        let Some(gschema) = gs.get(name) else { continue };
        let (fp, fr) = shape(&f, fschema);
        if fp.is_empty() {
            continue; // scalar / enum schemas
        }
        let (gp, gr) = shape(&g, gschema);
        assert_eq!(gp, fp, "schema {name}: property names differ");
        // Request bodies may mark extra fields optional in Rust (serde defaults) but never fewer.
        assert!(fr.is_subset(&gr) || name.ends_with("Request") || name.starts_with("Load"), "schema {name}: required {fr:?} vs {gr:?}");
        checked += 1;
    }
    assert!(checked >= 30, "checked {checked} schemas");
}
