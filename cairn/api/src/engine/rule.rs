//! Progress monitoring: aim line, OLS trend and the decision rule (ADR §6).

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use super::scale::round_dp;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RuleParams {
    pub consecutive_points: i16,
    pub min_probes_for_trend: i16,
    pub slope_tolerance: f64,
}

impl RuleParams {
    pub const DEFAULT: RuleParams =
        RuleParams { consecutive_points: 4, min_probes_for_trend: 6, slope_tolerance: 0.5 };

    pub fn text(&self) -> String {
        format!(
            "If the last {k} probes are all below the aim line, intensify; if all above, raise the goal or consider exit; otherwise, with at least {m} probes, compare the trend slope to the aim slope (±{t} CS per week).",
            k = self.consecutive_points,
            m = self.min_probes_for_trend,
            t = fmt_num(self.slope_tolerance)
        )
    }
}

fn fmt_num(x: f64) -> String {
    let s = format!("{:.2}", x);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.to_string()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GoalLine {
    pub baseline_cs: i32,
    pub baseline_date: NaiveDate,
    pub target_cs: i32,
    pub end_date: NaiveDate,
}

pub fn weeks_between(a: NaiveDate, b: NaiveDate) -> f64 {
    (b - a).num_days() as f64 / 7.0
}

impl GoalLine {
    /// Exact aim slope in CS per week.
    pub fn aim_slope(&self) -> f64 {
        let w = weeks_between(self.baseline_date, self.end_date);
        if w <= 0.0 {
            0.0
        } else {
            (self.target_cs - self.baseline_cs) as f64 / w
        }
    }
    pub fn aim_at(&self, d: NaiveDate) -> f64 {
        self.baseline_cs as f64 + self.aim_slope() * weeks_between(self.baseline_date, d)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    KeepGoing,
    Intensify,
    RaiseGoal,
    InsufficientData,
    NoGoal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RuleFired {
    NoGoal,
    TooFewPoints,
    ConsecutiveBelow,
    ConsecutiveAbove,
    TrendBelowAim,
    TrendAboveAim,
    TrendOnAim,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Position {
    Above,
    Below,
    On,
}

#[derive(Debug, Clone, PartialEq, Serialize, utoipa::ToSchema)]
pub struct DecisionPoint {
    pub date: NaiveDate,
    pub cs: i32,
    pub aim_cs: f64,
    pub position: Position,
}

#[derive(Debug, Clone, PartialEq, Serialize, utoipa::ToSchema)]
pub struct Trend {
    pub start_date: NaiveDate,
    pub start_cs: f64,
    pub end_date: NaiveDate,
    pub end_cs: f64,
    pub slope_per_week: f64,
    pub n_points: i32,
    pub provisional: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, utoipa::ToSchema)]
pub struct Decision {
    pub verdict: Verdict,
    pub rule: RuleFired,
    pub explanation: String,
    pub probes_count: i32,
    pub probes_needed: i32,
    pub last_points: Vec<DecisionPoint>,
    pub trend_slope: Option<f64>,
    pub aim_slope: Option<f64>,
    pub slope_tolerance: f64,
}

/// OLS of cs on weeks since the first point. Returns (intercept at first point, slope/week).
pub fn ols(points: &[(NaiveDate, i32)]) -> Option<(f64, f64)> {
    if points.len() < 2 {
        return None;
    }
    let t0 = points[0].0;
    let xs: Vec<f64> = points.iter().map(|p| weeks_between(t0, p.0)).collect();
    let ys: Vec<f64> = points.iter().map(|p| p.1 as f64).collect();
    let n = xs.len() as f64;
    let mx = xs.iter().sum::<f64>() / n;
    let my = ys.iter().sum::<f64>() / n;
    let sxx: f64 = xs.iter().map(|x| (x - mx) * (x - mx)).sum();
    if sxx <= 0.0 {
        return None;
    }
    let sxy: f64 = xs.iter().zip(&ys).map(|(x, y)| (x - mx) * (y - my)).sum();
    let slope = sxy / sxx;
    Some((my - slope * mx, slope))
}

pub fn trend(points: &[(NaiveDate, i32)], params: &RuleParams) -> Option<Trend> {
    let (a, slope) = ols(points)?;
    let first = points.first()?.0;
    let last = points.last()?.0;
    Some(Trend {
        start_date: first,
        start_cs: round_dp(a, 1),
        end_date: last,
        end_cs: round_dp(a + slope * weeks_between(first, last), 1),
        slope_per_week: round_dp(slope, 1),
        n_points: points.len() as i32,
        provisional: (points.len() as i16) < params.min_probes_for_trend,
    })
}

fn signed(x: f64) -> String {
    let r = round_dp(x, 1);
    if r > 0.0 {
        format!("+{r:.1}")
    } else {
        format!("{r:.1}")
    }
}

/// Apply the decision rule. `points` are counted probes since the goal baseline, date order.
pub fn decide(goal: Option<&GoalLine>, points: &[(NaiveDate, i32)], params: &RuleParams) -> Decision {
    let k = params.consecutive_points.max(1) as usize;
    let m = params.min_probes_for_trend as usize;
    let n = points.len();
    let tol = params.slope_tolerance;
    let mut d = Decision {
        verdict: Verdict::NoGoal,
        rule: RuleFired::NoGoal,
        explanation: "No active goal. Set a goal to get a decision.".into(),
        probes_count: n as i32,
        probes_needed: m as i32,
        last_points: vec![],
        trend_slope: None,
        aim_slope: None,
        slope_tolerance: tol,
    };
    let Some(g) = goal else {
        return d;
    };
    let aim = g.aim_slope();
    d.aim_slope = Some(round_dp(aim, 1));
    let start = n.saturating_sub(k);
    d.last_points = points[start..]
        .iter()
        .map(|&(date, cs)| {
            let a = g.aim_at(date);
            let diff = cs as f64 - a;
            let position = if diff.abs() < 0.5 {
                Position::On
            } else if diff > 0.0 {
                Position::Above
            } else {
                Position::Below
            };
            DecisionPoint { date, cs, aim_cs: round_dp(a, 1), position }
        })
        .collect();
    let fit = ols(points);
    d.trend_slope = fit.map(|(_, s)| round_dp(s, 1));
    if n < k {
        d.verdict = Verdict::InsufficientData;
        d.rule = RuleFired::TooFewPoints;
        d.explanation = format!("Needs {m} probes for a trend. {n} so far.");
        return d;
    }
    if d.last_points.iter().all(|p| p.position == Position::Below) {
        d.verdict = Verdict::Intensify;
        d.rule = RuleFired::ConsecutiveBelow;
        d.explanation = format!("Rule fired: last {k} points all below the aim line.");
        return d;
    }
    if d.last_points.iter().all(|p| p.position == Position::Above) {
        d.verdict = Verdict::RaiseGoal;
        d.rule = RuleFired::ConsecutiveAbove;
        d.explanation = format!("Rule fired: last {k} points all above the aim line.");
        return d;
    }
    if n < m {
        d.verdict = Verdict::InsufficientData;
        d.rule = RuleFired::TooFewPoints;
        d.explanation = format!(
            "The last {k} points are on both sides of the aim line. Needs {m} probes for a trend. {n} so far."
        );
        return d;
    }
    let slope = fit.map(|(_, s)| s).unwrap_or(0.0);
    let (verdict, rule, cmp) = if slope < aim - tol {
        (Verdict::Intensify, RuleFired::TrendBelowAim, format!("is below the aim slope {} by more than {}", signed(aim), fmt_num(tol)))
    } else if slope > aim + tol {
        (Verdict::RaiseGoal, RuleFired::TrendAboveAim, format!("is above the aim slope {} by more than {}", signed(aim), fmt_num(tol)))
    } else {
        (Verdict::KeepGoing, RuleFired::TrendOnAim, format!("is within {} of the aim slope {}", fmt_num(tol), signed(aim)))
    };
    d.verdict = verdict;
    d.rule = rule;
    d.explanation = format!("Rule fired: trend {} CS/week over {n} probes {cmp}.", signed(slope));
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").expect("date")
    }

    fn goal() -> GoalLine {
        // 452 -> 508 over 20 weeks = 2.8 CS/week
        GoalLine {
            baseline_cs: 452,
            baseline_date: date("2027-01-14"),
            target_cs: 508,
            end_date: date("2027-06-03"),
        }
    }

    fn weekly(values: &[i32]) -> Vec<(NaiveDate, i32)> {
        values
            .iter()
            .enumerate()
            .map(|(i, &v)| (date("2027-01-21") + chrono::Duration::days(7 * i as i64), v))
            .collect()
    }

    #[test]
    fn aim_slope() {
        assert!((goal().aim_slope() - 2.8).abs() < 1e-9);
    }

    #[test]
    fn no_goal() {
        let d = decide(None, &weekly(&[450, 460]), &RuleParams::DEFAULT);
        assert_eq!(d.verdict, Verdict::NoGoal);
        assert_eq!(d.rule, RuleFired::NoGoal);
    }

    #[test]
    fn too_few() {
        let d = decide(Some(&goal()), &weekly(&[455]), &RuleParams::DEFAULT);
        assert_eq!(d.verdict, Verdict::InsufficientData);
        assert_eq!(d.rule, RuleFired::TooFewPoints);
        assert_eq!(d.explanation, "Needs 6 probes for a trend. 1 so far.");
        assert_eq!(d.probes_needed, 6);
    }

    #[test]
    fn consecutive_below_and_above() {
        let d = decide(Some(&goal()), &weekly(&[440, 441, 442, 443]), &RuleParams::DEFAULT);
        assert_eq!(d.rule, RuleFired::ConsecutiveBelow);
        assert_eq!(d.verdict, Verdict::Intensify);
        assert_eq!(d.explanation, "Rule fired: last 4 points all below the aim line.");
        assert_eq!(d.last_points.len(), 4);
        let d = decide(Some(&goal()), &weekly(&[480, 490, 495, 500]), &RuleParams::DEFAULT);
        assert_eq!(d.rule, RuleFired::ConsecutiveAbove);
        assert_eq!(d.verdict, Verdict::RaiseGoal);
    }

    #[test]
    fn mixed_with_few_points_is_insufficient() {
        let d = decide(Some(&goal()), &weekly(&[440, 470, 440, 470]), &RuleParams::DEFAULT);
        assert_eq!(d.rule, RuleFired::TooFewPoints);
        assert_eq!(d.verdict, Verdict::InsufficientData);
    }

    #[test]
    fn trend_rules() {
        // On aim: exactly the aim line +/- noise alternating
        let g = goal();
        let pts: Vec<(NaiveDate, i32)> = (0..8)
            .map(|i| {
                let dt = date("2027-01-21") + chrono::Duration::days(7 * i);
                let a = g.aim_at(dt).round() as i32;
                // noise orthogonal to time so the fitted slope equals the aim slope
                let e = [6, -6, -6, 6, -6, 6, 6, -6][i as usize];
                (dt, a + e)
            })
            .collect();
        let d = decide(Some(&g), &pts, &RuleParams::DEFAULT);
        assert_eq!(d.rule, RuleFired::TrendOnAim, "{d:?}");
        assert_eq!(d.verdict, Verdict::KeepGoing);
        // Flat but alternating around the line early: trend below aim
        let d = decide(Some(&g), &weekly(&[470, 440, 470, 440, 470, 455, 466, 452]), &RuleParams::DEFAULT);
        assert_eq!(d.rule, RuleFired::TrendBelowAim, "{d:?}");
        assert_eq!(d.verdict, Verdict::Intensify);
        // Steep growth alternating around the line
        let d = decide(Some(&g), &weekly(&[440, 470, 450, 490, 470, 520, 500, 470]), &RuleParams::DEFAULT);
        assert_eq!(d.rule, RuleFired::TrendAboveAim, "{d:?}");
        assert_eq!(d.verdict, Verdict::RaiseGoal);
        let t = trend(&weekly(&[440, 470, 450, 490]), &RuleParams::DEFAULT).expect("trend");
        assert!(t.provisional);
        assert_eq!(t.n_points, 4);
    }

    #[test]
    fn ols_exact() {
        let (a, s) = ols(&weekly(&[450, 453, 456, 459])).expect("fit");
        assert!((a - 450.0).abs() < 1e-9);
        assert!((s - 3.0).abs() < 1e-9);
    }
}
