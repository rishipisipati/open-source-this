//! Sorter queries: conditions joined by AND/OR (AND binds tighter), NOT per condition, an
//! optional time range (overlap) and period. Evaluation plus the plain-words description.

use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Join {
    And,
    Or,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ref {
    Code(i64),
    Label(i64),
    AnyLabel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Condition {
    pub join: Join,
    pub negate: bool,
    pub r: Ref,
}

#[derive(Debug, Clone, Default)]
pub struct Query {
    pub conditions: Vec<Condition>,
    pub from_ms: Option<i64>,
    pub to_ms: Option<i64>,
    pub period: Option<i32>,
}

/// What the evaluator needs about an instance.
#[derive(Debug, Clone)]
pub struct Item {
    pub button_id: i64,
    pub start_ms: i64,
    pub end_ms: Option<i64>,
    pub label_ids: Vec<i64>,
}

/// A match period (1, 2 halves; 3, 4 extra time).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Period {
    pub period: i32,
    pub start_ms: i64,
    pub end_ms: i64,
}

/// Names used in the description (unknown ids -> validation error).
#[derive(Debug, Default)]
pub struct Names {
    pub codes: HashMap<i64, String>,
    pub labels: HashMap<i64, String>,
}

/// Field-level validation: (field path, message).
pub fn validate(q: &Query, names: &Names) -> Vec<(String, String)> {
    let mut errs = Vec::new();
    for (i, c) in q.conditions.iter().enumerate() {
        match c.r {
            Ref::Code(id) if !names.codes.contains_key(&id) => {
                errs.push((format!("conditions[{i}].id"), format!("Code {id} is not in this session.")))
            }
            Ref::Label(id) if !names.labels.contains_key(&id) => {
                errs.push((format!("conditions[{i}].id"), format!("Label {id} is not in this session's code window.")))
            }
            _ => {}
        }
    }
    if let (Some(f), Some(t)) = (q.from_ms, q.to_ms) {
        if t <= f {
            errs.push(("to_ms".into(), "to_ms must be after from_ms.".into()));
        }
    }
    errs
}

fn overlaps(it: &Item, from: i64, to: Option<i64>) -> bool {
    let ends_after = it.end_ms.is_none_or(|e| e > from) || it.start_ms >= from;
    let starts_before = to.is_none_or(|t| it.start_ms < t);
    ends_after && starts_before
}

fn cond_true(c: &Condition, it: &Item) -> bool {
    let v = match c.r {
        Ref::Code(id) => it.button_id == id,
        Ref::Label(id) => it.label_ids.contains(&id),
        Ref::AnyLabel => !it.label_ids.is_empty(),
    };
    v != c.negate
}

/// Does the instance satisfy the boolean part (OR of AND-chains)? No conditions = all.
pub fn matches_conditions(conds: &[Condition], it: &Item) -> bool {
    if conds.is_empty() {
        return true;
    }
    let mut any = false;
    let mut chain = true;
    for (i, c) in conds.iter().enumerate() {
        if i > 0 && c.join == Join::Or {
            any |= chain;
            chain = true;
        }
        chain = chain && cond_true(c, it);
    }
    any || chain
}

/// Indices of matching items (input order kept).
pub fn evaluate(q: &Query, periods: &[Period], items: &[Item]) -> Vec<usize> {
    let windows: Option<Vec<Period>> = q.period.map(|p| {
        periods.iter().copied().filter(|x| if p >= 3 { x.period >= 3 && (p == 3 || x.period == p) } else { x.period == p }).collect()
    });
    items
        .iter()
        .enumerate()
        .filter(|(_, it)| matches_conditions(&q.conditions, it))
        .filter(|(_, it)| q.from_ms.is_none() && q.to_ms.is_none() || overlaps(it, q.from_ms.unwrap_or(0), q.to_ms))
        .filter(|(_, it)| windows.as_ref().is_none_or(|ws| ws.iter().any(|w| overlaps(it, w.start_ms, Some(w.end_ms)))))
        .map(|(i, _)| i)
        .collect()
}

/// mm:ss (minutes may exceed 59).
pub fn clock(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

fn period_words(p: i32) -> &'static str {
    match p {
        1 => "1st half",
        2 => "2nd half",
        4 => "extra time, 2nd period",
        _ => "extra time",
    }
}

/// Plain words, e.g. "Shot AND Right AND NOT Blocked, 2nd half, 10:00-20:00".
pub fn describe(q: &Query, names: &Names) -> String {
    let mut s = String::new();
    for (i, c) in q.conditions.iter().enumerate() {
        if i > 0 {
            s.push_str(if c.join == Join::Or { " OR " } else { " AND " });
        }
        let name = match c.r {
            Ref::Code(id) => names.codes.get(&id).cloned().unwrap_or_else(|| format!("code {id}")),
            Ref::Label(id) => names.labels.get(&id).cloned().unwrap_or_else(|| format!("label {id}")),
            Ref::AnyLabel => {
                s.push_str(if c.negate { "No label" } else { "Any label" });
                continue;
            }
        };
        if c.negate {
            s.push_str("NOT ");
        }
        s.push_str(&name);
    }
    if s.is_empty() {
        s.push_str("All instances");
    }
    if let Some(p) = q.period {
        s.push_str(", ");
        s.push_str(period_words(p));
    }
    match (q.from_ms, q.to_ms) {
        (Some(f), Some(t)) => s.push_str(&format!(", {}-{}", clock(f), clock(t))),
        (Some(f), None) => s.push_str(&format!(", from {}", clock(f))),
        (None, Some(t)) => s.push_str(&format!(", until {}", clock(t))),
        (None, None) => {}
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(join: Join, negate: bool, r: Ref) -> Condition {
        Condition { join, negate, r }
    }

    fn item(b: i64, s: i64, e: Option<i64>, l: &[i64]) -> Item {
        Item { button_id: b, start_ms: s, end_ms: e, label_ids: l.to_vec() }
    }

    fn names() -> Names {
        let mut n = Names::default();
        n.codes.insert(3, "Shot".into());
        n.codes.insert(4, "Corner".into());
        n.labels.insert(20, "Right".into());
        n.labels.insert(23, "Blocked".into());
        n
    }

    #[test]
    fn and_binds_tighter_than_or_and_not_works() {
        // Shot AND Right OR Corner
        let q = vec![c(Join::And, false, Ref::Code(3)), c(Join::And, false, Ref::Label(20)), c(Join::Or, false, Ref::Code(4))];
        assert!(matches_conditions(&q, &item(3, 0, None, &[20])));
        assert!(!matches_conditions(&q, &item(3, 0, None, &[])));
        assert!(matches_conditions(&q, &item(4, 0, None, &[])));
        let q = vec![c(Join::And, false, Ref::Code(3)), c(Join::And, true, Ref::Label(23))];
        assert!(matches_conditions(&q, &item(3, 0, None, &[20])));
        assert!(!matches_conditions(&q, &item(3, 0, None, &[23])));
        let q = vec![c(Join::And, true, Ref::AnyLabel)];
        assert!(matches_conditions(&q, &item(3, 0, None, &[])));
        assert!(!matches_conditions(&q, &item(3, 0, None, &[20])));
        assert!(matches_conditions(&[], &item(3, 0, None, &[])));
    }

    #[test]
    fn time_range_and_period_overlap() {
        let items = vec![item(3, 1_000, Some(5_000), &[]), item(3, 50_000, Some(55_000), &[]), item(3, 70_000, None, &[])];
        let periods = [Period { period: 1, start_ms: 0, end_ms: 45_000 }, Period { period: 2, start_ms: 46_000, end_ms: 90_000 }];
        let q = Query { from_ms: Some(4_000), to_ms: Some(52_000), ..Default::default() };
        assert_eq!(evaluate(&q, &periods, &items), vec![0, 1]);
        let q = Query { period: Some(2), ..Default::default() };
        assert_eq!(evaluate(&q, &periods, &items), vec![1, 2]);
        let q = Query { period: Some(3), ..Default::default() };
        assert!(evaluate(&q, &periods, &items).is_empty());
    }

    #[test]
    fn plain_words() {
        let q = Query {
            conditions: vec![c(Join::And, false, Ref::Code(3)), c(Join::And, false, Ref::Label(20)), c(Join::And, true, Ref::Label(23))],
            period: Some(2),
            ..Default::default()
        };
        assert_eq!(describe(&q, &names()), "Shot AND Right AND NOT Blocked, 2nd half");
        let q = Query { conditions: vec![c(Join::And, false, Ref::Code(4)), c(Join::Or, true, Ref::AnyLabel)], from_ms: Some(600_000), to_ms: Some(1_200_000), period: None };
        assert_eq!(describe(&q, &names()), "Corner OR No label, 10:00-20:00");
        assert_eq!(describe(&Query::default(), &names()), "All instances");
    }

    #[test]
    fn validation_names_fields() {
        let q = Query { conditions: vec![c(Join::And, false, Ref::Code(99))], from_ms: Some(10), to_ms: Some(5), period: None };
        let e = validate(&q, &names());
        assert_eq!(e.len(), 2);
        assert_eq!(e[0].0, "conditions[0].id");
    }
}
