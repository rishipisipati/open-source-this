//! Rules engine: ordered rules, first match wins, AND-ed conditions, fallthrough send_to_review.
//! Pure: no I/O. Every verdict carries a per-condition trace with the snapshot's actual values.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

pub const MAX_RULES: usize = 20;
pub const MAX_CONDITIONS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RuleAction {
    AutoApprove,
    AutoReject,
    SendToReview,
}

impl RuleAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AutoApprove => "auto_approve",
            Self::AutoReject => "auto_reject",
            Self::SendToReview => "send_to_review",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "auto_approve" => Some(Self::AutoApprove),
            "auto_reject" => Some(Self::AutoReject),
            "send_to_review" => Some(Self::SendToReview),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConditionField {
    Followers,
    AvgViews,
    #[serde(rename = "gmv_30d_cents")]
    Gmv30dCents,
    PostingRateBps,
    OpenSamples,
    CategoryMatch,
    EstRoiBps,
    ProductPriceCents,
    ProductStock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConditionOp {
    Gte,
    Lte,
    Eq,
}

/// Integer for numeric fields, boolean for `category_match`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(untagged)]
pub enum ConditionValue {
    Bool(bool),
    Int(i64),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Condition {
    pub field: ConditionField,
    pub op: ConditionOp,
    pub value: ConditionValue,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Rule {
    pub id: String,
    pub name: String,
    pub action: RuleAction,
    pub conditions: Vec<Condition>,
}

/// Creator/product facts frozen at request time. Rules read only these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Snapshot {
    pub followers: i64,
    pub avg_views: i64,
    pub gmv_30d_cents: i64,
    pub posting_rate_bps: Option<i32>,
    pub open_samples: i32,
    pub category_match: bool,
    pub est_roi_bps: Option<i32>,
    pub product_price_cents: i64,
    pub product_stock: i32,
}

impl Snapshot {
    pub fn actual(&self, field: ConditionField) -> Option<ConditionValue> {
        use ConditionField as F;
        match field {
            F::Followers => Some(ConditionValue::Int(self.followers)),
            F::AvgViews => Some(ConditionValue::Int(self.avg_views)),
            F::Gmv30dCents => Some(ConditionValue::Int(self.gmv_30d_cents)),
            F::PostingRateBps => self.posting_rate_bps.map(|v| ConditionValue::Int(i64::from(v))),
            F::OpenSamples => Some(ConditionValue::Int(i64::from(self.open_samples))),
            F::CategoryMatch => Some(ConditionValue::Bool(self.category_match)),
            F::EstRoiBps => self.est_roi_bps.map(|v| ConditionValue::Int(i64::from(v))),
            F::ProductPriceCents => Some(ConditionValue::Int(self.product_price_cents)),
            F::ProductStock => Some(ConditionValue::Int(i64::from(self.product_stock))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ConditionResult {
    pub field: ConditionField,
    pub op: ConditionOp,
    pub expected: ConditionValue,
    pub actual: Option<ConditionValue>,
    pub passed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed_by_draft: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Verdict {
    pub action: RuleAction,
    pub rule_set_version: Option<i32>,
    pub matched_rule_id: Option<String>,
    pub matched_rule_name: Option<String>,
    pub conditions: Vec<ConditionResult>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RuleTraceStatus {
    Matched,
    NotMatched,
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct RuleTrace {
    pub rule_id: String,
    pub name: String,
    pub action: RuleAction,
    pub status: RuleTraceStatus,
    pub conditions: Vec<ConditionResult>,
}

/// One validation failure with a JSON pointer relative to the rule list (e.g. `/0/conditions/1/value`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleError {
    pub pointer: String,
    pub message: String,
}

pub fn check_condition(cond: &Condition, snap: &Snapshot) -> ConditionResult {
    let actual = snap.actual(cond.field);
    let passed = match (actual, cond.value) {
        (Some(ConditionValue::Int(a)), ConditionValue::Int(e)) => match cond.op {
            ConditionOp::Gte => a >= e,
            ConditionOp::Lte => a <= e,
            ConditionOp::Eq => a == e,
        },
        (Some(ConditionValue::Bool(a)), ConditionValue::Bool(e)) => cond.op == ConditionOp::Eq && a == e,
        // null actual never passes; mismatched types never pass (validation rejects them anyway)
        _ => false,
    };
    ConditionResult { field: cond.field, op: cond.op, expected: cond.value, actual, passed, changed_by_draft: None }
}

/// Result of evaluating a rule list: index of the matched rule (None = fallthrough) and the verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evaluation {
    pub matched: Option<usize>,
    pub verdict: Verdict,
}

/// First match wins; conditions AND-ed; a rule with zero conditions matches everything.
pub fn evaluate(rules: &[Rule], snap: &Snapshot, version: Option<i32>) -> Evaluation {
    for (i, rule) in rules.iter().enumerate() {
        let results: Vec<ConditionResult> = rule.conditions.iter().map(|c| check_condition(c, snap)).collect();
        if results.iter().all(|r| r.passed) {
            return Evaluation {
                matched: Some(i),
                verdict: Verdict {
                    action: rule.action,
                    rule_set_version: version,
                    matched_rule_id: Some(rule.id.clone()),
                    matched_rule_name: Some(rule.name.clone()),
                    conditions: results,
                },
            };
        }
    }
    Evaluation {
        matched: None,
        verdict: Verdict {
            action: RuleAction::SendToReview,
            rule_set_version: version,
            matched_rule_id: None,
            matched_rule_name: None,
            conditions: Vec::new(),
        },
    }
}

/// Lightweight variant for replay hot loops: only the index of the first matching rule.
pub fn first_match(rules: &[Rule], snap: &Snapshot) -> Option<usize> {
    rules.iter().position(|r| r.conditions.iter().all(|c| check_condition(c, snap).passed))
}

pub fn action_of(rules: &[Rule], matched: Option<usize>) -> RuleAction {
    matched.and_then(|i| rules.get(i)).map_or(RuleAction::SendToReview, |r| r.action)
}

/// Full trace: every rule in order; rules after the first match are `skipped`
/// (their conditions are listed with actual values for context but did not decide anything).
pub fn explain(rules: &[Rule], snap: &Snapshot) -> (Option<usize>, Vec<RuleTrace>) {
    let mut matched = None;
    let mut out = Vec::with_capacity(rules.len());
    for (i, rule) in rules.iter().enumerate() {
        let conditions: Vec<ConditionResult> = rule.conditions.iter().map(|c| check_condition(c, snap)).collect();
        let status = if matched.is_some() {
            RuleTraceStatus::Skipped
        } else if conditions.iter().all(|r| r.passed) {
            matched = Some(i);
            RuleTraceStatus::Matched
        } else {
            RuleTraceStatus::NotMatched
        };
        out.push(RuleTrace { rule_id: rule.id.clone(), name: rule.name.clone(), action: rule.action, status, conditions });
    }
    (matched, out)
}

/// Marks conditions of `verdict` that are new or edited relative to the live rule with the same id.
pub fn mark_changed(verdict: &mut Verdict, live: &[Rule]) {
    let live_rule = verdict.matched_rule_id.as_deref().and_then(|id| live.iter().find(|r| r.id == id));
    for c in &mut verdict.conditions {
        let unchanged = live_rule
            .is_some_and(|r| r.conditions.iter().any(|lc| lc.field == c.field && lc.op == c.op && lc.value == c.expected));
        c.changed_by_draft = Some(!unchanged);
    }
}

fn valid_rule_id(id: &str) -> bool {
    (1..=32).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

/// Validates a rule list against the DSL limits. Pointers are relative to the list.
pub fn validate(rules: &[Rule]) -> Result<(), Vec<RuleError>> {
    let mut errs = Vec::new();
    if rules.len() > MAX_RULES {
        errs.push(RuleError { pointer: String::new(), message: format!("At most {MAX_RULES} rules are allowed.") });
    }
    for (i, rule) in rules.iter().enumerate() {
        if !valid_rule_id(&rule.id) {
            errs.push(RuleError { pointer: format!("/{i}/id"), message: "Rule id must match ^[a-z0-9_-]{1,32}$.".into() });
        } else if rules[..i].iter().any(|r| r.id == rule.id) {
            errs.push(RuleError { pointer: format!("/{i}/id"), message: format!("Duplicate rule id {}.", rule.id) });
        }
        let name_len = rule.name.chars().count();
        if name_len == 0 || name_len > 80 || rule.name.trim().is_empty() {
            errs.push(RuleError { pointer: format!("/{i}/name"), message: "Name must be 1-80 characters.".into() });
        }
        if rule.conditions.len() > MAX_CONDITIONS {
            errs.push(RuleError {
                pointer: format!("/{i}/conditions"),
                message: format!("At most {MAX_CONDITIONS} conditions per rule."),
            });
        }
        for (j, c) in rule.conditions.iter().enumerate() {
            let is_bool_field = c.field == ConditionField::CategoryMatch;
            match (is_bool_field, c.value) {
                (true, ConditionValue::Bool(_)) => {
                    if c.op != ConditionOp::Eq {
                        errs.push(RuleError {
                            pointer: format!("/{i}/conditions/{j}/op"),
                            message: "category_match only supports eq.".into(),
                        });
                    }
                }
                (true, ConditionValue::Int(_)) => errs.push(RuleError {
                    pointer: format!("/{i}/conditions/{j}/value"),
                    message: "category_match needs a boolean value.".into(),
                }),
                (false, ConditionValue::Bool(_)) => errs.push(RuleError {
                    pointer: format!("/{i}/conditions/{j}/value"),
                    message: "This field needs an integer value.".into(),
                }),
                (false, ConditionValue::Int(v)) => {
                    if v < 0 {
                        errs.push(RuleError {
                            pointer: format!("/{i}/conditions/{j}/value"),
                            message: "Value must be zero or positive.".into(),
                        });
                    }
                }
            }
        }
    }
    if errs.is_empty() {
        Ok(())
    } else {
        Err(errs)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn snap() -> Snapshot {
        Snapshot {
            followers: 22_400,
            avg_views: 18_100,
            gmv_30d_cents: 412_000,
            posting_rate_bps: Some(7_500),
            open_samples: 1,
            category_match: true,
            est_roi_bps: None,
            product_price_cents: 3_400,
            product_stock: 120,
        }
    }

    pub fn cond(field: ConditionField, op: ConditionOp, v: i64) -> Condition {
        Condition { field, op, value: ConditionValue::Int(v) }
    }

    pub fn rule(id: &str, action: RuleAction, conditions: Vec<Condition>) -> Rule {
        Rule { id: id.into(), name: format!("Rule {id}"), action, conditions }
    }

    use ConditionField as F;
    use ConditionOp as O;

    #[test]
    fn ops_compare_inclusively() {
        let s = snap();
        assert!(check_condition(&cond(F::Followers, O::Gte, 22_400), &s).passed);
        assert!(!check_condition(&cond(F::Followers, O::Gte, 22_401), &s).passed);
        assert!(check_condition(&cond(F::Followers, O::Lte, 22_400), &s).passed);
        assert!(!check_condition(&cond(F::Followers, O::Lte, 22_399), &s).passed);
        assert!(check_condition(&cond(F::OpenSamples, O::Eq, 1), &s).passed);
        assert!(!check_condition(&cond(F::OpenSamples, O::Eq, 2), &s).passed);
    }

    #[test]
    fn null_actual_never_passes() {
        let s = snap();
        for op in [O::Gte, O::Lte, O::Eq] {
            let r = check_condition(&cond(F::EstRoiBps, op, 0), &s);
            assert!(!r.passed, "{op:?}");
            assert_eq!(r.actual, None);
        }
        let mut s2 = s;
        s2.posting_rate_bps = None;
        assert!(!check_condition(&cond(F::PostingRateBps, O::Lte, 10_000), &s2).passed);
    }

    #[test]
    fn category_match_bool_eq() {
        let s = snap();
        let c = Condition { field: F::CategoryMatch, op: O::Eq, value: ConditionValue::Bool(true) };
        assert!(check_condition(&c, &s).passed);
        let c2 = Condition { field: F::CategoryMatch, op: O::Eq, value: ConditionValue::Bool(false) };
        assert!(!check_condition(&c2, &s).passed);
        let c3 = Condition { field: F::CategoryMatch, op: O::Gte, value: ConditionValue::Bool(true) };
        assert!(!check_condition(&c3, &s).passed);
    }

    #[test]
    fn first_match_wins() {
        let rules = vec![
            rule("a", RuleAction::AutoReject, vec![cond(F::Followers, O::Lte, 1_000)]),
            rule("b", RuleAction::AutoApprove, vec![cond(F::Followers, O::Gte, 10_000)]),
            rule("c", RuleAction::AutoReject, vec![cond(F::Followers, O::Gte, 5_000)]),
        ];
        let e = evaluate(&rules, &snap(), Some(7));
        assert_eq!(e.matched, Some(1));
        assert_eq!(e.verdict.action, RuleAction::AutoApprove);
        assert_eq!(e.verdict.matched_rule_id.as_deref(), Some("b"));
        assert_eq!(e.verdict.rule_set_version, Some(7));
        assert_eq!(e.verdict.conditions.len(), 1);
        assert_eq!(e.verdict.conditions[0].actual, Some(ConditionValue::Int(22_400)));
        assert_eq!(first_match(&rules, &snap()), Some(1));
    }

    #[test]
    fn conditions_are_anded() {
        let rules =
            vec![rule("a", RuleAction::AutoApprove, vec![cond(F::Followers, O::Gte, 10_000), cond(F::OpenSamples, O::Eq, 0)])];
        assert_eq!(evaluate(&rules, &snap(), None).matched, None);
    }

    #[test]
    fn fallthrough_is_send_to_review() {
        let rules = vec![rule("a", RuleAction::AutoReject, vec![cond(F::Followers, O::Lte, 1)])];
        let e = evaluate(&rules, &snap(), Some(2));
        assert_eq!(e.matched, None);
        assert_eq!(e.verdict.action, RuleAction::SendToReview);
        assert_eq!(e.verdict.matched_rule_id, None);
        assert!(e.verdict.conditions.is_empty());
        assert_eq!(evaluate(&[], &snap(), None).verdict.action, RuleAction::SendToReview);
    }

    #[test]
    fn empty_conditions_match_everything() {
        let rules = vec![rule("all", RuleAction::AutoReject, vec![])];
        assert_eq!(evaluate(&rules, &snap(), None).matched, Some(0));
    }

    #[test]
    fn explain_marks_skipped_after_match() {
        let rules = vec![
            rule("a", RuleAction::AutoReject, vec![cond(F::Followers, O::Lte, 1_000)]),
            rule("b", RuleAction::AutoApprove, vec![cond(F::Gmv30dCents, O::Gte, 100_000)]),
            rule("c", RuleAction::AutoReject, vec![]),
        ];
        let (m, trace) = explain(&rules, &snap());
        assert_eq!(m, Some(1));
        let st: Vec<_> = trace.iter().map(|t| t.status).collect();
        assert_eq!(st, vec![RuleTraceStatus::NotMatched, RuleTraceStatus::Matched, RuleTraceStatus::Skipped]);
        assert!(!trace[0].conditions[0].passed);
    }

    #[test]
    fn changed_by_draft_diff() {
        let live = vec![rule("p", RuleAction::AutoApprove, vec![cond(F::Gmv30dCents, O::Gte, 100_000)])];
        let draft = vec![rule(
            "p",
            RuleAction::AutoApprove,
            vec![cond(F::Gmv30dCents, O::Gte, 100_000), cond(F::Followers, O::Gte, 20_000)],
        )];
        let mut v = evaluate(&draft, &snap(), None).verdict;
        mark_changed(&mut v, &live);
        assert_eq!(v.conditions[0].changed_by_draft, Some(false));
        assert_eq!(v.conditions[1].changed_by_draft, Some(true));
        let mut v2 = evaluate(&draft, &snap(), None).verdict;
        mark_changed(&mut v2, &[]);
        assert!(v2.conditions.iter().all(|c| c.changed_by_draft == Some(true)));
    }

    #[test]
    fn validation_catches_dsl_errors() {
        let mut bad = vec![
            rule("Bad Id", RuleAction::AutoApprove, vec![]),
            rule("dup", RuleAction::AutoApprove, vec![]),
            rule("dup", RuleAction::AutoApprove, vec![]),
            Rule {
                id: "x".into(),
                name: String::new(),
                action: RuleAction::AutoReject,
                conditions: vec![
                    Condition { field: F::CategoryMatch, op: O::Gte, value: ConditionValue::Bool(true) },
                    Condition { field: F::Followers, op: O::Gte, value: ConditionValue::Bool(true) },
                    Condition { field: F::CategoryMatch, op: O::Eq, value: ConditionValue::Int(1) },
                ],
            },
        ];
        let errs = validate(&bad).err().unwrap_or_default();
        let ptrs: Vec<_> = errs.iter().map(|e| e.pointer.as_str()).collect();
        assert_eq!(
            ptrs,
            vec!["/0/id", "/2/id", "/3/name", "/3/conditions/0/op", "/3/conditions/1/value", "/3/conditions/2/value"]
        );
        bad.truncate(2);
        bad[0].id = "ok".into();
        assert!(validate(&bad).is_ok());
        let many: Vec<Rule> = (0..21).map(|i| rule(&format!("r{i}"), RuleAction::AutoApprove, vec![])).collect();
        assert!(validate(&many).is_err());
        let nine = vec![rule("n", RuleAction::AutoApprove, (0..9).map(|_| cond(F::Followers, O::Gte, 1)).collect())];
        assert!(validate(&nine).is_err());
    }

    #[test]
    fn json_round_trip_matches_contract() {
        let json = r#"[{"id":"r_proven","name":"Proven sellers","action":"auto_approve",
            "conditions":[{"field":"gmv_30d_cents","op":"gte","value":100000},
                          {"field":"category_match","op":"eq","value":true}]}]"#;
        let rules: Vec<Rule> = serde_json::from_str(json).unwrap_or_default();
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].conditions[1].value, ConditionValue::Bool(true));
        let back = serde_json::to_value(&rules).unwrap_or_default();
        assert_eq!(back[0]["conditions"][0]["value"], 100000);
        assert!(serde_json::from_str::<Vec<Rule>>(r#"[{"id":"a","name":"a","action":"nope","conditions":[]}]"#).is_err());
    }
}
