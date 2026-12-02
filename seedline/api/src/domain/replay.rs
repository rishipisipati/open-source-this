//! Honest replay: re-evaluate the last 90 days of requests (stored snapshots) under the live rules
//! (before) and a candidate rule list (after). Pure: the caller loads rows once.

use std::collections::BTreeMap;

use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};

use super::money::{commission_cents, ratio_bps};
use super::rules::{action_of, evaluate, first_match, mark_changed, Rule, RuleAction, Snapshot, Verdict};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActualStatus {
    Pending,
    Approved,
    Rejected,
    Shipped,
}

/// One request in the replay window with its realized outcome.
#[derive(Debug, Clone)]
pub struct ReplayRow {
    pub request_id: i64,
    pub requested_at: DateTime<Utc>,
    pub creator_id: i64,
    pub status: ActualStatus,
    pub snapshot: Snapshot,
    /// COGS + shipping frozen at request time.
    pub sample_cost_cents: i64,
    pub commission_bps: i32,
    /// shipped and (posted or shipped >= 30 d ago)
    pub closed: bool,
    pub realized_gmv_cents: i64,
    pub realized_commission_cents: i64,
    pub videos: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Approved,
    Rejected,
}

impl Decision {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Approved => "approved",
            Self::Rejected => "rejected",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Basis {
    Realized,
    Estimated,
    None,
}

impl Basis {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Realized => "realized",
            Self::Estimated => "estimated",
            Self::None => "none",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Outcome {
    pub basis: Basis,
    pub sold_gmv_cents: i64,
    pub posted_videos: i32,
    pub wasted_cost_cents: i64,
    pub commission_cents: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Totals {
    pub approved: i32,
    pub sample_spend_cents: i64,
    pub attributed_gmv_cents: i64,
    pub estimated_gmv_cents: i64,
    pub commission_cents: i64,
    pub posted: i32,
}

impl Totals {
    fn add(&mut self, row: &ReplayRow, o: &Outcome) {
        self.approved += 1;
        self.sample_spend_cents += row.sample_cost_cents;
        self.attributed_gmv_cents += o.sold_gmv_cents;
        if o.basis == Basis::Estimated {
            self.estimated_gmv_cents += o.sold_gmv_cents;
        }
        self.commission_cents += o.commission_cents;
        if o.posted_videos > 0 {
            self.posted += 1;
        }
    }
    pub fn roi_bps(&self) -> Option<i32> {
        ratio_bps(self.attributed_gmv_cents, self.sample_spend_cents + self.commission_cents)
    }
    pub fn posted_rate_bps(&self) -> Option<i32> {
        ratio_bps(i64::from(self.posted), i64::from(self.approved))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlipFilter {
    All,
    WouldSell,
    Wasted,
}

#[derive(Debug, Clone)]
pub struct Flip {
    pub row: usize,
    pub from: Decision,
    pub to: Decision,
    pub outcome: Outcome,
    pub trace: Verdict,
}

#[derive(Debug, Clone)]
pub struct WeekRoi {
    pub week_start: NaiveDate,
    pub before_roi_bps: Option<i32>,
    pub after_roi_bps: Option<i32>,
}

#[derive(Debug, Clone)]
pub struct ReplayOutput {
    pub request_count: i32,
    pub before: Totals,
    pub after: Totals,
    pub rule_matches: Vec<(String, i32)>,
    pub fallthrough_matched: i32,
    pub weekly: Vec<WeekRoi>,
    pub flips_total: i32,
    pub flips: Vec<Flip>,
}

pub struct ReplayParams<'a> {
    pub live_rules: &'a [Rule],
    pub draft_rules: &'a [Rule],
    pub filter: FlipFilter,
    pub offset: usize,
    pub limit: usize,
}

fn effective(action: RuleAction, status: ActualStatus) -> Option<Decision> {
    match action {
        RuleAction::AutoApprove => Some(Decision::Approved),
        RuleAction::AutoReject => Some(Decision::Rejected),
        RuleAction::SendToReview => match status {
            ActualStatus::Approved | ActualStatus::Shipped => Some(Decision::Approved),
            ActualStatus::Rejected => Some(Decision::Rejected),
            ActualStatus::Pending => None,
        },
    }
}

fn div_round(n: i64, d: i64) -> i64 {
    if d <= 0 {
        return 0;
    }
    (2 * n + d) / (2 * d)
}

/// Outcome of approving `row`: realized if it actually shipped, else the creator's realized average
/// over other closed shipped samples in the window, else none.
pub fn outcome_for(row: &ReplayRow, creator_history: Option<&(i64, i64, i64)>) -> Outcome {
    if row.status == ActualStatus::Shipped {
        let gmv = row.realized_gmv_cents;
        return Outcome {
            basis: Basis::Realized,
            sold_gmv_cents: gmv,
            posted_videos: row.videos,
            wasted_cost_cents: if gmv == 0 { row.sample_cost_cents + row.realized_commission_cents } else { 0 },
            commission_cents: row.realized_commission_cents,
        };
    }
    match creator_history {
        Some(&(gmv_sum, videos_sum, n)) if n > 0 => {
            let gmv = div_round(gmv_sum, n);
            let videos = i32::try_from(div_round(videos_sum, n)).unwrap_or(i32::MAX);
            Outcome {
                basis: Basis::Estimated,
                sold_gmv_cents: gmv,
                posted_videos: videos,
                wasted_cost_cents: if gmv == 0 { row.sample_cost_cents } else { 0 },
                commission_cents: commission_cents(gmv, row.commission_bps),
            }
        }
        _ => Outcome { basis: Basis::None, sold_gmv_cents: 0, posted_videos: 0, wasted_cost_cents: 0, commission_cents: 0 },
    }
}

/// ISO week start (Monday) of a timestamp.
pub fn week_start(t: DateTime<Utc>) -> NaiveDate {
    let d = t.date_naive();
    d - Duration::days(i64::from(d.weekday().num_days_from_monday()))
}

pub fn replay(rows: &[ReplayRow], p: &ReplayParams<'_>) -> ReplayOutput {
    // per-creator realized history over closed shipped samples: (gmv, videos, n)
    let mut history: BTreeMap<i64, (i64, i64, i64)> = BTreeMap::new();
    for r in rows.iter().filter(|r| r.status == ActualStatus::Shipped && r.closed) {
        let e = history.entry(r.creator_id).or_insert((0, 0, 0));
        e.0 += r.realized_gmv_cents;
        e.1 += i64::from(r.videos);
        e.2 += 1;
    }

    let mut before = Totals::default();
    let mut after = Totals::default();
    let mut matches = vec![0i32; p.draft_rules.len()];
    let mut fallthrough = 0i32;
    let mut weeks: BTreeMap<NaiveDate, (Totals, Totals)> = BTreeMap::new();
    let mut flips: Vec<Flip> = Vec::new();
    let mut count = 0i32;

    for (idx, row) in rows.iter().enumerate() {
        if row.status == ActualStatus::Pending {
            continue;
        }
        count += 1;
        let live_m = first_match(p.live_rules, &row.snapshot);
        let draft_m = first_match(p.draft_rules, &row.snapshot);
        match draft_m.and_then(|i| matches.get_mut(i)) {
            Some(m) => *m += 1,
            None => fallthrough += 1,
        }
        let b = effective(action_of(p.live_rules, live_m), row.status);
        let a = effective(action_of(p.draft_rules, draft_m), row.status);
        let outcome = outcome_for(row, history.get(&row.creator_id));
        let week = weeks.entry(week_start(row.requested_at)).or_default();
        if b == Some(Decision::Approved) {
            before.add(row, &outcome);
            week.0.add(row, &outcome);
        }
        if a == Some(Decision::Approved) {
            after.add(row, &outcome);
            week.1.add(row, &outcome);
        }
        if let (Some(from), Some(to)) = (b, a) {
            if from != to {
                let keep = match p.filter {
                    FlipFilter::All => true,
                    FlipFilter::WouldSell => outcome.sold_gmv_cents > 0,
                    FlipFilter::Wasted => outcome.wasted_cost_cents > 0,
                };
                if keep {
                    // trace filled lazily for the requested page only
                    flips.push(Flip { row: idx, from, to, outcome, trace: placeholder_verdict() });
                }
            }
        }
    }

    flips.sort_by(|x, y| {
        let ix = x.outcome.sold_gmv_cents.max(x.outcome.wasted_cost_cents);
        let iy = y.outcome.sold_gmv_cents.max(y.outcome.wasted_cost_cents);
        iy.cmp(&ix).then(rows[x.row].request_id.cmp(&rows[y.row].request_id))
    });
    let total = i32::try_from(flips.len()).unwrap_or(i32::MAX);
    let mut page: Vec<Flip> = flips.into_iter().skip(p.offset).take(p.limit).collect();
    for f in &mut page {
        let mut v = evaluate(p.draft_rules, &rows[f.row].snapshot, None).verdict;
        mark_changed(&mut v, p.live_rules);
        f.trace = v;
    }

    ReplayOutput {
        request_count: count,
        before,
        after,
        rule_matches: p.draft_rules.iter().map(|r| r.id.clone()).zip(matches).collect(),
        fallthrough_matched: fallthrough,
        weekly: weeks
            .into_iter()
            .map(|(w, (b, a))| WeekRoi { week_start: w, before_roi_bps: b.roi_bps(), after_roi_bps: a.roi_bps() })
            .collect(),
        flips_total: total,
        flips: page,
    }
}

fn placeholder_verdict() -> Verdict {
    Verdict {
        action: RuleAction::SendToReview,
        rule_set_version: None,
        matched_rule_id: None,
        matched_rule_name: None,
        conditions: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::rules::tests::{cond, rule, snap};
    use crate::domain::rules::{ConditionField as F, ConditionOp as O};
    use chrono::TimeZone;

    fn at(day: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, day, 10, 0, 0).single().unwrap_or_default()
    }

    #[allow(clippy::too_many_arguments)]
    fn row(
        id: i64,
        creator: i64,
        followers: i64,
        status: ActualStatus,
        closed: bool,
        gmv: i64,
        videos: i32,
        day: u32,
    ) -> ReplayRow {
        let mut s = snap();
        s.followers = followers;
        ReplayRow {
            request_id: id,
            requested_at: at(day),
            creator_id: creator,
            status,
            snapshot: s,
            sample_cost_cents: 1_000,
            commission_bps: 1_000,
            closed,
            realized_gmv_cents: gmv,
            realized_commission_cents: gmv / 10,
            videos,
        }
    }

    fn fixture() -> Vec<ReplayRow> {
        vec![
            // creator 1: shipped, sold 20000 (closed) — small account
            row(1, 1, 2_000, ActualStatus::Shipped, true, 20_000, 2, 2),
            // creator 1: human rejected; would be estimated at 20000 avg
            row(2, 1, 2_000, ActualStatus::Rejected, false, 0, 0, 3),
            // creator 2: shipped, nothing sold (closed, wasted)
            row(3, 2, 50_000, ActualStatus::Shipped, true, 0, 0, 9),
            // creator 3: rejected, no history -> none
            row(4, 3, 3_000, ActualStatus::Rejected, false, 0, 0, 10),
            // pending: excluded
            row(5, 3, 3_000, ActualStatus::Pending, false, 0, 0, 10),
        ]
    }

    #[test]
    fn identical_rules_give_identical_totals_and_no_flips() {
        let rows = fixture();
        let live = vec![rule("big", RuleAction::AutoApprove, vec![cond(F::Followers, O::Gte, 10_000)])];
        let out =
            replay(&rows, &ReplayParams { live_rules: &live, draft_rules: &live, filter: FlipFilter::All, offset: 0, limit: 50 });
        assert_eq!(out.request_count, 4);
        assert_eq!(out.before, out.after);
        assert_eq!(out.flips_total, 0);
        // before: row1 (human approved, shipped) + row3 (rule) approved
        assert_eq!(out.before.approved, 2);
        assert_eq!(out.before.sample_spend_cents, 2_000);
        assert_eq!(out.before.attributed_gmv_cents, 20_000);
        assert_eq!(out.before.estimated_gmv_cents, 0);
        // roi = 20000 / (2000 + 2000 commission) = 5.0x
        assert_eq!(out.before.roi_bps(), Some(50_000));
        assert_eq!(out.before.posted_rate_bps(), Some(5_000));
        assert_eq!(out.rule_matches, vec![("big".to_string(), 1)]);
        assert_eq!(out.fallthrough_matched, 3);
    }

    #[test]
    fn approve_all_flips_rejections_with_estimates() {
        let rows = fixture();
        let live: Vec<Rule> = vec![];
        let draft = vec![rule("all", RuleAction::AutoApprove, vec![])];
        let out = replay(
            &rows,
            &ReplayParams { live_rules: &live, draft_rules: &draft, filter: FlipFilter::All, offset: 0, limit: 50 },
        );
        assert_eq!(out.after.approved, 4);
        assert_eq!(out.after.sample_spend_cents, 4_000);
        // estimated 20000 for row 2 (creator 1 average), none for row 4
        assert_eq!(out.after.estimated_gmv_cents, 20_000);
        assert_eq!(out.after.attributed_gmv_cents, 40_000);
        // commission: 2000 realized + 2000 estimated (10% of 20000)
        assert_eq!(out.after.commission_cents, 4_000);
        assert_eq!(out.after.roi_bps(), Some(50_000));
        assert_eq!(out.flips_total, 2);
        // sorted by impact: row 2 (20000) before row 4 (0)
        assert_eq!(rows[out.flips[0].row].request_id, 2);
        assert_eq!(out.flips[0].from, Decision::Rejected);
        assert_eq!(out.flips[0].to, Decision::Approved);
        assert_eq!(out.flips[0].outcome.basis, Basis::Estimated);
        assert_eq!(out.flips[1].outcome.basis, Basis::None);
        assert_eq!(out.flips[0].trace.matched_rule_id.as_deref(), Some("all"));
        assert_eq!(out.flips[0].trace.rule_set_version, None);

        let sell = replay(
            &rows,
            &ReplayParams { live_rules: &live, draft_rules: &draft, filter: FlipFilter::WouldSell, offset: 0, limit: 50 },
        );
        assert_eq!(sell.flips_total, 1);
        let paged =
            replay(&rows, &ReplayParams { live_rules: &live, draft_rules: &draft, filter: FlipFilter::All, offset: 1, limit: 1 });
        assert_eq!(paged.flips.len(), 1);
        assert_eq!(rows[paged.flips[0].row].request_id, 4);
    }

    #[test]
    fn reject_all_flags_wasted_and_lost_sales() {
        let rows = fixture();
        let draft = vec![rule("none", RuleAction::AutoReject, vec![])];
        let out = replay(
            &rows,
            &ReplayParams { live_rules: &[], draft_rules: &draft, filter: FlipFilter::Wasted, offset: 0, limit: 50 },
        );
        assert_eq!(out.after.approved, 0);
        assert_eq!(out.after.roi_bps(), None);
        assert_eq!(out.after.posted_rate_bps(), None);
        assert_eq!(out.flips_total, 1);
        assert_eq!(rows[out.flips[0].row].request_id, 3);
        assert_eq!(out.flips[0].outcome.wasted_cost_cents, 1_000);
    }

    #[test]
    fn weekly_groups_by_monday() {
        let rows = fixture();
        let out =
            replay(&rows, &ReplayParams { live_rules: &[], draft_rules: &[], filter: FlipFilter::All, offset: 0, limit: 50 });
        let weeks: Vec<String> = out.weekly.iter().map(|w| w.week_start.to_string()).collect();
        // 2026-11-02 is a Monday; days 2,3 -> 11-02; 9,10 -> 11-09
        assert_eq!(weeks, vec!["2026-11-02", "2026-11-09"]);
        assert_eq!(out.weekly[1].before_roi_bps, Some(0));
    }

    #[test]
    fn changed_by_draft_on_flip_trace() {
        let rows = fixture();
        let live = vec![rule("p", RuleAction::AutoApprove, vec![cond(F::Followers, O::Gte, 10_000)])];
        let draft = vec![rule("p", RuleAction::AutoApprove, vec![cond(F::Followers, O::Gte, 1_000)])];
        let out = replay(
            &rows,
            &ReplayParams { live_rules: &live, draft_rules: &draft, filter: FlipFilter::All, offset: 0, limit: 50 },
        );
        assert!(out.flips_total >= 1);
        assert_eq!(out.flips[0].trace.conditions[0].changed_by_draft, Some(true));
    }
}
