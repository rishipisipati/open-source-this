//! Contract test: the utoipa-generated spec must match the frozen `handoff/arch/openapi.yaml` on
//! paths, methods, operationIds, response status codes and component schema property names.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde_json::Value;
use tranche_server::openapi::ApiDoc;
use utoipa::OpenApi;

fn contract() -> Value {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../handoff/arch/openapi.yaml");
    let text = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("read frozen contract at {}: {e}", p.display()));
    let y: serde_yaml::Value = serde_yaml::from_str(&text).expect("contract YAML parses");
    serde_json::to_value(y).expect("contract converts to JSON")
}

fn generated() -> Value {
    serde_json::to_value(ApiDoc::openapi()).expect("generated spec serialises")
}

const METHODS: [&str; 5] = ["get", "post", "put", "patch", "delete"];

/// (path, method) → (operationId, status codes).
fn operations(spec: &Value) -> BTreeMap<(String, String), (String, BTreeSet<String>)> {
    let mut out = BTreeMap::new();
    for (path, item) in spec["paths"].as_object().expect("paths") {
        for m in METHODS {
            if let Some(op) = item.get(m) {
                let id = op["operationId"].as_str().unwrap_or_default().to_string();
                let codes = op["responses"].as_object().map(|r| r.keys().cloned().collect()).unwrap_or_default();
                out.insert((path.clone(), m.to_string()), (id, codes));
            }
        }
    }
    out
}

fn resolve<'a>(spec: &'a Value, s: &'a Value) -> &'a Value {
    match s.get("$ref").and_then(Value::as_str) {
        Some(r) => {
            let name = r.trim_start_matches("#/components/schemas/");
            &spec["components"]["schemas"][name]
        }
        None => s,
    }
}

/// Property names of a schema, flattening `$ref`, `allOf` and object branches of `oneOf`/`anyOf`.
fn props(spec: &Value, s: &Value, depth: usize) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    if depth > 8 {
        return out;
    }
    let s = resolve(spec, s);
    if let Some(p) = s.get("properties").and_then(Value::as_object) {
        out.extend(p.keys().cloned());
    }
    for k in ["allOf", "oneOf", "anyOf"] {
        if let Some(arr) = s.get(k).and_then(Value::as_array) {
            for b in arr {
                out.extend(props(spec, b, depth + 1));
            }
        }
    }
    out
}

#[test]
fn paths_methods_operation_ids_and_status_codes_match() {
    let want = operations(&contract());
    let got = operations(&generated());
    assert_eq!(want.len(), 40, "the frozen contract has 40 operations");
    let wk: BTreeSet<_> = want.keys().cloned().collect();
    let gk: BTreeSet<_> = got.keys().cloned().collect();
    assert_eq!(wk.difference(&gk).collect::<Vec<_>>(), Vec::<&(String, String)>::new(), "operations missing from the implementation");
    assert_eq!(gk.difference(&wk).collect::<Vec<_>>(), Vec::<&(String, String)>::new(), "operations not in the contract");
    let mut problems = Vec::new();
    for (k, (id, codes)) in &want {
        let (gid, gcodes) = &got[k];
        if id != gid {
            problems.push(format!("{} {}: operationId {gid} != {id}", k.1, k.0));
        }
        if codes != gcodes {
            problems.push(format!("{} {} ({id}): status codes {gcodes:?} != {codes:?}", k.1, k.0));
        }
    }
    assert!(problems.is_empty(), "contract mismatches:\n{}", problems.join("\n"));
}

#[test]
fn component_schemas_and_property_names_match() {
    let c = contract();
    let g = generated();
    let mut problems = Vec::new();
    let mut compared = 0;
    let cs = c["components"]["schemas"].as_object().expect("contract schemas");
    let gs = g["components"]["schemas"].as_object().expect("generated schemas");
    for (name, schema) in cs {
        let Some(gschema) = gs.get(name) else {
            problems.push(format!("schema {name} missing"));
            continue;
        };
        let want = props(&c, schema, 0);
        let got = props(&g, gschema, 0);
        if !want.is_empty() {
            compared += 1;
        }
        if want != got {
            let missing: Vec<_> = want.difference(&got).collect();
            let extra: Vec<_> = got.difference(&want).collect();
            problems.push(format!("schema {name}: missing {missing:?}, extra {extra:?}"));
        }
    }
    assert!(problems.is_empty(), "schema mismatches:\n{}", problems.join("\n"));
    assert!(cs.len() >= 85, "contract lists {} schemas", cs.len());
    assert!(compared >= 60, "only {compared} object schemas were compared");
}

#[test]
fn security_scheme_and_server_match() {
    let g = generated();
    assert_eq!(g["components"]["securitySchemes"]["sessionCookie"]["in"], "cookie");
    assert_eq!(g["components"]["securitySchemes"]["sessionCookie"]["name"], "tranche_session");
    assert_eq!(g["servers"][0]["url"], "/api");
    assert_eq!(g["info"]["version"], contract()["info"]["version"]);
}
