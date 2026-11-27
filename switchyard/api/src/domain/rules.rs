//! Segment rules: `RuleGroup` (AND/OR, one level of nested groups) over profile attributes and
//! rolling event counts. Validation returns field paths (`rules.conditions.N.field`); evaluation can
//! record human predicate texts for the explain-trace.

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{valid_event_name, History, Profile};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Combinator {
    And,
    Or,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttrOp {
    Eq,
    Neq,
    Gt,
    Gte,
    Lt,
    Lte,
    Contains,
    In,
    Exists,
    NotExists,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CountOp {
    Gte,
    Lte,
    Eq,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Condition {
    Attribute {
        attribute: String,
        operator: AttrOp,
        #[serde(default)]
        value: Value,
    },
    EventCount {
        event: String,
        operator: CountOp,
        count: i64,
        within_days: i64,
    },
    Group {
        combinator: Combinator,
        conditions: Vec<Condition>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RuleGroup {
    pub combinator: Combinator,
    pub conditions: Vec<Condition>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Predicate {
    pub text: String,
    pub passed: bool,
}

/// Validate a group; errors are (field path, message) with `prefix` (e.g. "rules").
pub fn validate(g: &RuleGroup, prefix: &str) -> Vec<(String, String)> {
    let mut errs = Vec::new();
    validate_list(&g.conditions, prefix, true, &mut errs);
    errs
}

fn validate_list(conds: &[Condition], prefix: &str, allow_groups: bool, errs: &mut Vec<(String, String)>) {
    if conds.is_empty() || conds.len() > 20 {
        errs.push((format!("{prefix}.conditions"), "Add between 1 and 20 conditions.".into()));
    }
    for (i, c) in conds.iter().enumerate() {
        let p = format!("{prefix}.conditions.{i}");
        match c {
            Condition::Attribute { attribute, operator, value } => {
                if attribute.trim().is_empty() || attribute.len() > 64 {
                    errs.push((format!("{p}.attribute"), "Pick an attribute (max 64 characters).".into()));
                }
                let ok = match operator {
                    AttrOp::Exists | AttrOp::NotExists => value.is_null(),
                    AttrOp::In => value
                        .as_array()
                        .is_some_and(|a| !a.is_empty() && a.len() <= 100 && a.iter().all(Value::is_string)),
                    AttrOp::Contains => value.is_string(),
                    AttrOp::Gt | AttrOp::Gte | AttrOp::Lt | AttrOp::Lte => value.is_number() || value.is_string(),
                    AttrOp::Eq | AttrOp::Neq => value.is_string() || value.is_number() || value.is_boolean(),
                };
                if !ok {
                    let msg = match operator {
                        AttrOp::Exists | AttrOp::NotExists => "Value must be empty for exists / not exists.",
                        AttrOp::In => "Value must be a list of 1 to 100 strings.",
                        AttrOp::Contains => "Value must be text.",
                        AttrOp::Gt | AttrOp::Gte | AttrOp::Lt | AttrOp::Lte => "Value must be a number or a date.",
                        AttrOp::Eq | AttrOp::Neq => "Value must be text, a number or true/false.",
                    };
                    errs.push((format!("{p}.value"), msg.into()));
                }
                if value.as_str().is_some_and(|s| s.len() > 200) {
                    errs.push((format!("{p}.value"), "Value is too long (max 200 characters).".into()));
                }
            }
            Condition::EventCount { event, count, within_days, .. } => {
                if !valid_event_name(event) {
                    errs.push((format!("{p}.event"), "Pick an event.".into()));
                }
                if *count < 0 || *count > 1_000_000 {
                    errs.push((format!("{p}.count"), "Count must be 0 or more.".into()));
                }
                if !(1..=90).contains(within_days) {
                    errs.push((format!("{p}.within_days"), "Window must be 1 to 90 days.".into()));
                }
            }
            Condition::Group { conditions, .. } => {
                if allow_groups {
                    validate_list(conditions, &p, false, errs);
                } else {
                    errs.push((format!("{p}.kind"), "Groups can only be nested one level.".into()));
                }
            }
        }
    }
}

/// Largest `within_days` referenced (event lookback needed to evaluate the rules).
pub fn max_window_days(g: &RuleGroup) -> i64 {
    fn walk(c: &[Condition]) -> i64 {
        c.iter()
            .map(|c| match c {
                Condition::EventCount { within_days, .. } => *within_days,
                Condition::Group { conditions, .. } => walk(conditions),
                Condition::Attribute { .. } => 0,
            })
            .max()
            .unwrap_or(0)
    }
    walk(&g.conditions)
}

/// Event names and windows referenced (for loading only the needed events and for replay check times).
pub fn referenced_events(g: &RuleGroup, out: &mut Vec<(String, i64)>) {
    fn walk(c: &[Condition], out: &mut Vec<(String, i64)>) {
        for c in c {
            match c {
                Condition::EventCount { event, within_days, .. } => out.push((event.clone(), *within_days)),
                Condition::Group { conditions, .. } => walk(conditions, out),
                Condition::Attribute { .. } => {}
            }
        }
    }
    walk(&g.conditions, out);
}

/// Evaluate at time `at`. With `preds`, every leaf records a human text and its result.
pub fn eval(g: &RuleGroup, p: &Profile, h: &History, at: DateTime<Utc>, mut preds: Option<&mut Vec<Predicate>>) -> bool {
    eval_list(g.combinator, &g.conditions, p, h, at, &mut preds)
}

fn eval_list(
    comb: Combinator,
    conds: &[Condition],
    p: &Profile,
    h: &History,
    at: DateTime<Utc>,
    preds: &mut Option<&mut Vec<Predicate>>,
) -> bool {
    let tracing = preds.is_some();
    let mut result = comb == Combinator::And;
    for c in conds {
        let r = match c {
            Condition::Group { combinator, conditions } => eval_list(*combinator, conditions, p, h, at, preds),
            Condition::Attribute { attribute, operator, value } => {
                let actual = p.lookup(attribute);
                let r = attr_matches(actual.as_ref(), *operator, value);
                if let Some(v) = preds.as_deref_mut() {
                    v.push(Predicate { text: attr_text(attribute, *operator, value, actual.as_ref(), r), passed: r });
                }
                r
            }
            Condition::EventCount { event, operator, count, within_days } => {
                let n = h.count(event, at - Duration::days(*within_days), at);
                let r = match operator {
                    CountOp::Gte => n >= *count,
                    CountOp::Lte => n <= *count,
                    CountOp::Eq => n == *count,
                };
                if let Some(v) = preds.as_deref_mut() {
                    let sym = match operator {
                        CountOp::Gte => ">=",
                        CountOp::Lte => "<=",
                        CountOp::Eq => "=",
                    };
                    let verdict = if r { "passed" } else { "failed" };
                    v.push(Predicate {
                        text: format!("{event} in {within_days} d = {n}, needs {sym} {count}: {verdict}"),
                        passed: r,
                    });
                }
                r
            }
        };
        match comb {
            Combinator::And => {
                if !r {
                    result = false;
                    if !tracing {
                        return false;
                    }
                }
            }
            Combinator::Or => {
                if r {
                    result = true;
                    if !tracing {
                        return true;
                    }
                }
            }
        }
    }
    result
}

fn num(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

fn as_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn loose_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Bool(x), Value::String(s)) | (Value::String(s), Value::Bool(x)) => s.eq_ignore_ascii_case(&x.to_string()),
        _ => match (num(a), num(b)) {
            (Some(x), Some(y)) if a.is_number() || b.is_number() => (x - y).abs() < 1e-9,
            _ => as_text(a).eq_ignore_ascii_case(&as_text(b)),
        },
    }
}

fn ordering(a: &Value, b: &Value) -> Option<std::cmp::Ordering> {
    match (num(a), num(b)) {
        (Some(x), Some(y)) => x.partial_cmp(&y),
        _ => match (a, b) {
            (Value::String(x), Value::String(y)) => Some(x.as_str().cmp(y.as_str())),
            _ => None,
        },
    }
}

fn attr_matches(actual: Option<&Value>, op: AttrOp, want: &Value) -> bool {
    use std::cmp::Ordering::{Equal, Greater, Less};
    match op {
        AttrOp::Exists => actual.is_some(),
        AttrOp::NotExists => actual.is_none(),
        AttrOp::Neq => actual.is_none_or(|a| !loose_eq(a, want)),
        _ => {
            let Some(a) = actual else { return false };
            match op {
                AttrOp::Eq => loose_eq(a, want),
                AttrOp::Gt => ordering(a, want) == Some(Greater),
                AttrOp::Gte => matches!(ordering(a, want), Some(Greater | Equal)),
                AttrOp::Lt => ordering(a, want) == Some(Less),
                AttrOp::Lte => matches!(ordering(a, want), Some(Less | Equal)),
                AttrOp::Contains => match a {
                    Value::Array(items) => items.iter().any(|i| loose_eq(i, want)),
                    other => as_text(other).to_lowercase().contains(&as_text(want).to_lowercase()),
                },
                AttrOp::In => want.as_array().is_some_and(|list| list.iter().any(|w| loose_eq(a, w))),
                _ => false,
            }
        }
    }
}

fn attr_text(attr: &str, op: AttrOp, want: &Value, actual: Option<&Value>, passed: bool) -> String {
    let q = |v: &Value| match v {
        Value::String(s) => format!("'{s}'"),
        other => other.to_string(),
    };
    let sym = match op {
        AttrOp::Eq => "=",
        AttrOp::Neq => "!=",
        AttrOp::Gt => ">",
        AttrOp::Gte => ">=",
        AttrOp::Lt => "<",
        AttrOp::Lte => "<=",
        AttrOp::Contains => "contains",
        AttrOp::In => "in",
        AttrOp::Exists => "exists",
        AttrOp::NotExists => "does not exist",
    };
    let verdict = if passed { "passed" } else { "failed" };
    let is = actual.map_or_else(|| "not set".to_string(), |a| format!("is {}", q(a)));
    match op {
        AttrOp::Exists | AttrOp::NotExists => format!("{attr} {sym} ({is}): {verdict}"),
        AttrOp::In => {
            let list: Vec<String> = want.as_array().map(|l| l.iter().map(q).collect()).unwrap_or_default();
            format!("{attr} in [{}] ({is}): {verdict}", list.join(", "))
        }
        _ => format!("{attr} {sym} {} ({is}): {verdict}", q(want)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Ev, Names};
    use chrono::TimeZone;
    use serde_json::json;

    fn rg(v: Value) -> RuleGroup {
        serde_json::from_value(v).unwrap_or_else(|e| panic!("{e}"))
    }

    fn profile() -> Profile {
        let mut p = Profile { id: 1, external_id: "u1".into(), timezone: "UTC".into(), ..Default::default() };
        p.attributes.insert("plan".into(), json!("pro"));
        p.attributes.insert("country".into(), json!("DE"));
        p.attributes.insert("seats".into(), json!(4));
        p
    }

    #[test]
    fn evaluates_attributes_and_event_counts_with_texts() {
        let mut names = Names::default();
        let s = names.intern("session_start");
        let at = Utc.with_ymd_and_hms(2026, 11, 20, 12, 0, 0).single().unwrap_or_default();
        let evs = vec![Ev { ts: at - Duration::days(2), name: s }, Ev { ts: at - Duration::days(1), name: s }];
        let h = History::new(&evs, &names);
        let g = rg(json!({"combinator": "and", "conditions": [
            {"kind": "attribute", "attribute": "plan", "operator": "eq", "value": "pro"},
            {"kind": "event_count", "event": "session_start", "operator": "gte", "count": 3, "within_days": 7}
        ]}));
        let mut preds = Vec::new();
        assert!(!eval(&g, &profile(), &h, at, Some(&mut preds)));
        assert_eq!(preds.len(), 2, "tracing evaluates every leaf");
        assert!(preds[0].passed && preds[0].text.contains("plan = 'pro'"));
        assert!(!preds[1].passed && preds[1].text.contains("= 2, needs >= 3"));
        // Future events are not counted (replay at an earlier time).
        assert!(!eval(&g, &profile(), &h, at - Duration::days(3), None));
    }

    #[test]
    fn or_with_nested_group_and_operators() {
        let names = Names::default();
        let h = History::new(&[], &names);
        let at = Utc::now();
        let g = rg(json!({"combinator": "or", "conditions": [
            {"kind": "attribute", "attribute": "plan", "operator": "eq", "value": "free"},
            {"kind": "group", "combinator": "and", "conditions": [
                {"kind": "attribute", "attribute": "country", "operator": "in", "value": ["DE", "FR"]},
                {"kind": "attribute", "attribute": "seats", "operator": "gte", "value": 3},
                {"kind": "attribute", "attribute": "email", "operator": "not_exists", "value": null}
            ]}
        ]}));
        assert!(eval(&g, &profile(), &h, at, None));
        let mut p = profile();
        p.email = Some("a@b.co".into());
        assert!(!eval(&g, &p, &h, at, None));
        assert!(attr_matches(Some(&json!("Hello World")), AttrOp::Contains, &json!("world")));
        assert!(attr_matches(None, AttrOp::Neq, &json!("x")));
        assert!(attr_matches(Some(&json!("2026-11-02T00:00:00Z")), AttrOp::Gt, &json!("2026-11-01")));
    }

    #[test]
    fn validation_paths() {
        let g = rg(json!({"combinator": "and", "conditions": [
            {"kind": "attribute", "attribute": "", "operator": "in", "value": "x"},
            {"kind": "event_count", "event": "Bad", "operator": "eq", "count": -1, "within_days": 0},
            {"kind": "group", "combinator": "or", "conditions": [
                {"kind": "group", "combinator": "or", "conditions": []}
            ]}
        ]}));
        let errs: Vec<String> = validate(&g, "rules").into_iter().map(|e| e.0).collect();
        for want in [
            "rules.conditions.0.attribute",
            "rules.conditions.0.value",
            "rules.conditions.1.event",
            "rules.conditions.1.count",
            "rules.conditions.1.within_days",
            "rules.conditions.2.conditions.0.kind",
        ] {
            assert!(errs.iter().any(|e| e == want), "missing {want} in {errs:?}");
        }
        let empty = rg(json!({"combinator": "and", "conditions": []}));
        assert_eq!(validate(&empty, "rules")[0].0, "rules.conditions");
        assert_eq!(max_window_days(&g), 0);
    }
}
