//! Classical test theory analysis of a published form: KPIs, histogram, per-item p / corrected
//! point-biserial, upper/lower 27% distractor analysis and flags, each with an explain trace.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::types::{fmt, pct, ExplainTrace, FlagCode, OptionLabel, Stat};

pub const TOO_HARD_P: f64 = 0.30;
pub const TOO_EASY_P: f64 = 0.95;
pub const WEAK_R: f64 = 0.10;
pub const DEAD_SHARE: f64 = 0.02;
pub const GROUP_FRACTION: f64 = 0.27;

#[derive(Debug, Clone)]
pub struct AnalysisItem {
    pub item_id: i64,
    pub position: i32,
    pub key: OptionLabel,
}

#[derive(Debug, Clone)]
pub struct AnalysisAttempt {
    pub attempt_id: i64,
    /// One entry per form position (index = position - 1); `None` = unanswered.
    pub choices: Vec<Option<OptionLabel>>,
}

#[derive(Debug, Clone)]
pub struct AnalysisInput {
    /// Human description of the data, e.g. "Form A, all sittings".
    pub source: String,
    pub length: i32,
    pub cut: i32,
    pub kr20_target: f64,
    pub items: Vec<AnalysisItem>,
    pub attempts: Vec<AnalysisAttempt>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct FormKpis {
    pub n: Stat,
    pub mean: Stat,
    pub sd: Stat,
    pub kr20: Stat,
    pub sem: Stat,
    pub pass_rate: Stat,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct HistogramBin {
    pub score: i32,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OptionStats {
    pub label: OptionLabel,
    pub count: i64,
    pub share: f64,
    pub share_upper: f64,
    pub share_lower: f64,
    pub r_pb: Option<f64>,
    pub flags: Vec<FlagCode>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ResultFlag {
    pub code: FlagCode,
    pub label: String,
    pub trace: ExplainTrace,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemAnalysis {
    pub item_id: i64,
    pub position: i32,
    pub key: OptionLabel,
    pub n: i64,
    pub correct: i64,
    pub p: Stat,
    pub r_pb: Stat,
    pub flags: Vec<ResultFlag>,
    /// Empty when n = 0.
    pub options: Vec<OptionStats>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Analysis {
    pub n: i64,
    pub kpis: FormKpis,
    pub histogram: Vec<HistogramBin>,
    pub upper_n: i64,
    pub lower_n: i64,
    pub items: Vec<ItemAnalysis>,
}

fn mean(xs: &[f64]) -> f64 {
    if xs.is_empty() {
        0.0
    } else {
        xs.iter().sum::<f64>() / xs.len() as f64
    }
}

fn pop_sd(xs: &[f64]) -> f64 {
    let m = mean(xs);
    if xs.is_empty() {
        0.0
    } else {
        (xs.iter().map(|x| (x - m).powi(2)).sum::<f64>() / xs.len() as f64).sqrt()
    }
}

/// Point-biserial of a dichotomous indicator against a continuous score.
/// Returns (r, M1, M0, s, p) or None when undefined (no variance on either side).
pub fn point_biserial(indicator: &[bool], score: &[f64]) -> Option<(f64, f64, f64, f64, f64)> {
    let n = indicator.len();
    if n == 0 || n != score.len() {
        return None;
    }
    let (mut s1, mut n1, mut s0, mut n0) = (0.0, 0usize, 0.0, 0usize);
    for (hit, x) in indicator.iter().zip(score) {
        if *hit {
            s1 += x;
            n1 += 1;
        } else {
            s0 += x;
            n0 += 1;
        }
    }
    if n1 == 0 || n0 == 0 {
        return None;
    }
    let s = pop_sd(score);
    if s <= 0.0 {
        return None;
    }
    let p = n1 as f64 / n as f64;
    let m1 = s1 / n1 as f64;
    let m0 = s0 / n0 as f64;
    Some(((m1 - m0) / s * (p * (1.0 - p)).sqrt(), m1, m0, s, p))
}

/// Size of the upper/lower groups: round(27% of n), at least 1 when n > 0.
pub fn group_size(n: usize) -> usize {
    if n == 0 {
        0
    } else {
        ((n as f64 * GROUP_FRACTION).round() as usize).clamp(1, n)
    }
}

/// Run the full analysis. Pure and deterministic.
pub fn analyse(input: &AnalysisInput) -> Analysis {
    let k = input.items.len();
    let n = input.attempts.len();
    let nf = n as f64;
    let src = input.source.as_str();

    // correctness matrix and total scores
    let correct: Vec<Vec<bool>> = input
        .attempts
        .iter()
        .map(|a| {
            input
                .items
                .iter()
                .enumerate()
                .map(|(i, it)| a.choices.get(i).copied().flatten() == Some(it.key))
                .collect()
        })
        .collect();
    let totals: Vec<f64> = correct.iter().map(|row| row.iter().filter(|c| **c).count() as f64).collect();

    // histogram 0..=length
    let max_score = input.length.max(k as i32).max(0);
    let mut hist = vec![0i64; (max_score + 1) as usize];
    for t in &totals {
        let idx = (*t as usize).min(hist.len() - 1);
        hist[idx] += 1;
    }
    let histogram = hist.iter().enumerate().map(|(s, c)| HistogramBin { score: s as i32, count: *c }).collect();

    // upper / lower groups (ties broken by attempt id, deterministic)
    let g = group_size(n);
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| {
        totals[b]
            .partial_cmp(&totals[a])
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(input.attempts[a].attempt_id.cmp(&input.attempts[b].attempt_id))
    });
    let upper: Vec<usize> = order.iter().take(g).copied().collect();
    let mut order_low: Vec<usize> = (0..n).collect();
    order_low.sort_by(|&a, &b| {
        totals[a]
            .partial_cmp(&totals[b])
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(input.attempts[a].attempt_id.cmp(&input.attempts[b].attempt_id))
    });
    let lower: Vec<usize> = order_low.iter().take(g).copied().collect();

    // per-item analysis
    let mut items = Vec::with_capacity(k);
    let mut sum_pq = 0.0;
    for (i, it) in input.items.iter().enumerate() {
        let hits: Vec<bool> = correct.iter().map(|row| row[i]).collect();
        let n_correct = hits.iter().filter(|h| **h).count() as i64;
        let rest: Vec<f64> = totals.iter().zip(&hits).map(|(t, h)| t - if *h { 1.0 } else { 0.0 }).collect();
        let p_val = if n > 0 { Some(n_correct as f64 / nf) } else { None };
        if let Some(p) = p_val {
            sum_pq += p * (1.0 - p);
        }
        let item_src = format!("{src}, position {}", it.position);
        let p_trace = ExplainTrace::new("p", "p-value", "p = correct / n")
            .input("Correct responses", n_correct, item_src.clone())
            .input("Submitted attempts", n as i64, src.to_string());
        let p_stat = match p_val {
            Some(p) => Stat::new(
                Some(p),
                p_trace
                    .step(format!("p = {n_correct} / {n} = {}", fmt(p, 4)))
                    .sentence(format!("{} of candidates chose the key ({}).", pct(p), it.key.as_str())),
            ),
            None => Stat::new(None, p_trace.step("n = 0, so p is undefined").sentence("No submitted attempts yet.")),
        };

        let pb = point_biserial(&hits, &rest);
        let r_trace = ExplainTrace::new("r_pb", "Point-biserial (corrected)", "r_pb = (M1 - M0) / s_rest * sqrt(p * q)");
        let r_stat = match pb {
            Some((r, m1, m0, s, p)) => Stat::new(
                Some(r),
                r_trace
                    .input("Mean rest-score of correct responders", m1, src.to_string())
                    .input("Mean rest-score of incorrect responders", m0, src.to_string())
                    .input("SD of rest-scores", s, src.to_string())
                    .input("p", p, "this item")
                    .step(format!(
                        "r_pb = ({} - {}) / {} * sqrt({} * {}) = {}",
                        fmt(m1, 2),
                        fmt(m0, 2),
                        fmt(s, 2),
                        fmt(p, 4),
                        fmt(1.0 - p, 4),
                        fmt(r, 4)
                    ))
                    .sentence(if r >= 0.2 {
                        "Candidates who got this right scored clearly higher on the rest of the test.".to_string()
                    } else if r >= 0.0 {
                        "This item barely separates stronger from weaker candidates.".to_string()
                    } else {
                        "Candidates who got this right scored LOWER on the rest of the test. Check the key.".to_string()
                    })
                    .caveat("Corrected: the item is removed from the total (rest-score) so it does not correlate with itself."),
            ),
            None => Stat::new(
                None,
                r_trace
                    .step("Undefined: everyone (or no one) answered correctly, or rest-scores have no spread")
                    .sentence("Not enough variation to compute discrimination."),
            ),
        };

        // options / distractors
        let mut options = Vec::new();
        let mut miskey_opts: Vec<(OptionLabel, f64)> = Vec::new();
        let mut dead_opts: Vec<(OptionLabel, f64)> = Vec::new();
        if n > 0 {
            for label in OptionLabel::ALL {
                let chose: Vec<bool> = input.attempts.iter().map(|a| a.choices.get(i).copied().flatten() == Some(label)).collect();
                let count = chose.iter().filter(|c| **c).count() as i64;
                let share = count as f64 / nf;
                let share_in = |grp: &[usize]| {
                    if grp.is_empty() {
                        0.0
                    } else {
                        grp.iter().filter(|&&j| chose[j]).count() as f64 / grp.len() as f64
                    }
                };
                let r_opt = point_biserial(&chose, &rest).map(|x| x.0);
                let mut flags = Vec::new();
                if label != it.key {
                    if share < DEAD_SHARE {
                        flags.push(FlagCode::DeadDistractor);
                        dead_opts.push((label, share));
                    }
                    if let Some(r) = r_opt {
                        if r > 0.0 {
                            flags.push(FlagCode::PossibleMiskey);
                            miskey_opts.push((label, r));
                        }
                    }
                }
                options.push(OptionStats {
                    label,
                    count,
                    share,
                    share_upper: share_in(&upper),
                    share_lower: share_in(&lower),
                    r_pb: r_opt,
                    flags,
                });
            }
        }

        // item flags
        let mut flags = Vec::new();
        if let Some(p) = p_val {
            if p < TOO_HARD_P {
                flags.push(flag(
                    FlagCode::TooHard,
                    ExplainTrace::new("flag.too_hard", FlagCode::TooHard.label(), "flag if p < 0.30")
                        .input("p", p, item_src.clone())
                        .step(format!("{} < 0.30, so flagged", fmt(p, 4)))
                        .result(Some(p))
                        .sentence(format!("Only {} of candidates answered correctly. Check the key and the wording.", pct(p))),
                ));
            }
            if p > TOO_EASY_P {
                flags.push(flag(
                    FlagCode::TooEasy,
                    ExplainTrace::new("flag.too_easy", FlagCode::TooEasy.label(), "flag if p > 0.95")
                        .input("p", p, item_src.clone())
                        .step(format!("{} > 0.95, so flagged", fmt(p, 4)))
                        .result(Some(p))
                        .sentence(format!("{} answered correctly, so the item tells you little about who should pass.", pct(p))),
                ));
            }
        }
        if let Some((r, ..)) = pb {
            if r < 0.0 {
                flags.push(flag(
                    FlagCode::Negative,
                    ExplainTrace::new("flag.negative", FlagCode::Negative.label(), "flag if r_pb < 0")
                        .input("r_pb", r, item_src.clone())
                        .step(format!("{} < 0, so flagged", fmt(r, 4)))
                        .result(Some(r))
                        .sentence("Weaker candidates did better on this item than stronger ones. Check the key first."),
                ));
            } else if r < WEAK_R {
                flags.push(flag(
                    FlagCode::Weak,
                    ExplainTrace::new("flag.weak", FlagCode::Weak.label(), "flag if 0 <= r_pb < 0.10")
                        .input("r_pb", r, item_src.clone())
                        .step(format!("{} < 0.10, so flagged", fmt(r, 4)))
                        .result(Some(r))
                        .sentence("The item barely separates stronger from weaker candidates.")
                        .caveat("A negative r_pb is reported as 'negative' instead of 'weak'."),
                ));
            }
        }
        if !dead_opts.is_empty() {
            let mut t = ExplainTrace::new("flag.dead_distractor", FlagCode::DeadDistractor.label(), "flag if share(distractor) < 0.02");
            for (l, s) in &dead_opts {
                t = t.input(format!("Share choosing {}", l.as_str()), *s, "distractor analysis").step(format!(
                    "{}: {} < 0.02, so flagged",
                    l.as_str(),
                    fmt(*s, 4)
                ));
            }
            let names: Vec<&str> = dead_opts.iter().map(|(l, _)| l.as_str()).collect();
            let worst = dead_opts.iter().map(|x| x.1).fold(f64::INFINITY, f64::min);
            flags.push(flag(
                FlagCode::DeadDistractor,
                t.result(Some(worst)).sentence(format!(
                    "Option {} attracted almost no one. Replace it with a plausible distractor.",
                    names.join(", ")
                )),
            ));
        }
        if !miskey_opts.is_empty() {
            let mut t = ExplainTrace::new("flag.possible_miskey", FlagCode::PossibleMiskey.label(), "flag if r_pb(distractor) > 0");
            for (l, r) in &miskey_opts {
                t = t.input(format!("r_pb of option {}", l.as_str()), *r, "distractor analysis").step(format!(
                    "{} > 0, so flagged",
                    fmt(*r, 4)
                ));
            }
            let best = miskey_opts.iter().map(|x| x.1).fold(f64::NEG_INFINITY, f64::max);
            let names: Vec<&str> = miskey_opts.iter().map(|(l, _)| l.as_str()).collect();
            flags.push(flag(
                FlagCode::PossibleMiskey,
                t.result(Some(best)).sentence(format!(
                    "Stronger candidates chose {} more than weaker ones. Check the key ({}).",
                    names.join(", "),
                    it.key.as_str()
                )),
            ));
        }

        items.push(ItemAnalysis {
            item_id: it.item_id,
            position: it.position,
            key: it.key,
            n: n as i64,
            correct: n_correct,
            p: p_stat,
            r_pb: r_stat,
            flags,
            options,
        });
    }

    let kpis = kpis(input, &totals, sum_pq);
    Analysis { n: n as i64, kpis, histogram, upper_n: g as i64, lower_n: g as i64, items }
}

fn flag(code: FlagCode, trace: ExplainTrace) -> ResultFlag {
    ResultFlag { code, label: code.label().to_string(), trace }
}

fn kpis(input: &AnalysisInput, totals: &[f64], sum_pq: f64) -> FormKpis {
    let n = totals.len();
    let nf = n as f64;
    let k = input.items.len();
    let src = input.source.as_str();
    let len = input.length;

    let n_stat = Stat::new(
        Some(nf),
        ExplainTrace::new("n", "Candidates", "n = count(submitted attempts)")
            .input("Submitted attempts", n as i64, src.to_string())
            .step(format!("n = {n}"))
            .sentence(format!("{n} candidates submitted this form.")),
    );
    if n == 0 {
        let empty = |key: &str, label: &str, formula: &str| {
            Stat::new(
                None,
                ExplainTrace::new(key, label, formula)
                    .input("Submitted attempts", 0i64, src.to_string())
                    .step("n = 0, so this is undefined")
                    .sentence("No submitted attempts yet."),
            )
        };
        return FormKpis {
            n: n_stat,
            mean: empty("mean", "Mean score", "mean = sum(X) / n"),
            sd: empty("sd", "Standard deviation", "sd = sqrt(sum((X - mean)^2) / n)"),
            kr20: empty("kr20", "KR-20", "KR20 = k/(k-1) * (1 - sum(p_i * q_i) / sd^2)"),
            sem: empty("sem", "Standard error of measurement", "SEM = sd * sqrt(1 - KR20)"),
            pass_rate: empty("pass_rate", "Pass rate", "pass_rate = count(X >= cut) / n"),
        };
    }

    let sum: f64 = totals.iter().sum();
    let m = sum / nf;
    let ssd: f64 = totals.iter().map(|x| (x - m).powi(2)).sum();
    let var = ssd / nf;
    let sd = var.sqrt();

    let mean_stat = Stat::new(
        Some(m),
        ExplainTrace::new("mean", "Mean score", "mean = sum(X) / n")
            .input("Sum of scores", sum, "submitted attempts")
            .input("n", n as i64, src.to_string())
            .step(format!("mean = {} / {n} = {}", fmt(sum, 0), fmt(m, 2)))
            .sentence(format!("The average candidate answered {} of {len} correctly.", fmt(m, 2))),
    );
    let sd_stat = Stat::new(
        Some(sd),
        ExplainTrace::new("sd", "Standard deviation", "sd = sqrt(sum((X - mean)^2) / n)")
            .input("Sum of squared deviations", ssd, "submitted attempts")
            .input("n", n as i64, src.to_string())
            .step(format!("sd = sqrt({} / {n}) = {}", fmt(ssd, 2), fmt(sd, 2)))
            .sentence(format!("Most scores fall within {} points of the mean.", fmt(sd, 2)))
            .caveat("Population SD (divides by n), as KR-20 uses."),
    );

    let kr20 = if k >= 2 && var > 0.0 { Some(k as f64 / (k as f64 - 1.0) * (1.0 - sum_pq / var)) } else { None };
    let kr_trace = ExplainTrace::new("kr20", "KR-20", "KR20 = k/(k-1) * (1 - sum(p_i * q_i) / sd^2)")
        .input("Items (k)", k, "form")
        .input(format!("Sum of p*q over {k} items"), sum_pq, "item analysis")
        .input("Score variance (sd^2)", var, "computed above");
    let kr_stat = match kr20 {
        Some(r) => Stat::new(
            Some(r),
            kr_trace
                .step(format!("KR20 = {k}/{} * (1 - {} / {}) = {}", k - 1, fmt(sum_pq, 2), fmt(var, 2), fmt(r, 4)))
                .sentence(if r >= input.kr20_target {
                    format!("Scores are consistent enough for a pass/fail decision (target {}).", fmt(input.kr20_target, 2))
                } else {
                    format!(
                        "Reliability is below the {} target; decisions near the cut are less certain.",
                        fmt(input.kr20_target, 2)
                    )
                }),
        ),
        None => Stat::new(
            None,
            kr_trace.step("Undefined: needs at least 2 items and some score spread").sentence("Not enough data for KR-20."),
        ),
    };

    let sem = kr20.map(|r| sd * (1.0 - r).max(0.0).sqrt());
    let sem_trace = ExplainTrace::new("sem", "Standard error of measurement", "SEM = sd * sqrt(1 - KR20)")
        .input("sd", sd, "computed above")
        .input("KR-20", kr20.map_or(InputText::undefined(), |r| r.into()), "computed above");
    let sem_stat = match (sem, kr20) {
        (Some(s), Some(r)) => Stat::new(
            Some(s),
            sem_trace
                .step(format!("SEM = {} * sqrt({}) = {}", fmt(sd, 2), fmt(1.0 - r, 4), fmt(s, 2)))
                .sentence(format!("An observed score is typically within {} points of the true score.", fmt(s, 2))),
        ),
        _ => Stat::new(None, sem_trace.step("Undefined because KR-20 is undefined").sentence("Not enough data for SEM.")),
    };

    let passed = totals.iter().filter(|x| **x >= f64::from(input.cut)).count();
    let pr = passed as f64 / nf;
    let pass_stat = Stat::new(
        Some(pr),
        ExplainTrace::new("pass_rate", "Pass rate", "pass_rate = count(X >= cut) / n")
            .input(format!("Candidates at or above {}", input.cut), passed, "submitted attempts")
            .input("n", n as i64, src.to_string())
            .step(format!("pass_rate = {passed} / {n} = {}", fmt(pr, 4)))
            .sentence(format!("{} of candidates scored {} or more.", pct(pr), input.cut)),
    );

    FormKpis { n: n_stat, mean: mean_stat, sd: sd_stat, kr20: kr_stat, sem: sem_stat, pass_rate: pass_stat }
}

/// Helper for "undefined" text inputs.
struct InputText;
impl InputText {
    fn undefined() -> super::types::InputValue {
        super::types::InputValue::Text("undefined".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use OptionLabel::*;

    fn input(rows: &[&[OptionLabel]], keys: &[OptionLabel]) -> AnalysisInput {
        AnalysisInput {
            source: "Test form".into(),
            length: keys.len() as i32,
            cut: 2,
            kr20_target: 0.85,
            items: keys
                .iter()
                .enumerate()
                .map(|(i, k)| AnalysisItem { item_id: 100 + i as i64, position: i as i32 + 1, key: *k })
                .collect(),
            attempts: rows
                .iter()
                .enumerate()
                .map(|(j, r)| AnalysisAttempt { attempt_id: j as i64 + 1, choices: r.iter().map(|c| Some(*c)).collect() })
                .collect(),
        }
    }

    #[test]
    fn hand_computed_kpis() {
        // keys A A A; scores 3, 2, 1, 0
        let a = analyse(&input(&[&[A, A, A], &[A, A, B], &[A, B, B], &[B, C, D]], &[A, A, A]));
        assert_eq!(a.n, 4);
        assert_eq!(a.kpis.mean.value, Some(1.5));
        let sd = (5.0f64 / 4.0).sqrt();
        assert!((a.kpis.sd.value.unwrap_or(0.0) - sd).abs() < 1e-12);
        // p = .75, .5, .25 ; sum pq = .1875 + .25 + .1875 = .625 ; var = 1.25
        let kr = 1.5 * (1.0 - 0.625 / 1.25);
        assert!((a.kpis.kr20.value.unwrap_or(0.0) - kr).abs() < 1e-12);
        let sem = sd * (1.0f64 - kr).sqrt();
        assert!((a.kpis.sem.value.unwrap_or(0.0) - sem).abs() < 1e-12);
        assert_eq!(a.kpis.pass_rate.value, Some(0.5));
        assert_eq!(a.histogram.iter().map(|h| h.count).collect::<Vec<_>>(), vec![1, 1, 1, 1]);
        assert_eq!(a.items[0].p.value, Some(0.75));
        assert_eq!(a.upper_n, 1);
    }

    #[test]
    fn corrected_point_biserial_matches_definition() {
        let hits = [true, true, false, false];
        let rest = [2.0, 1.0, 1.0, 0.0];
        let (r, m1, m0, s, p) = point_biserial(&hits, &rest).unwrap_or_default();
        assert_eq!((m1, m0, p), (1.5, 0.5, 0.5));
        let s_expect = (0.5f64).sqrt();
        assert!((s - s_expect).abs() < 1e-12);
        assert!((r - (1.0 / s_expect) * 0.5).abs() < 1e-12);
        assert!(point_biserial(&[true, true], &[1.0, 2.0]).is_none());
    }

    #[test]
    fn empty_form_gives_nulls() {
        let a = analyse(&input(&[], &[A, B]));
        assert_eq!(a.kpis.n.value, Some(0.0));
        assert!(a.kpis.mean.value.is_none() && a.kpis.kr20.value.is_none());
        assert!(a.items.iter().all(|i| i.p.value.is_none() && i.options.is_empty()));
        assert_eq!(a.histogram.len(), 3);
    }

    #[test]
    fn flags_miskey_and_dead_distractor() {
        // Item 2 keyed A but the strong candidates pick B -> negative r_pb, miskey on B, C/D dead.
        let mut rows: Vec<Vec<OptionLabel>> = Vec::new();
        for j in 0..100 {
            let strong = j < 50;
            rows.push(vec![if strong { A } else { B }, if strong { B } else { A }, if j % 3 == 0 { A } else { C }]);
        }
        let refs: Vec<&[OptionLabel]> = rows.iter().map(|r| r.as_slice()).collect();
        let a = analyse(&input(&refs, &[A, A, A]));
        let item = &a.items[1];
        let codes: Vec<FlagCode> = item.flags.iter().map(|f| f.code).collect();
        assert!(codes.contains(&FlagCode::Negative), "{codes:?}");
        assert!(codes.contains(&FlagCode::PossibleMiskey));
        assert!(codes.contains(&FlagCode::DeadDistractor));
        let b = item.options.iter().find(|o| o.label == B).map(|o| o.flags.clone()).unwrap_or_default();
        assert!(b.contains(&FlagCode::PossibleMiskey));
        assert_eq!(a.upper_n, 27);
        // deterministic
        let again = analyse(&input(&refs, &[A, A, A]));
        assert_eq!(serde_json::to_string(&a.kpis).ok(), serde_json::to_string(&again.kpis).ok());
    }
}
