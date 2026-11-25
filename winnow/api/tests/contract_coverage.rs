//! Contract coverage: every (method, path) operation in handoff/arch/openapi.yaml must be checked
//! by at least one integration test via `expect("METHOD", "/path/{template}", ..)` or
//! `assert_contract("METHOD", "/path/{template}", ..)`. Those calls validate the status, content
//! type and body against the YAML, so together they keep the API and the contract in sync.
//! Statically scans tests/*.rs (deterministic; no cross-binary state). Needs no database.

use std::collections::BTreeSet;

const METHODS: [&str; 5] = ["get", "post", "patch", "put", "delete"];
/// Operations intentionally not covered (keep empty; justify any entry).
const UNCOVERED_OK: &[(&str, &str)] = &[];

fn contract_ops() -> BTreeSet<(String, String)> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../handoff/arch/openapi.yaml");
    let y: serde_yaml::Value =
        serde_yaml::from_str(&std::fs::read_to_string(path).expect("read openapi.yaml"))
            .expect("yaml");
    let spec: serde_json::Value = serde_json::to_value(y).expect("json");
    let mut out = BTreeSet::new();
    for (p, item) in spec["paths"].as_object().expect("paths") {
        for m in METHODS {
            if item.get(m).is_some() {
                out.insert((m.to_uppercase(), p.clone()));
            }
        }
    }
    out
}

/// First two string literals after each `expect(` / `assert_contract(` call.
fn checked_ops(src: &str) -> BTreeSet<(String, String)> {
    let mut out = BTreeSet::new();
    for call in ["expect(", "assert_contract("] {
        for (i, _) in src.match_indices(call) {
            let rest = &src[i + call.len()..];
            let mut lits = rest.split('"');
            // lits: [before, lit1, between, lit2, ...]; the call must start with a literal.
            let (Some(pre), Some(m), Some(mid), Some(p)) =
                (lits.next(), lits.next(), lits.next(), lits.next())
            else {
                continue;
            };
            if pre.trim().is_empty() && mid.trim() == "," && p.starts_with('/') {
                out.insert((m.to_uppercase(), p.to_string()));
            }
        }
    }
    out
}

#[test]
fn every_contract_operation_is_checked_by_a_test() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests");
    let mut checked = BTreeSet::new();
    for entry in std::fs::read_dir(dir).expect("tests dir") {
        let p = entry.expect("entry").path();
        if p.extension().is_some_and(|e| e == "rs")
            && p.file_name().is_some_and(|n| n != "contract_coverage.rs")
        {
            checked.extend(checked_ops(
                &std::fs::read_to_string(&p).expect("read test file"),
            ));
        }
    }
    let want = contract_ops();
    assert!(!want.is_empty(), "contract has no operations");
    let missing: Vec<_> = want
        .iter()
        .filter(|(m, p)| {
            !checked.contains(&(m.clone(), p.clone()))
                && !UNCOVERED_OK.contains(&(m.as_str(), p.as_str()))
        })
        .collect();
    assert!(
        missing.is_empty(),
        "operations in openapi.yaml with no expect/assert_contract call in tests/*.rs: {missing:?}"
    );
    let unknown: Vec<_> = checked.difference(&want).collect();
    assert!(
        unknown.is_empty(),
        "tests check operations missing from openapi.yaml: {unknown:?}"
    );
}

#[test]
fn scanner_reads_call_literals() {
    let src = r#"expect("GET", "/api/x/{id}", &r, 200); assert_contract("post", "/api/y", &r); expect(m, p, &r, 1);"#;
    let got = checked_ops(src);
    assert!(
        got.contains(&("GET".into(), "/api/x/{id}".into()))
            && got.contains(&("POST".into(), "/api/y".into()))
    );
    assert_eq!(got.len(), 2);
}
