//! Runout projection and reorder window.
//!
//! The projection integrates the hourly-of-day sales forecast minute by minute in exact
//! integer units of 1/60 gallon (a rate of `r` gal/h consumes exactly `r` units per minute),
//! starting at the latest reading and adding deliveries at their arrival minute (capped at
//! capacity). No floats.

use chrono::{DateTime, Duration, DurationRound, Timelike, Utc};

use super::money::div_round;
use super::{minutes_between, PlanSettings, HORIZON_HOURS};
use crate::model::{ReorderWindow, Severity};

pub type Rates = [i32; 24];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TankParams {
    pub capacity_gal: i32,
    pub safety_gal: i32,
    pub target_drop_gal: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Delivery {
    pub at: DateTime<Utc>,
    pub gallons: i32,
}

/// Longest curve we will integrate (bounds memory if a reading is very old).
const MAX_MINUTES: i64 = 14 * 24 * 60;

/// Per-minute level curve in 1/60 gallon units.
#[derive(Debug, Clone)]
pub struct Curve {
    start: DateTime<Utc>,
    level60: Vec<i64>,
}

fn floor_minute(t: DateTime<Utc>) -> DateTime<Utc> {
    t.duration_trunc(Duration::minutes(1)).unwrap_or(t)
}

/// Minute index of `t` relative to `start`, rounding up partial minutes.
fn ceil_index(start: DateTime<Utc>, t: DateTime<Utc>) -> i64 {
    let secs = (t - start).num_seconds();
    if secs <= 0 {
        0
    } else {
        (secs + 59) / 60
    }
}

impl Curve {
    /// Integrate from `reading_at` (level `reading_gal`) until `until`.
    pub fn simulate(
        params: TankParams,
        reading_at: DateTime<Utc>,
        reading_gal: i32,
        rates: &Rates,
        deliveries: &[Delivery],
        until: DateTime<Utc>,
    ) -> Curve {
        let start = floor_minute(reading_at);
        let n = ceil_index(start, until).clamp(0, MAX_MINUTES);
        let n_us = usize::try_from(n).unwrap_or(0);
        let cap60 = i64::from(params.capacity_gal) * 60;
        let mut adds = vec![0i64; n_us + 1];
        for d in deliveries {
            if d.at <= reading_at || d.gallons <= 0 {
                continue;
            }
            let idx = ceil_index(start, d.at);
            if let Ok(i) = usize::try_from(idx) {
                if i >= 1 && i <= n_us {
                    adds[i] += i64::from(d.gallons) * 60;
                }
            }
        }
        let mut level60 = Vec::with_capacity(n_us + 1);
        let mut lvl = (i64::from(reading_gal) * 60).clamp(0, cap60);
        level60.push(lvl);
        let mut t = start;
        for add in adds.iter().skip(1) {
            let hour = usize::try_from(t.hour()).unwrap_or(0) % 24;
            let rate = i64::from(rates[hour].max(0));
            lvl = (lvl - rate).max(0);
            if *add > 0 {
                lvl = (lvl + add).min(cap60);
            }
            level60.push(lvl);
            t += Duration::minutes(1);
        }
        Curve { start, level60 }
    }

    fn index_of(&self, t: DateTime<Utc>) -> usize {
        let m = (t - self.start).num_seconds().div_euclid(60);
        let max = self.level60.len().saturating_sub(1);
        usize::try_from(m.max(0)).unwrap_or(0).min(max)
    }

    pub fn end(&self) -> DateTime<Utc> {
        let len = i64::try_from(self.level60.len()).unwrap_or(1);
        self.start + Duration::minutes(len - 1)
    }

    /// Gallons (floored) at `t`; clamped to the curve's range.
    pub fn gallons_at(&self, t: DateTime<Utc>) -> i32 {
        let v = self.level60.get(self.index_of(t)).copied().unwrap_or(0) / 60;
        i32::try_from(v).unwrap_or(0)
    }

    /// First minute at or after `from` where the level is <= `threshold_gal`; None if never
    /// within the curve. A threshold of 0 means "dry".
    pub fn first_at_or_below(&self, threshold_gal: i32, from: DateTime<Utc>) -> Option<DateTime<Utc>> {
        let th = i64::from(threshold_gal) * 60;
        let from_idx = usize::try_from(ceil_index(self.start, from)).unwrap_or(0);
        self.level60
            .iter()
            .enumerate()
            .skip(from_idx)
            .find(|(_, &l)| l <= th)
            .map(|(i, _)| self.start + Duration::minutes(i64::try_from(i).unwrap_or(0)))
    }
}

/// Everything the inventory screens and evaluate need about one tank at sim now.
#[derive(Debug, Clone)]
pub struct TankProjection {
    pub now: DateTime<Utc>,
    pub reading_at: DateTime<Utc>,
    pub reading_gal: i32,
    pub gallons_now: i32,
    pub runout_at: Option<DateTime<Utc>>,
    pub safety_at: Option<DateTime<Utc>>,
    pub window: ReorderWindow,
    /// Hourly projected gallons at now+1h .. now+24h.
    pub forecast: Vec<i32>,
    pub avg_rate_gal_per_hour: i32,
    pub curve: Curve,
}

impl TankProjection {
    pub fn minutes_to_runout(&self) -> Option<i32> {
        self.runout_at.map(|t| minutes_between(self.now, t).max(0))
    }
    pub fn minutes_to_safety(&self) -> Option<i32> {
        self.safety_at.map(|t| minutes_between(self.now, t).max(0))
    }
}

/// Project a tank from its latest reading. `extend_until` lets evaluate integrate past the
/// 24 h horizon (runout/window answers are still limited to the horizon).
pub fn project(
    params: TankParams,
    reading_at: DateTime<Utc>,
    reading_gal: i32,
    rates: &Rates,
    deliveries: &[Delivery],
    now: DateTime<Utc>,
    extend_until: Option<DateTime<Utc>>,
) -> TankProjection {
    let horizon = now + Duration::hours(HORIZON_HOURS);
    let until = extend_until.map_or(horizon, |e| e.max(horizon));
    let curve = Curve::simulate(params, reading_at, reading_gal, rates, deliveries, until);
    let gallons_now = curve.gallons_at(now);
    let within = |t: Option<DateTime<Utc>>| t.filter(|t| *t <= horizon);
    let runout_at = within(curve.first_at_or_below(0, now));
    let safety_at = within(curve.first_at_or_below(params.safety_gal, now));
    let open_level = params.capacity_gal - params.target_drop_gal;
    let opens_at = within(curve.first_at_or_below(open_level, now));
    let closes_at = opens_at.and_then(|o| within(curve.first_at_or_below(params.safety_gal, o)));
    let window = ReorderWindow {
        opens_at,
        closes_at,
        open_now: gallons_now <= open_level,
    };
    let forecast = (1..=HORIZON_HOURS)
        .map(|h| curve.gallons_at(now + Duration::hours(h)))
        .collect();
    let total: i64 = rates.iter().map(|r| i64::from(*r)).sum();
    let avg = i32::try_from(div_round(i128::from(total), 24)).unwrap_or(0);
    TankProjection {
        now,
        reading_at,
        reading_gal,
        gallons_now,
        runout_at,
        safety_at,
        window,
        forecast,
        avg_rate_gal_per_hour: avg,
        curve,
    }
}

/// Inventory severity: red if runout < `inventory_red_minutes` or already below safety;
/// amber if the reorder window is open or runout falls inside the 24 h horizon; else green.
/// A tank with no reading is amber (needs attention, nothing to project).
pub fn severity(p: Option<&TankProjection>, params: TankParams, s: &PlanSettings) -> Severity {
    let Some(p) = p else { return Severity::Amber };
    let red_by_time = p.minutes_to_runout().is_some_and(|m| m < s.inventory_red_minutes);
    if p.gallons_now < params.safety_gal || red_by_time {
        Severity::Red
    } else if p.window.open_now || p.runout_at.is_some() {
        Severity::Amber
    } else {
        Severity::Green
    }
}

/// Percent full, 0..=100, rounded half up.
pub fn fill_pct(gallons: i32, capacity: i32) -> i32 {
    if capacity <= 0 {
        return 0;
    }
    let v = div_round(i128::from(gallons.max(0)) * 100, i128::from(capacity));
    i32::try_from(v).unwrap_or(0).clamp(0, 100)
}

/// Hourly history (oldest first) of the last `hours` hourly marks ending at the hour of `now`:
/// each value is the latest reading at or before that mark. Marks before the first reading
/// are skipped. `readings` must be sorted by time ascending.
pub fn hourly_history(readings: &[(DateTime<Utc>, i32)], now: DateTime<Utc>, hours: i64) -> Vec<i32> {
    let end = now.duration_trunc(Duration::hours(1)).unwrap_or(now);
    let mut out = Vec::with_capacity(usize::try_from(hours).unwrap_or(0));
    let mut idx = 0usize;
    let mut last: Option<i32> = None;
    for k in (0..hours).rev() {
        let mark = end - Duration::hours(k);
        while idx < readings.len() && readings[idx].0 <= mark {
            last = Some(readings[idx].1);
            idx += 1;
        }
        if let Some(v) = last {
            out.push(v);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).map(|d| d.with_timezone(&Utc)).unwrap()
    }
    const P: TankParams = TankParams { capacity_gal: 12_000, safety_gal: 2_400, target_drop_gal: 9_000 };

    #[test]
    fn flat_rate_runout_and_window() {
        let now = ts("2026-11-23T06:00:00Z");
        let rates = [600; 24]; // 10 gal/min
        let p = project(P, now, 3_150, &rates, &[], now, None);
        assert_eq!(p.gallons_now, 3_150);
        // 3150 / 10 = 315 min to dry
        assert_eq!(p.minutes_to_runout(), Some(315));
        // (3150 - 2400) / 10 = 75 min to safety
        assert_eq!(p.minutes_to_safety(), Some(75));
        assert!(!p.window.open_now); // 3150 > 12000 - 9000
        assert_eq!(p.window.opens_at, Some(ts("2026-11-23T06:15:00Z")));
        assert_eq!(p.window.closes_at, Some(ts("2026-11-23T07:15:00Z")));
        assert_eq!(p.avg_rate_gal_per_hour, 600);
        assert_eq!(p.forecast[0], 2_550);
        assert_eq!(p.forecast[23], 0);
        let s = PlanSettings::default();
        assert_eq!(severity(Some(&p), P, &s), Severity::Red);
    }

    #[test]
    fn hourly_profile_is_integrated_per_hour() {
        let now = ts("2026-11-23T06:00:00Z");
        let mut rates = [0; 24];
        rates[6] = 1_200;
        rates[7] = 60;
        let p = project(P, now, 10_000, &rates, &[], now, None);
        assert_eq!(p.curve.gallons_at(ts("2026-11-23T06:30:00Z")), 9_400);
        assert_eq!(p.forecast[0], 8_800);
        assert_eq!(p.forecast[1], 8_740);
        // Window opens when level <= 3000: never with these rates (only 1260 gal/day).
        assert_eq!(p.window.opens_at, None);
        assert!(!p.window.open_now);
        assert_eq!(p.runout_at, None);
        assert_eq!(severity(Some(&p), P, &PlanSettings::default()), Severity::Green);
    }

    #[test]
    fn deliveries_raise_level_capped_at_capacity() {
        let now = ts("2026-11-23T06:00:00Z");
        let rates = [600; 24];
        let d = [Delivery { at: ts("2026-11-23T07:00:00Z"), gallons: 20_000 }];
        let p = project(P, now, 3_000, &rates, &d, now, None);
        assert_eq!(p.curve.gallons_at(ts("2026-11-23T07:00:00Z")), 12_000);
        assert_eq!(p.curve.gallons_at(ts("2026-11-23T08:00:00Z")), 11_400);
        // runout = 07:00 + 1200 min = next day 03:00
        assert_eq!(p.runout_at, Some(ts("2026-11-24T03:00:00Z")));
        // Deliveries before the reading are already reflected and ignored.
        let old = [Delivery { at: ts("2026-11-23T05:00:00Z"), gallons: 5_000 }];
        let q = project(P, now, 3_000, &rates, &old, now, None);
        assert_eq!(q.gallons_now, 3_000);
    }

    #[test]
    fn reading_before_now_is_drawn_down_to_now() {
        let now = ts("2026-11-23T06:00:00Z");
        let p = project(P, ts("2026-11-23T05:00:00Z"), 8_000, &[600; 24], &[], now, None);
        assert_eq!(p.gallons_now, 7_400);
    }

    #[test]
    fn already_dry_and_below_safety() {
        let now = ts("2026-11-23T06:00:00Z");
        let p = project(P, now, 0, &[100; 24], &[], now, None);
        assert_eq!(p.runout_at, Some(now));
        assert_eq!(p.minutes_to_runout(), Some(0));
        assert_eq!(severity(Some(&p), P, &PlanSettings::default()), Severity::Red);
    }

    #[test]
    fn amber_when_window_open_but_far_from_runout() {
        let now = ts("2026-11-23T06:00:00Z");
        let p = project(P, now, 2_900, &[100; 24], &[], now, None);
        // 2900 gal at 100/h = 29 h to runout: beyond the horizon
        assert_eq!(p.runout_at, None);
        assert!(p.window.open_now);
        assert_eq!(severity(Some(&p), P, &PlanSettings::default()), Severity::Amber);
        assert_eq!(severity(None, P, &PlanSettings::default()), Severity::Amber);
    }

    #[test]
    fn fill_and_history() {
        assert_eq!(fill_pct(3_150, 12_000), 26);
        assert_eq!(fill_pct(13_000, 12_000), 100);
        assert_eq!(fill_pct(1, 0), 0);
        let now = ts("2026-11-23T06:00:00Z");
        let r = vec![
            (ts("2026-11-23T04:00:00Z"), 5_000),
            (ts("2026-11-23T05:00:00Z"), 4_800),
            (ts("2026-11-23T05:20:00Z"), 9_000),
            (ts("2026-11-23T06:00:00Z"), 8_700),
        ];
        assert_eq!(hourly_history(&r, now, 4), vec![5_000, 4_800, 8_700]);
    }
}
