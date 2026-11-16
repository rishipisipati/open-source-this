//! Rule grammar validation (ADR §4). Errors are keyed by field path for problem+json `errors`.

use crate::model::*;
use std::collections::{BTreeMap, HashSet};
use uuid::Uuid;

pub const MAX_RULES: usize = 50;
pub const MAX_CONDITIONS: usize = 6;
pub const MAX_VALUES: usize = 250;

/// Ids that conditions may reference.
#[derive(Debug, Default, Clone)]
pub struct Known {
    pub groups: HashSet<Uuid>,
    pub apps: HashSet<Uuid>,
    pub zones: HashSet<Uuid>,
}

pub type Errors = BTreeMap<String, String>;

pub fn validate_action(a: &Action) -> Result<(), String> {
    if a.kind != ActionType::Mfa {
        return Ok(());
    }
    if a.factor.is_none() {
        return Err("Choose a factor for the MFA action.".into());
    }
    match (a.frequency, a.hours) {
        (None, _) => Err("Choose how often MFA is required.".into()),
        (Some(Frequency::Hours), Some(h)) if (1..=720).contains(&h) => Ok(()),
        (Some(Frequency::Hours), _) => Err("Hours must be between 1 and 720.".into()),
        (Some(Frequency::EverySignin), None) => Ok(()),
        (Some(Frequency::EverySignin), Some(_)) => Err("Hours are only allowed with the `hours` frequency.".into()),
    }
}

fn is_country(s: &str) -> bool {
    s.len() == 2 && s.bytes().all(|b| b.is_ascii_uppercase())
}

fn check_condition(c: &Condition, known: &Known) -> Result<(), String> {
    let pair_ok = matches!(
        (c.field, c.op),
        (Field::Group, Op::AnyOf)
            | (Field::App, Op::AnyOf)
            | (Field::Zone, Op::In | Op::NotIn)
            | (Field::Country, Op::In | Op::NotIn)
            | (Field::Platform, Op::In)
            | (Field::Risk, Op::Gte)
    );
    if !pair_ok {
        return Err("This operator can't be used with this field.".into());
    }
    if c.values.is_empty() {
        return Err("Pick at least one value.".into());
    }
    if c.values.len() > MAX_VALUES {
        return Err(format!("At most {MAX_VALUES} values."));
    }
    let mut seen = HashSet::new();
    for v in &c.values {
        if v.len() > 64 {
            return Err("Values are at most 64 characters.".into());
        }
        if !seen.insert(v.as_str()) {
            return Err(format!("Duplicate value {v}."));
        }
    }
    let id_check = |set: &HashSet<Uuid>, what: &str| -> Result<(), String> {
        for v in &c.values {
            match Uuid::parse_str(v) {
                Ok(id) if set.contains(&id) => {}
                _ => return Err(format!("Unknown {what} {v}.")),
            }
        }
        Ok(())
    };
    match c.field {
        Field::Group => id_check(&known.groups, "group"),
        Field::App => id_check(&known.apps, "app"),
        Field::Zone => id_check(&known.zones, "zone"),
        Field::Country => match c.values.iter().find(|v| !is_country(v)) {
            Some(v) => Err(format!("{v} is not an ISO 3166 alpha-2 country code.")),
            None => Ok(()),
        },
        Field::Platform => match c.values.iter().find(|v| Platform::parse(v).is_none()) {
            Some(v) => Err(format!("Unknown platform {v}.")),
            None => Ok(()),
        },
        Field::Risk => {
            if c.values.len() != 1 || Risk::parse(&c.values[0]).is_none() {
                Err("Risk takes exactly one of low, medium, high.".into())
            } else {
                Ok(())
            }
        }
    }
}

/// Validates a whole rule set; returns every problem found.
pub fn validate(set: &RuleSet, known: &Known) -> Result<(), Errors> {
    let mut errs = Errors::new();
    if set.rules.len() > MAX_RULES {
        errs.insert("rules".into(), format!("A policy can have at most {MAX_RULES} rules."));
    }
    let mut ids = HashSet::new();
    for (i, r) in set.rules.iter().enumerate() {
        if !ids.insert(r.id) {
            errs.insert(format!("rules.{i}.id"), "Duplicate rule id.".into());
        }
        let name = r.name.trim();
        if name.is_empty() || name.chars().count() > 80 {
            errs.insert(format!("rules.{i}.name"), "Name must be 1-80 characters.".into());
        }
        if r.conditions.len() > MAX_CONDITIONS {
            errs.insert(format!("rules.{i}.conditions"), format!("At most {MAX_CONDITIONS} conditions per rule."));
        }
        let mut fields = HashSet::new();
        for (j, c) in r.conditions.iter().enumerate() {
            let key = format!("rules.{i}.conditions.{j}");
            if !fields.insert(c.field) {
                errs.insert(key, "Each field can appear only once per rule.".into());
                continue;
            }
            if let Err(m) = check_condition(c, known) {
                errs.insert(key, m);
            }
        }
        if let Err(m) = validate_action(&r.action) {
            errs.insert(format!("rules.{i}.action"), m);
        }
    }
    if let Err(m) = validate_action(&set.default_action) {
        errs.insert("default_action".into(), m);
    }
    if errs.is_empty() {
        Ok(())
    } else {
        Err(errs)
    }
}
