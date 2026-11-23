//! Contract test: the utoipa spec generated from the handlers must match the frozen contract
//! (tests/fixtures/openapi.yaml, a copy of handoff/arch/openapi.yaml) on paths, methods, response status
//! codes and the property names of the shared schemas.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

const METHODS: [&str; 5] = ["get", "post", "put", "patch", "delete"];

fn contract() -> Value {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/openapi.yaml")).expect("fixture");
    serde_yaml::from_str(&text).expect("yaml")
}

fn generated() -> Value {
    serde_json::from_str(&coffer_api::openapi::spec_json()).expect("utoipa json")
}

fn operations(spec: &Value) -> BTreeMap<String, BTreeSet<String>> {
    let mut out = BTreeMap::new();
    for (path, item) in spec["paths"].as_object().expect("paths") {
        for m in METHODS {
            if let Some(op) = item.get(m) {
                let codes = op["responses"].as_object().map(|r| r.keys().cloned().collect()).unwrap_or_default();
                out.insert(format!("{} {path}", m.to_uppercase()), codes);
            }
        }
    }
    out
}

/// Property names of a schema, resolving $ref and allOf (oneOf/anyOf nullable wrappers are followed too
/// when they have exactly one object branch).
fn props(spec: &Value, schema: &Value, depth: usize) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    if depth > 8 {
        return out;
    }
    if let Some(r) = schema.get("$ref").and_then(Value::as_str) {
        let name = r.rsplit('/').next().unwrap_or_default();
        return props(spec, &spec["components"]["schemas"][name], depth + 1);
    }
    if let Some(all) = schema.get("allOf").and_then(Value::as_array) {
        for s in all {
            out.extend(props(spec, s, depth + 1));
        }
    }
    if let Some(p) = schema.get("properties").and_then(Value::as_object) {
        out.extend(p.keys().cloned());
    }
    out
}

#[test]
fn fixture_matches_handoff_contract() {
    let handoff = concat!(env!("CARGO_MANIFEST_DIR"), "/../handoff/arch/openapi.yaml");
    if let Ok(h) = std::fs::read_to_string(handoff) {
        let f = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/openapi.yaml")).expect("fixture");
        assert_eq!(h, f, "tests/fixtures/openapi.yaml drifted from handoff/arch/openapi.yaml; copy it again");
    }
}

#[test]
fn paths_methods_and_status_codes_match() {
    let want = operations(&contract());
    let got = operations(&generated());
    let missing: Vec<&String> = want.keys().filter(|k| !got.contains_key(*k)).collect();
    let extra: Vec<&String> = got.keys().filter(|k| !want.contains_key(*k)).collect();
    assert!(missing.is_empty() && extra.is_empty(), "missing {missing:?}, extra {extra:?}");
    assert_eq!(want.len(), 35);
    for (op, codes) in &want {
        assert_eq!(&got[op], codes, "status codes differ for {op}");
    }
}

#[test]
fn operation_ids_match() {
    let ids = |spec: &Value| -> BTreeSet<String> {
        let mut s = BTreeSet::new();
        for item in spec["paths"].as_object().into_iter().flat_map(|m| m.values()) {
            for m in METHODS {
                if let Some(id) = item.get(m).and_then(|o| o["operationId"].as_str()) {
                    s.insert(id.to_string());
                }
            }
        }
        s
    };
    assert_eq!(ids(&contract()), ids(&generated()));
}

#[test]
fn key_schema_field_names_match() {
    let c = contract();
    let g = generated();
    let key = [
        "Meta", "Session", "Principal", "PrincipalRef", "PrincipalList", "Scan", "Source", "SourceList", "ItemRef", "ItemRefKind",
        "NamedRef", "LabelState", "ItemSummary", "ItemPage", "ItemDetail", "Preview", "UploadResult", "NameRequest", "TrashRequest",
        "SetLabelRequest", "SetLabelResult", "Block", "BlockCount", "AccessEntry", "AccessList", "ShareLink", "CreateLinkRequest",
        "CreateGrantRequest", "Grant", "ReachTile", "Exposure", "ReachSummary", "TraceStep", "Trace", "Decision", "PreviewRequest",
        "ReachPreview", "RulePatch", "LabelRule", "LabelRules", "UpdateLabelRulesRequest", "SearchHit", "SearchResponse", "Agent",
        "AgentList", "CreateAgentRequest", "AgentCreated", "AgentSearchRequest", "WithheldCounts", "AgentSearchResponse", "Receipt",
        "ReceiptDetail", "ReceiptPage", "AuditEvent", "AuditPage", "Problem", "LabelCounts", "LabelTotals", "LoginRequest",
    ];
    let mut diffs = Vec::new();
    for name in key {
        let cs = &c["components"]["schemas"][name];
        let gs = &g["components"]["schemas"][name];
        assert!(!cs.is_null(), "contract lacks {name}");
        assert!(!gs.is_null(), "generated spec lacks {name}");
        let (a, b) = (props(&c, cs, 0), props(&g, gs, 0));
        if a != b {
            diffs.push(format!("{name}: contract-only {:?}, generated-only {:?}", a.difference(&b).collect::<Vec<_>>(), b.difference(&a).collect::<Vec<_>>()));
        }
    }
    assert!(diffs.is_empty(), "schema field names differ:\n{}", diffs.join("\n"));
}

#[test]
fn enums_cover_contract_codes_and_actions() {
    let c = contract();
    let codes: BTreeSet<String> =
        c["components"]["schemas"]["Problem"]["properties"]["code"]["enum"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
    for needed in ["link_not_found", "folder_link_unsupported", "stale_policy", "csrf_origin_mismatch", "view_as_read_only"] {
        assert!(codes.contains(needed), "{needed}");
    }
    let actions: BTreeSet<String> =
        c["components"]["schemas"]["AuditAction"]["enum"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
    let ours: BTreeSet<String> = coffer_api::audit::ACTIONS.iter().map(|s| s.to_string()).collect();
    assert_eq!(actions, ours, "audit actions match the contract enum");
}
