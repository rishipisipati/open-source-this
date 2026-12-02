//! Contract test: the utoipa spec emitted from the code must match handoff/arch/openapi.yaml
//! (paths + methods, response status codes, top-level request/response property names).
//! Shared scalar components (Id, Cents, Bps, Count, Version, Timestamp and their Nullable forms)
//! normalize to primitives, as endpoints.md prescribes.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;
use utoipa::OpenApi;

const PRIMITIVES: [&str; 10] = [
    "Id",
    "Cents",
    "Bps",
    "NullableBps",
    "Count",
    "Version",
    "NullableVersion",
    "Timestamp",
    "NullableTimestamp",
    "ConditionValue",
];
const METHODS: [&str; 5] = ["get", "post", "put", "patch", "delete"];

fn resolve<'a>(doc: &'a Value, v: &'a Value) -> &'a Value {
    match v.get("$ref").and_then(Value::as_str) {
        Some(r) => {
            let path: Vec<&str> = r.trim_start_matches("#/").split('/').collect();
            path.iter().fold(doc, |acc, seg| &acc[*seg])
        }
        None => v,
    }
}

/// Property names of a schema, following $ref, allOf/oneOf/anyOf and array items.
fn props(doc: &Value, s: &Value, depth: u8) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    if depth > 6 {
        return out;
    }
    if let Some(r) = s.get("$ref").and_then(Value::as_str) {
        let name = r.rsplit('/').next().unwrap_or_default();
        if PRIMITIVES.contains(&name) {
            return out;
        }
        return props(doc, resolve(doc, s), depth + 1);
    }
    if let Some(p) = s.get("properties").and_then(Value::as_object) {
        out.extend(p.keys().cloned());
    }
    for k in ["allOf", "oneOf", "anyOf"] {
        for sub in s.get(k).and_then(Value::as_array).into_iter().flatten() {
            out.extend(props(doc, sub, depth + 1));
        }
    }
    if let Some(items) = s.get("items") {
        out.extend(props(doc, items, depth + 1).into_iter().map(|p| format!("[]{p}")));
    }
    out
}

fn body_props(doc: &Value, holder: &Value) -> Option<BTreeSet<String>> {
    let holder = resolve(doc, holder);
    let content = holder.get("content")?.as_object()?;
    let (_, media) = content.iter().next()?;
    Some(props(doc, media.get("schema")?, 0))
}

type Ops = BTreeMap<(String, String), Value>;

fn operations(doc: &Value) -> Ops {
    let mut out = BTreeMap::new();
    for (path, item) in doc["paths"].as_object().into_iter().flatten() {
        for m in METHODS {
            if let Some(op) = item.get(m) {
                out.insert((path.clone(), m.to_string()), op.clone());
            }
        }
    }
    out
}

#[test]
fn utoipa_spec_matches_frozen_contract() {
    let yaml_text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../handoff/arch/openapi.yaml"))
        .expect("handoff/arch/openapi.yaml");
    let contract: Value = serde_yaml::from_str(&yaml_text).expect("valid yaml");
    let code: Value = serde_json::to_value(seedline::http::ApiDoc::openapi()).expect("spec serializes");

    let want = operations(&contract);
    let have = operations(&code);
    let want_keys: BTreeSet<_> = want.keys().cloned().collect();
    let have_keys: BTreeSet<_> = have.keys().cloned().collect();
    assert_eq!(want_keys.len(), 30, "contract has 30 operations");
    assert_eq!(
        want_keys.symmetric_difference(&have_keys).collect::<Vec<_>>(),
        Vec::<&(String, String)>::new(),
        "paths+methods differ"
    );

    // guard against a vacuous comparison
    let replay = &have[&("/api/v1/rules/replay".to_string(), "post".to_string())];
    let req = body_props(&code, &replay["requestBody"]).unwrap_or_default();
    assert!(req.contains("flip_filter") && req.contains("rules"), "{req:?}");
    let res = body_props(&code, &replay["responses"]["200"]).unwrap_or_default();
    assert!(res.contains("flips") && res.contains("weekly"), "{res:?}");
    let detail = &have[&("/api/v1/creators/{id}".to_string(), "get".to_string())];
    let d = body_props(&code, &detail["responses"]["200"]).unwrap_or_default();
    assert!(d.contains("handle") && d.contains("timeline"), "flattened CreatorRow fields: {d:?}");
    let err = body_props(&code, &detail["responses"]["404"]).unwrap_or_default();
    assert!(err.contains("type") && err.contains("errors"), "{err:?}");

    let mut problems = Vec::new();
    for (key, w) in &want {
        let h = &have[key];
        let codes =
            |op: &Value| op["responses"].as_object().map(|r| r.keys().cloned().collect::<BTreeSet<_>>()).unwrap_or_default();
        if codes(w) != codes(h) {
            problems.push(format!("{key:?}: status codes contract={:?} code={:?}", codes(w), codes(h)));
        }
        let wr = w.get("requestBody").and_then(|b| body_props(&contract, b));
        let hr = h.get("requestBody").and_then(|b| body_props(&code, b));
        if wr != hr {
            problems.push(format!("{key:?}: request body contract={wr:?} code={hr:?}"));
        }
        for status in codes(w).intersection(&codes(h)) {
            let wp = body_props(&contract, &w["responses"][status]);
            let hp = body_props(&code, &h["responses"][status]);
            if wp != hp {
                problems.push(format!("{key:?} {status}: response contract={wp:?} code={hp:?}"));
            }
        }
    }
    assert!(problems.is_empty(), "contract drift:\n{}", problems.join("\n"));
}

#[test]
fn healthz_is_not_in_the_contract() {
    let code: Value = serde_json::to_value(seedline::http::ApiDoc::openapi()).expect("spec serializes");
    assert!(code["paths"].get("/healthz").is_none());
}
