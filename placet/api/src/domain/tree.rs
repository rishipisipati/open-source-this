//! Criteria tree validation. Errors are keyed by JSON path from the request body, e.g.
//! `tree.children[1].matcher.min`, so the editor can show them inline.

use std::collections::{BTreeMap, BTreeSet};

use super::types::*;

pub const MAX_CHILDREN: usize = 20;
pub const MAX_DEPTH: usize = 5;
pub const MAX_NODES: usize = 120;

pub type Errors = BTreeMap<String, Vec<String>>;

pub fn valid_key(k: &str) -> bool {
    let b = k.as_bytes();
    !b.is_empty()
        && b.len() <= 40
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

fn valid_code_prefix(p: &str) -> bool {
    (1..=8).contains(&p.len()) && p.bytes().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'.')
}

struct V {
    errors: Errors,
    keys: BTreeSet<String>,
    nodes: usize,
}

impl V {
    fn add(&mut self, path: impl Into<String>, msg: impl Into<String>) {
        self.errors.entry(path.into()).or_default().push(msg.into());
    }

    fn key(&mut self, path: &str, key: &str) {
        if !valid_key(key) {
            self.add(format!("{path}.key"), "Use 1-40 lowercase letters, digits or hyphens.");
        } else if !self.keys.insert(key.to_string()) {
            self.add(format!("{path}.key"), format!("The key \"{key}\" is used more than once."));
        }
    }

    fn group(&mut self, path: &str, g: &Group, depth: usize) {
        self.nodes += 1;
        self.key(path, &g.key);
        if depth > MAX_DEPTH {
            self.add(path, format!("Nest groups at most {MAX_DEPTH} levels deep."));
            return;
        }
        if g.children.is_empty() {
            self.add(format!("{path}.children"), "Add at least one criterion.");
        }
        if g.children.len() > MAX_CHILDREN {
            self.add(format!("{path}.children"), format!("Use at most {MAX_CHILDREN} items in a group."));
        }
        match (g.rule, g.n) {
            (GroupRule::AtLeast, None) => self.add(format!("{path}.n"), "Enter how many must be met."),
            (GroupRule::AtLeast, Some(n)) if n < 1 || n as usize > g.children.len() => {
                self.add(format!("{path}.n"), format!("Enter a number from 1 to {}.", g.children.len().max(1)))
            }
            (GroupRule::AllOf | GroupRule::AnyOf, Some(_)) => {
                self.add(format!("{path}.n"), "Leave empty unless the rule is \"at least\".")
            }
            _ => {}
        }
        for (i, c) in g.children.iter().enumerate() {
            let p = format!("{path}.children[{i}]");
            match c {
                Node::Group(sub) => self.group(&p, sub, depth + 1),
                Node::Criterion(cr) => self.criterion(&p, cr),
            }
        }
    }

    fn phrases(&mut self, path: &str, list: &[String], what: &str) {
        if list.is_empty() {
            self.add(path, format!("Add at least one {what}."));
        }
        if list.len() > 20 {
            self.add(path, format!("Use at most 20 {what}s."));
        }
        for (i, p) in list.iter().enumerate() {
            let t = p.trim();
            if t.is_empty() || !t.chars().any(char::is_alphanumeric) {
                self.add(format!("{path}[{i}]"), format!("Enter a {what}."));
            } else if t.chars().count() > 80 {
                self.add(format!("{path}[{i}]"), "Use at most 80 characters.");
            }
        }
    }

    fn criterion(&mut self, path: &str, c: &Criterion) {
        self.nodes += 1;
        self.key(path, &c.key);
        let len = c.text.trim().chars().count();
        if len == 0 {
            self.add(format!("{path}.text"), "Enter the criterion text.");
        } else if c.text.chars().count() > 200 {
            self.add(format!("{path}.text"), "Use at most 200 characters.");
        }
        let m = format!("{path}.matcher");
        match &c.matcher {
            Matcher::Phrase { phrases, .. } => self.phrases(&format!("{m}.phrases"), phrases, "phrase"),
            Matcher::Number { labels, value, unit, .. } => {
                self.phrases(&format!("{m}.labels"), labels, "label");
                let scaled = value * 1000.0;
                if !value.is_finite() || value.abs() >= 1e9 {
                    self.add(format!("{m}.value"), "Enter a number.");
                } else if (scaled - scaled.round()).abs() > 1e-6 {
                    self.add(format!("{m}.value"), "Use at most 3 decimal places.");
                }
                if let Some(u) = unit {
                    if u.trim().is_empty() {
                        self.add(format!("{m}.unit"), "Enter a unit or leave it empty.");
                    } else if u.chars().count() > 20 {
                        self.add(format!("{m}.unit"), "Use at most 20 characters.");
                    }
                }
            }
            Matcher::Duration { phrases, min, unit } => {
                self.phrases(&format!("{m}.phrases"), phrases, "phrase");
                if !(1..=520).contains(min) {
                    let w = match unit {
                        DurationUnit::Weeks => "weeks",
                        DurationUnit::Months => "months",
                    };
                    self.add(format!("{m}.min"), format!("Enter a number of {w} from 1 to 520."));
                }
            }
            Matcher::Recency { phrases, within_months } => {
                self.phrases(&format!("{m}.phrases"), phrases, "phrase");
                if !(1..=120).contains(within_months) {
                    self.add(format!("{m}.within_months"), "Enter a number of months from 1 to 120.");
                }
            }
            Matcher::Code { prefixes, .. } => {
                if prefixes.is_empty() || prefixes.len() > 20 {
                    self.add(format!("{m}.prefixes"), "Add 1 to 20 code prefixes.");
                }
                for (i, p) in prefixes.iter().enumerate() {
                    if !valid_code_prefix(p) {
                        self.add(format!("{m}.prefixes[{i}]"), "Use 1-8 uppercase letters, digits or dots.");
                    }
                }
            }
        }
    }
}

/// Validate a tree; `root_path` is the body field holding it (usually `tree`).
pub fn validate(tree: &Group, root_path: &str) -> Result<(), Errors> {
    let mut v = V { errors: BTreeMap::new(), keys: BTreeSet::new(), nodes: 0 };
    v.group(root_path, tree, 1);
    if v.nodes > MAX_NODES {
        v.add(root_path, format!("Use at most {MAX_NODES} groups and criteria."));
    }
    if v.errors.is_empty() {
        Ok(())
    } else {
        Err(v.errors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn parse(v: serde_json::Value) -> Group {
        serde_json::from_value::<Tree>(v).expect("tree").0
    }

    #[test]
    fn reports_paths() {
        let g = parse(json!({"type": "group", "key": "root", "rule": "at_least", "n": 3, "children": [
            {"type": "criterion", "key": "a", "text": "A", "matcher": {"kind": "duration", "phrases": ["pt"], "min": 0, "unit": "weeks"}},
            {"type": "group", "key": "a", "rule": "any_of", "n": 1, "children": [
                {"type": "criterion", "key": "Bad Key", "text": " ", "matcher": {"kind": "number", "labels": [""], "comparator": "gte", "value": 1.2345, "unit": null}},
                {"type": "criterion", "key": "c", "text": "C", "matcher": {"kind": "code", "system": "icd10", "prefixes": ["m54"]}}
            ]}
        ]}));
        let e = validate(&g, "tree").unwrap_err();
        let keys: Vec<&str> = e.keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            vec![
                "tree.children[0].matcher.min",
                "tree.children[1].children[0].key",
                "tree.children[1].children[0].matcher.labels[0]",
                "tree.children[1].children[0].matcher.value",
                "tree.children[1].children[0].text",
                "tree.children[1].children[1].matcher.prefixes[0]",
                "tree.children[1].key",
                "tree.children[1].n",
                "tree.n",
            ]
        );
        assert_eq!(e["tree.children[0].matcher.min"], vec!["Enter a number of weeks from 1 to 520."]);
    }

    #[test]
    fn accepts_a_good_tree_and_round_trips_json() {
        let v = json!({"type": "group", "key": "root", "rule": "at_least", "n": 1, "children": [
            {"type": "criterion", "key": "bmi", "text": "BMI 40 or more", "matcher": {"kind": "number", "labels": ["BMI"], "comparator": "gte", "value": 40.5, "unit": null}}
        ]});
        let g = parse(v.clone());
        assert!(validate(&g, "tree").is_ok());
        assert_eq!(serde_json::to_value(Tree(g)).expect("json"), v);
    }

    #[test]
    fn criterion_root_is_rejected_by_the_parser() {
        let r = serde_json::from_value::<Tree>(json!({"type": "criterion", "key": "x", "text": "x", "matcher": {"kind": "code", "system": "cpt", "prefixes": ["1"]}}));
        assert!(r.is_err());
    }
}
