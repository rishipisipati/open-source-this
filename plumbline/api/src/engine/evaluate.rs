//! Live evaluation of an (unsaved) form draft: blueprint coverage, difficulty, projected
//! mean / SD / KR-20 / pass rate with explain traces, and rule violations.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::bank::{BankItem, BlueprintSpec, Enemies};
use super::normal::phi;
use super::types::{fmt, pct, ExplainTrace, InputValue, ItemStatus, Stat};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ViolationCode {
    LengthMismatch,
    DomainQuota,
    EnemyPair,
    DuplicateItem,
    NotApproved,
    OverExposed,
    UnknownItem,
    CutOutOfRange,
    Kr20BelowTarget,
    POutOfBand,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Blocking,
    Warning,
    Info,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Violation {
    pub code: ViolationCode,
    pub severity: Severity,
    pub message: String,
    pub item_ids: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BlueprintCoverage {
    pub domain_id: i64,
    /// Largest-remainder rounding of weight x length.
    pub target_count: i32,
    pub actual_count: i32,
    pub target_share: f64,
    pub actual_share: f64,
    pub delta: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DifficultyBin {
    pub lo: f64,
    pub hi: f64,
    pub count: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DifficultySummary {
    /// Ten bins of width 0.1 over [0, 1], all present; the last bin is closed.
    pub bins: Vec<DifficultyBin>,
    #[schema(required = true)]
    pub mean_p: Option<f64>,
    pub in_band_count: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Evaluation {
    pub length: i32,
    pub item_count: i32,
    pub estimated_item_count: i32,
    /// True when there are no blocking violations.
    pub publishable: bool,
    pub blueprint: Vec<BlueprintCoverage>,
    pub difficulty: DifficultySummary,
    pub expected_mean: Stat,
    pub projected_sd: Stat,
    pub projected_kr20: Stat,
    pub projected_pass_rate: Stat,
    pub violations: Vec<Violation>,
}

pub struct EvalInput<'a> {
    pub bp: &'a BlueprintSpec,
    pub length: i32,
    pub cut: i32,
    pub item_ids: &'a [i64],
    pub bank: &'a HashMap<i64, BankItem>,
    pub enemies: &'a Enemies,
}

fn sum_steps(lhs: &str, terms: &[f64], total: f64, dp: usize) -> String {
    if terms.is_empty() {
        return format!("{lhs} = 0 (no items)");
    }
    if terms.len() <= 6 {
        let parts: Vec<String> = terms.iter().map(|t| fmt(*t, 2)).collect();
        format!("{lhs} = {} = {}", parts.join(" + "), fmt(total, dp))
    } else {
        let parts: Vec<String> = terms.iter().take(3).map(|t| fmt(*t, 2)).collect();
        format!("{lhs} = {} + ... ({} items) = {}", parts.join(" + "), terms.len(), fmt(total, dp))
    }
}

fn codes(items: &[&BankItem]) -> String {
    let v: Vec<&str> = items.iter().take(5).map(|i| i.code.as_str()).collect();
    if items.len() > 5 {
        format!("{} and {} more", v.join(", "), items.len() - 5)
    } else {
        v.join(", ")
    }
}

pub fn evaluate(inp: &EvalInput<'_>) -> Evaluation {
    let bp = inp.bp;
    let mut seen = HashSet::new();
    let mut unknown = Vec::new();
    let mut dups = Vec::new();
    let mut items: Vec<&BankItem> = Vec::new();
    for id in inp.item_ids {
        if !seen.insert(*id) {
            if !dups.contains(id) {
                dups.push(*id);
            }
            continue;
        }
        match inp.bank.get(id) {
            Some(it) => items.push(it),
            None => unknown.push(*id),
        }
    }
    let k = items.len();
    let estimated_n = items.iter().filter(|i| i.estimated).count();
    let any_est = estimated_n > 0;
    let est_caveat = format!("estimated - {estimated_n} of {k} items have no history and use domain priors");

    // blueprint coverage
    let quotas = bp.quotas(inp.length);
    let blueprint: Vec<BlueprintCoverage> = quotas
        .iter()
        .map(|(did, target)| {
            let actual = items.iter().filter(|i| i.domain_id == *did).count() as i32;
            let w = bp.domain(*did).map_or(0.0, |d| f64::from(d.weight_bp) / 10000.0);
            BlueprintCoverage {
                domain_id: *did,
                target_count: *target,
                actual_count: actual,
                target_share: w,
                actual_share: if k == 0 { 0.0 } else { f64::from(actual) / k as f64 },
                delta: actual - target,
            }
        })
        .collect();

    // difficulty
    let mut bins: Vec<DifficultyBin> =
        (0..10).map(|b| DifficultyBin { lo: f64::from(b) / 10.0, hi: f64::from(b + 1) / 10.0, count: 0 }).collect();
    for it in &items {
        let b = ((it.p.clamp(0.0, 1.0) * 10.0).floor() as usize).min(9);
        bins[b].count += 1;
    }
    let ps: Vec<f64> = items.iter().map(|i| i.p).collect();
    let mean_p = if k == 0 { None } else { Some(ps.iter().sum::<f64>() / k as f64) };
    let in_band: Vec<&BankItem> = items.iter().copied().filter(|i| bp.in_band(i.p)).collect();
    let difficulty = DifficultySummary { bins, mean_p, in_band_count: in_band.len() as i32 };

    // projections
    let e_x: f64 = ps.iter().sum();
    let mut mean_trace = ExplainTrace::new("expected_mean", "Expected mean score", "E[X] = sum(p_i)")
        .input("Sum of item p", e_x, "bank stats")
        .input("Items", k, "draft")
        .input("Items using domain priors", estimated_n, "domain prior (estimated)")
        .step(sum_steps("E[X]", &ps, e_x, 2))
        .sentence(format!("An average candidate would answer {} of these {k} items correctly.", fmt(e_x, 2)));
    if any_est {
        mean_trace = mean_trace.caveat(est_caveat.clone());
    }
    let expected_mean = Stat::new(Some(e_x), mean_trace).estimated(any_est);

    let sd_terms: Vec<f64> = items.iter().map(|i| i.r_pb * (i.p * (1.0 - i.p)).max(0.0).sqrt()).collect();
    let sd_sum: f64 = sd_terms.iter().sum();
    let sd = if k > 0 && sd_sum > 0.0 { Some(sd_sum) } else { None };
    let mut sd_trace = ExplainTrace::new("projected_sd", "Projected SD", "sd_X ~= sum(r_pb_i * sqrt(p_i * q_i))")
        .input("Sum of r_pb_i * s_i", sd_sum, "bank stats")
        .input("Items", k, "draft")
        .step(sum_steps("sd_X ~=", &sd_terms, sd_sum, 2))
        .sentence(match sd {
            Some(s) => format!("Total scores are projected to spread about {} points around the mean.", fmt(s, 2)),
            None => "Spread cannot be projected: add items with positive discrimination.".to_string(),
        })
        .caveat("Approximation - uses bank r_pb (item-rest correlation) in place of the item-total correlation on this form, so it slightly understates the spread.");
    if any_est {
        sd_trace = sd_trace.caveat(est_caveat.clone());
    }
    let projected_sd = Stat::new(sd, sd_trace).estimated(any_est);

    let sum_pq: f64 = ps.iter().map(|p| p * (1.0 - p)).sum();
    let kr20 = match sd {
        Some(s) if k >= 2 => Some(k as f64 / (k as f64 - 1.0) * (1.0 - sum_pq / (s * s))),
        _ => None,
    };
    let mut kr_trace = ExplainTrace::new("projected_kr20", "Projected KR-20", "KR20 = k/(k-1) * (1 - sum(p_i * q_i) / sd_X^2)")
        .input("Items", k, "draft")
        .input("Sum of p_i * q_i", sum_pq, "bank stats")
        .input("Projected SD", sd.map_or_else(|| InputValue::from("undefined"), InputValue::from), "computed above")
        .input("Target", bp.kr20_target, "blueprint");
    kr_trace = match (kr20, sd) {
        (Some(r), Some(s)) => kr_trace
            .step(format!("KR20 = {k}/{} * (1 - {} / {}^2) = {}", k - 1, fmt(sum_pq, 2), fmt(s, 2), fmt(r, 4)))
            .sentence(if r >= bp.kr20_target {
                format!("Projected reliability meets the {} target.", fmt(bp.kr20_target, 2))
            } else if k < 20 {
                format!("Reliability is low because the draft has only {k} items.")
            } else {
                format!("Projected reliability is below the {} target; prefer items with higher r_pb.", fmt(bp.kr20_target, 2))
            }),
        _ => kr_trace.step("Undefined: needs at least 2 items and a positive projected SD").sentence("Add items to project reliability."),
    };
    if any_est {
        kr_trace = kr_trace.caveat(est_caveat.clone());
    }
    let projected_kr20 = Stat::new(kr20, kr_trace).estimated(any_est);

    let pass = sd.map(|s| 1.0 - phi((f64::from(inp.cut) - 0.5 - e_x) / s));
    let mut pr_trace = ExplainTrace::new("projected_pass_rate", "Projected pass rate", "P(X >= c) ~= 1 - Phi((c - 0.5 - mean) / sd)")
        .input("Cut score", inp.cut, "draft")
        .input("Expected mean", e_x, "computed above")
        .input("Projected SD", sd.map_or_else(|| InputValue::from("undefined"), InputValue::from), "computed above");
    pr_trace = match (pass, sd) {
        (Some(pr), Some(s)) => pr_trace
            .step(format!("z = ({} - 0.5 - {}) / {} = {}", inp.cut, fmt(e_x, 2), fmt(s, 2), fmt((f64::from(inp.cut) - 0.5 - e_x) / s, 2)))
            .step(format!("1 - Phi(z) = {}", fmt(pr, 4)))
            .sentence(if pr < 0.0005 {
                format!("No candidate is expected to reach {} on a {k}-item draft.", inp.cut)
            } else {
                format!("About {} of candidates are projected to score {} or more.", pct(pr), inp.cut)
            })
            .caveat("Normal approximation with a 0.5 continuity correction."),
        _ => pr_trace.step("Undefined: the projected SD is undefined").sentence("Add items to project a pass rate."),
    };
    if any_est {
        pr_trace = pr_trace.caveat(est_caveat);
    }
    let projected_pass_rate = Stat::new(pass, pr_trace).estimated(any_est);

    // violations
    let mut v = Vec::new();
    if !unknown.is_empty() {
        v.push(Violation {
            code: ViolationCode::UnknownItem,
            severity: Severity::Blocking,
            message: format!("{} item id(s) are not in the bank. Remove them.", unknown.len()),
            item_ids: unknown.clone(),
        });
    }
    if !dups.is_empty() {
        v.push(Violation {
            code: ViolationCode::DuplicateItem,
            severity: Severity::Blocking,
            message: format!("{} item(s) appear more than once. Remove the duplicates.", dups.len()),
            item_ids: dups.clone(),
        });
    }
    if k as i32 != inp.length {
        let diff = inp.length - k as i32;
        v.push(Violation {
            code: ViolationCode::LengthMismatch,
            severity: Severity::Blocking,
            message: if diff > 0 {
                format!("The draft has {k} of {} items. Add {diff}.", inp.length)
            } else {
                format!("The draft has {k} items but the form length is {}. Remove {}.", inp.length, -diff)
            },
            item_ids: vec![],
        });
    }
    if inp.cut > inp.length || inp.cut < 0 {
        v.push(Violation {
            code: ViolationCode::CutOutOfRange,
            severity: Severity::Blocking,
            message: format!("Cut score {} is outside 0-{}.", inp.cut, inp.length),
            item_ids: vec![],
        });
    }
    for row in &blueprint {
        if row.delta != 0 {
            let name = bp.domain_name(row.domain_id);
            v.push(Violation {
                code: ViolationCode::DomainQuota,
                severity: Severity::Blocking,
                message: if row.delta < 0 {
                    format!("{name} has {} of {} items. Add {}.", row.actual_count, row.target_count, -row.delta)
                } else {
                    format!("{name} has {} of {} items. Remove {}.", row.actual_count, row.target_count, row.delta)
                },
                item_ids: if row.delta > 0 {
                    items.iter().filter(|i| i.domain_id == row.domain_id).map(|i| i.id).collect()
                } else {
                    vec![]
                },
            });
        }
    }
    for (i, a) in items.iter().enumerate() {
        for b in items.iter().skip(i + 1) {
            if inp.enemies.are_enemies(a.id, b.id) {
                v.push(Violation {
                    code: ViolationCode::EnemyPair,
                    severity: Severity::Blocking,
                    message: format!("{} and {} are enemies. Remove one.", a.code, b.code),
                    item_ids: vec![a.id, b.id],
                });
            }
        }
    }
    let not_approved: Vec<&BankItem> = items.iter().copied().filter(|i| i.status != ItemStatus::Approved).collect();
    if !not_approved.is_empty() {
        v.push(Violation {
            code: ViolationCode::NotApproved,
            severity: Severity::Blocking,
            message: format!("{} item(s) are not approved: {}.", not_approved.len(), codes(&not_approved)),
            item_ids: not_approved.iter().map(|i| i.id).collect(),
        });
    }
    let over: Vec<&BankItem> = items.iter().copied().filter(|i| i.over_exposed(bp)).collect();
    if !over.is_empty() {
        v.push(Violation {
            code: ViolationCode::OverExposed,
            severity: Severity::Warning,
            message: format!(
                "{} item(s) were seen by more than {} candidates: {}.",
                over.len(),
                bp.max_exposure,
                codes(&over)
            ),
            item_ids: over.iter().map(|i| i.id).collect(),
        });
    }
    let out_band: Vec<&BankItem> = items.iter().copied().filter(|i| !bp.in_band(i.p)).collect();
    if !out_band.is_empty() {
        v.push(Violation {
            code: ViolationCode::POutOfBand,
            severity: Severity::Info,
            message: format!(
                "{} item(s) are outside the target p band {:.2}-{:.2}: {}.",
                out_band.len(),
                bp.target_p_min,
                bp.target_p_max,
                codes(&out_band)
            ),
            item_ids: out_band.iter().map(|i| i.id).collect(),
        });
    }
    if let Some(r) = kr20 {
        if r < bp.kr20_target && k >= 2 {
            v.push(Violation {
                code: ViolationCode::Kr20BelowTarget,
                severity: Severity::Warning,
                message: format!("Projected KR-20 {} is below the {} target.", fmt(r, 2), fmt(bp.kr20_target, 2)),
                item_ids: vec![],
            });
        }
    }

    let publishable = !v.iter().any(|x| x.severity == Severity::Blocking);
    Evaluation {
        length: inp.length,
        item_count: k as i32,
        estimated_item_count: estimated_n as i32,
        publishable,
        blueprint,
        difficulty,
        expected_mean,
        projected_sd,
        projected_kr20,
        projected_pass_rate,
        violations: v,
    }
}

#[cfg(test)]
mod tests {
    use super::super::bank::fixtures::{blueprint, item};
    use super::*;

    fn bank(items: Vec<BankItem>) -> HashMap<i64, BankItem> {
        items.into_iter().map(|i| (i.id, i)).collect()
    }

    #[test]
    fn small_draft_matches_hand_calculation() {
        let bp = blueprint();
        let b = bank(vec![item(142, 3, 0.71, 0.41), item(107, 3, 0.66, 0.40), item(231, 3, 0.67, 0.38)]);
        let en = Enemies::new([(231, 107)]);
        let ids = [142, 107, 231];
        let e = evaluate(&EvalInput { bp: &bp, length: 60, cut: 42, item_ids: &ids, bank: &b, enemies: &en });
        assert_eq!(e.item_count, 3);
        assert!((e.expected_mean.value.unwrap_or(0.0) - 2.04).abs() < 1e-9);
        let sd: f64 = [(0.71, 0.41), (0.66, 0.40), (0.67, 0.38)].iter().map(|(p, r): &(f64, f64)| r * (p * (1.0 - p)).sqrt()).sum();
        assert!((e.projected_sd.value.unwrap_or(0.0) - sd).abs() < 1e-12);
        let pq = 0.71 * 0.29 + 0.66 * 0.34 + 0.67 * 0.33;
        let kr = 1.5 * (1.0 - pq / (sd * sd));
        assert!((e.projected_kr20.value.unwrap_or(0.0) - kr).abs() < 1e-12);
        assert!(e.projected_pass_rate.value.unwrap_or(1.0) < 1e-6);
        assert!(!e.publishable);
        let codes: Vec<ViolationCode> = e.violations.iter().map(|v| v.code).collect();
        assert!(codes.contains(&ViolationCode::EnemyPair));
        assert!(codes.contains(&ViolationCode::LengthMismatch));
        assert!(codes.contains(&ViolationCode::DomainQuota));
        assert_eq!(e.blueprint.iter().find(|r| r.domain_id == 3).map(|r| r.delta), Some(-12));
        assert_eq!(e.difficulty.bins.len(), 10);
        assert_eq!((e.difficulty.bins[6].count, e.difficulty.bins[7].count), (2, 1));
        assert_eq!(e.difficulty.in_band_count, 3);
    }

    #[test]
    fn unknown_and_duplicate_ids_are_violations() {
        let bp = blueprint();
        let b = bank(vec![item(1, 1, 0.5, 0.3)]);
        let ids = [1, 1, 999];
        let e = evaluate(&EvalInput { bp: &bp, length: 1, cut: 1, item_ids: &ids, bank: &b, enemies: &Enemies::default() });
        let codes: Vec<ViolationCode> = e.violations.iter().map(|v| v.code).collect();
        assert!(codes.contains(&ViolationCode::UnknownItem));
        assert!(codes.contains(&ViolationCode::DuplicateItem));
        assert_eq!(e.item_count, 1);
        assert!(e.projected_kr20.value.is_none());
    }

    #[test]
    fn complete_form_is_publishable() {
        let bp = blueprint();
        let mut items = Vec::new();
        let mut id = 1;
        for (d, q) in bp.quotas(10) {
            for _ in 0..q {
                items.push(item(id, d, 0.6, 0.45));
                id += 1;
            }
        }
        let ids: Vec<i64> = items.iter().map(|i| i.id).collect();
        let b = bank(items);
        let e = evaluate(&EvalInput { bp: &bp, length: 10, cut: 6, item_ids: &ids, bank: &b, enemies: &Enemies::default() });
        assert!(e.publishable, "{:?}", e.violations);
    }
}
