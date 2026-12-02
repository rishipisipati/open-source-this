//! Attribution and per-creator ROI metrics (ADR §5). Pure.

use chrono::{DateTime, Duration, Utc};

use super::money::ratio_bps;

pub const ATTRIBUTION_WINDOW_DAYS: i64 = 30;

/// An order counts toward ROI iff its video came from a sample and
/// `shipped_at <= ordered_at < shipped_at + 30 d`.
pub fn is_attributed(sample_shipped_at: Option<DateTime<Utc>>, ordered_at: DateTime<Utc>) -> bool {
    match sample_shipped_at {
        Some(s) => s <= ordered_at && ordered_at < s + Duration::days(ATTRIBUTION_WINDOW_DAYS),
        None => false,
    }
}

/// A sample is closed when it shipped and either has a video or shipped >= 30 days before `now`.
pub fn is_closed(shipped_at: Option<DateTime<Utc>>, posted: bool, now: DateTime<Utc>) -> bool {
    match shipped_at {
        Some(s) => posted || s < now - Duration::days(ATTRIBUTION_WINDOW_DAYS),
        None => false,
    }
}

/// Posted rate over closed samples: closed with >= 1 video / closed. None without closed samples.
pub fn posted_rate_bps(closed: i64, closed_posted: i64) -> Option<i32> {
    ratio_bps(closed_posted, closed)
}

/// ROI = attributed GMV / cost. None when cost is 0.
pub fn roi_bps(attributed_gmv_cents: i64, cost_cents: i64) -> Option<i32> {
    ratio_bps(attributed_gmv_cents, cost_cents)
}

/// A cost or value event in a creator's history.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoiEvent {
    /// Sample shipped: COGS + shipping.
    Shipped { at: DateTime<Utc>, cost_cents: i64 },
    /// Attributed order: GMV and the commission it costs.
    Order { at: DateTime<Utc>, gmv_cents: i64, commission_cents: i64 },
}

impl RoiEvent {
    fn at(&self) -> DateTime<Utc> {
        match *self {
            Self::Shipped { at, .. } | Self::Order { at, .. } => at,
        }
    }
}

/// Days from first ship until cumulative attributed GMV >= cumulative cost; None if not reached.
pub fn payback_days(events: &[RoiEvent]) -> Option<i32> {
    let mut ev: Vec<RoiEvent> = events.to_vec();
    // stable: ships before orders at the same instant (cost is incurred first)
    ev.sort_by_key(|e| (e.at(), matches!(e, RoiEvent::Order { .. })));
    let first_ship = ev.iter().find_map(|e| match e {
        RoiEvent::Shipped { at, .. } => Some(*at),
        RoiEvent::Order { .. } => None,
    })?;
    let (mut cost, mut gmv) = (0i64, 0i64);
    for e in &ev {
        match *e {
            RoiEvent::Shipped { cost_cents, .. } => cost += cost_cents,
            RoiEvent::Order { at, gmv_cents, commission_cents } => {
                cost += commission_cents;
                gmv += gmv_cents;
                if cost > 0 && gmv >= cost && at >= first_ship {
                    return i32::try_from((at - first_ship).num_days()).ok();
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn t(day: u32, h: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 10, day, h, 0, 0).single().unwrap_or_default()
    }

    #[test]
    fn attribution_window_is_half_open() {
        let s = t(1, 14);
        assert!(is_attributed(Some(s), s));
        assert!(is_attributed(Some(s), s + Duration::days(30) - Duration::seconds(1)));
        assert!(!is_attributed(Some(s), s + Duration::days(30)));
        assert!(!is_attributed(Some(s), s - Duration::seconds(1)));
        assert!(!is_attributed(None, s));
    }

    #[test]
    fn closed_samples() {
        let now = t(31, 1);
        assert!(is_closed(Some(t(1, 0)), false, now));
        assert!(!is_closed(Some(t(2, 0)), false, now));
        assert!(is_closed(Some(t(20, 0)), true, now));
        assert!(!is_closed(None, true, now));
    }

    #[test]
    fn payback_counts_days_from_first_ship() {
        let ev = vec![
            RoiEvent::Order { at: t(10, 9), gmv_cents: 1_000, commission_cents: 100 },
            RoiEvent::Shipped { at: t(1, 14), cost_cents: 1_500 },
            RoiEvent::Order { at: t(5, 9), gmv_cents: 1_000, commission_cents: 100 },
        ];
        // after day-5 order: cost 1600, gmv 1000; after day-10 order: cost 1700, gmv 2000 -> 8 days 19h -> 8
        assert_eq!(payback_days(&ev), Some(8));
        assert_eq!(payback_days(&ev[..2]), None);
        assert_eq!(payback_days(&[]), None);
    }

    #[test]
    fn roi_and_rates() {
        assert_eq!(roi_bps(214_000, 8_240), Some(259_709));
        assert_eq!(roi_bps(0, 3_100), Some(0));
        assert_eq!(roi_bps(10, 0), None);
        assert_eq!(posted_rate_bps(4, 3), Some(7_500));
        assert_eq!(posted_rate_bps(0, 0), None);
    }
}
