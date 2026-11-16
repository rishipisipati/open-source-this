//! Contract test: the utoipa-generated spec must match handoff/arch/openapi.yaml
//! (every path + method, and the property/required sets of the key schemas).

use lintel_api::ApiDoc;
use serde_json::Value;
use std::collections::BTreeSet;
use utoipa::OpenApi;

const METHODS: [&str; 5] = ["get", "post", "put", "patch", "delete"];

fn contract() -> Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../handoff/arch/openapi.yaml");
    let text = std::fs::read_to_string(path).expect("read handoff/arch/openapi.yaml");
    let yaml: serde_yaml::Value = serde_yaml::from_str(&text).expect("parse yaml");
    serde_json::to_value(yaml).expect("yaml -> json")
}

fn generated() -> Value {
    serde_json::to_value(ApiDoc::openapi()).expect("openapi json")
}

fn operations(spec: &Value) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for (path, item) in spec["paths"].as_object().expect("paths") {
        for m in METHODS {
            if item.get(m).is_some() {
                out.insert(format!("{} {path}", m.to_uppercase()));
            }
        }
    }
    out
}

#[test]
fn paths_and_methods_match_contract() {
    let want = operations(&contract());
    let got = operations(&generated());
    let missing: Vec<_> = want.difference(&got).collect();
    let extra: Vec<_> = got.difference(&want).collect();
    assert!(missing.is_empty() && extra.is_empty(), "missing: {missing:?}\nextra: {extra:?}");
    assert_eq!(want.len(), 37);
}

fn keys(v: &Value, field: &str) -> BTreeSet<String> {
    match v.get(field) {
        Some(Value::Object(m)) => m.keys().cloned().collect(),
        Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect(),
        _ => BTreeSet::new(),
    }
}

fn schema<'a>(spec: &'a Value, name: &str) -> &'a Value {
    let s = &spec["components"]["schemas"][name];
    assert!(s.is_object(), "schema {name} missing");
    s
}

/// Response schemas: same properties; everything the contract requires is always sent.
const RESPONSES: &[&str] = &[
    "Problem", "SessionUser", "LoginResponse", "RedirectResponse", "Overview", "AuditEvent", "AuditEventPage", "SigninContext",
    "UserSummary", "UserPage", "UserAccess", "GroupSummary", "GroupList", "AddMembersResponse", "App", "AppList", "Zone",
    "ZoneList", "PolicySummary", "PolicyList", "Draft", "Policy", "VersionSummary", "VersionPage", "SimulateResponse",
    "ImpactResponse", "OutcomeCounts", "Decision", "Trace", "Change", "Rule", "Condition", "Action", "Ref", "NamedRef",
    "EvalContext", "Jwks", "TokenResponse", "Userinfo", "OAuthError", "OidcDiscovery",
];

/// Request schemas: same properties; we never require more than the contract.
const REQUESTS: &[&str] = &[
    "LoginRequest", "MfaApproveRequest", "AddMembersRequest", "PolicyCreate", "DraftSave", "PublishRequest", "SimulateRequest",
    "ImpactRequest", "TokenRequest",
];

#[test]
fn key_schemas_match_contract() {
    let (c, g) = (contract(), generated());
    let mut problems = Vec::new();
    for name in RESPONSES.iter().chain(REQUESTS) {
        let (cs, gs) = (schema(&c, name), schema(&g, name));
        let (cp, gp) = (keys(cs, "properties"), keys(gs, "properties"));
        // OidcDiscovery allows additional properties: generated may add the optional ones from the example.
        let props_ok = if *name == "OidcDiscovery" { cp.is_subset(&gp) } else { cp == gp };
        if !props_ok {
            problems.push(format!("{name}: properties contract={cp:?} generated={gp:?}"));
        }
        let (cr, gr) = (keys(cs, "required"), keys(gs, "required"));
        let req_ok = if REQUESTS.contains(name) { gr.is_subset(&cr) } else { cr.is_subset(&gr) };
        if !req_ok {
            problems.push(format!("{name}: required contract={cr:?} generated={gr:?}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn enums_match_contract() {
    let (c, g) = (contract(), generated());
    for name in ["Outcome", "Platform", "Risk", "Factor", "UserStatus", "DecisionReason", "PassFail"] {
        let want: BTreeSet<String> = keys(schema(&c, name), "enum");
        let got: BTreeSet<String> = keys(schema(&g, name), "enum");
        assert_eq!(want, got, "enum {name}");
    }
}
