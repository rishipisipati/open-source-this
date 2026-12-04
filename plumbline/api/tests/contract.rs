//! Contract test: the utoipa-generated spec must match the frozen contract (api/openapi.yaml)
//! on paths, methods, status codes, schema names and (effective) required fields.

use std::collections::{BTreeMap, BTreeSet};

use plumbline_api::openapi::ApiDoc;
use serde_json::Value;
use utoipa::OpenApi;

const METHODS: [&str; 5] = ["get", "post", "put", "patch", "delete"];

fn contract() -> Value {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/openapi.yaml")).expect("read openapi.yaml");
    serde_yaml::from_str(&text).expect("parse openapi.yaml")
}

fn generated() -> Value {
    serde_json::to_value(ApiDoc::openapi()).expect("serialise generated spec")
}

fn operations(spec: &Value) -> BTreeMap<String, BTreeSet<String>> {
    let mut out = BTreeMap::new();
    for (path, item) in spec["paths"].as_object().expect("paths") {
        for m in METHODS {
            if let Some(op) = item.get(m) {
                let codes = op["responses"].as_object().map(|r| r.keys().cloned().collect()).unwrap_or_default();
                out.insert(format!("{} {}", m.to_uppercase(), path), codes);
            }
        }
    }
    out
}

fn resolve<'a>(spec: &'a Value, v: &'a Value) -> &'a Value {
    match v.get("$ref").and_then(Value::as_str) {
        Some(r) => {
            let name = r.trim_start_matches("#/components/schemas/");
            resolve(spec, &spec["components"]["schemas"][name])
        }
        None => v,
    }
}

/// Required fields after resolving $ref and flattening allOf.
fn required(spec: &Value, v: &Value) -> BTreeSet<String> {
    let v = resolve(spec, v);
    let mut out: BTreeSet<String> =
        v.get("required").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    if let Some(parts) = v.get("allOf").and_then(Value::as_array) {
        for p in parts {
            out.extend(required(spec, p));
        }
    }
    out
}

/// Property names after resolving $ref and flattening allOf.
fn properties(spec: &Value, v: &Value) -> BTreeSet<String> {
    let v = resolve(spec, v);
    let mut out: BTreeSet<String> = v.get("properties").and_then(Value::as_object).map(|o| o.keys().cloned().collect()).unwrap_or_default();
    if let Some(parts) = v.get("allOf").and_then(Value::as_array) {
        for p in parts {
            out.extend(properties(spec, p));
        }
    }
    out
}

#[test]
fn paths_methods_and_status_codes_match() {
    let (c, g) = (operations(&contract()), operations(&generated()));
    assert_eq!(c.len(), 32, "contract has 32 operations");
    let ck: BTreeSet<_> = c.keys().collect();
    let gk: BTreeSet<_> = g.keys().collect();
    assert_eq!(ck, gk, "operation sets differ");
    for (op, codes) in &c {
        assert_eq!(Some(codes), g.get(op), "status codes differ for {op}");
    }
}

#[test]
fn schema_names_and_required_fields_match() {
    let (c, g) = (contract(), generated());
    let cs = c["components"]["schemas"].as_object().expect("contract schemas");
    let gs = g["components"]["schemas"].as_object().expect("generated schemas");
    let mut problems = Vec::new();
    for (name, schema) in cs {
        let Some(gen) = gs.get(name) else {
            problems.push(format!("missing schema {name}"));
            continue;
        };
        let (rc, rg) = (required(&c, schema), required(&g, gen));
        if rc != rg {
            problems.push(format!("{name}: required {rc:?} != generated {rg:?}"));
        }
        let (pc, pg) = (properties(&c, schema), properties(&g, gen));
        if pc != pg {
            problems.push(format!("{name}: properties {pc:?} != generated {pg:?}"));
        }
    }
    assert!(problems.is_empty(), "schema mismatches:\n{}", problems.join("\n"));
}

#[test]
fn request_bodies_reference_contract_schemas() {
    let (c, g) = (contract(), generated());
    for (path, item) in c["paths"].as_object().expect("paths") {
        for m in METHODS {
            let Some(op) = item.get(m) else { continue };
            let Some(cref) = op.pointer("/requestBody/content/application~1json/schema/$ref").and_then(Value::as_str) else { continue };
            let gref = g["paths"][path][m].pointer("/requestBody/content/application~1json/schema/$ref").and_then(Value::as_str);
            let name = cref.trim_start_matches("#/components/schemas/");
            let gname = gref.map(|r| r.trim_start_matches("#/components/schemas/"));
            assert!(gname.is_some(), "{m} {path}: no request body schema generated");
            let gen_schema = &g["components"]["schemas"][gname.unwrap_or_default()];
            assert_eq!(required(&c, &c["components"]["schemas"][name]), required(&g, gen_schema), "{m} {path}: request body required fields");
        }
    }
}
