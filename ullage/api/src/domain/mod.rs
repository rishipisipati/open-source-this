//! Pure domain logic: no IO, no database, no clock. Every rule the planner sees
//! (runout projection, reorder window, landed cost, best buy, load evaluation,
//! simulator draw/price walk) lives here and is unit-tested with fixed inputs.

pub mod buy;
pub mod evaluate;
pub mod geo;
pub mod money;
pub mod projection;
pub mod rng;
pub mod split;
pub mod suggest;
pub mod trip;

use chrono::{DateTime, Duration, NaiveDate, TimeZone, Timelike, Utc};

/// Mirror of the `plan_settings` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanSettings {
    pub road_factor_milli: i32,
    pub freight_micros_per_gal_km: i64,
    pub avg_speed_kmh: i32,
    pub load_minutes: i32,
    pub unload_minutes: i32,
    pub legal_max_duty_minutes: i32,
    pub runout_amber_margin_minutes: i32,
    pub inventory_red_minutes: i32,
    pub shift_amber_pct: i32,
    pub landed_amber_delta_micros: i64,
    pub plan_window_start_hour_utc: i32,
}

impl Default for PlanSettings {
    fn default() -> Self {
        PlanSettings {
            road_factor_milli: 1250,
            freight_micros_per_gal_km: 729,
            avg_speed_kmh: 60,
            load_minutes: 30,
            unload_minutes: 45,
            legal_max_duty_minutes: 840,
            runout_amber_margin_minutes: 120,
            inventory_red_minutes: 720,
            shift_amber_pct: 85,
            landed_amber_delta_micros: 10_000,
            plan_window_start_hour_utc: 4,
        }
    }
}

/// Snap granularity of the dispatch board.
pub const SNAP_MINUTES: i32 = 15;
/// Projection horizon.
pub const HORIZON_HOURS: i64 = 24;

/// Plan window = [start hour UTC of the sim day, +24 h). Before the start hour the window
/// still belongs to the previous day.
pub fn plan_window(now: DateTime<Utc>, start_hour: i32) -> (DateTime<Utc>, DateTime<Utc>) {
    let hour = u32::try_from(start_hour.clamp(0, 23)).unwrap_or(0);
    let mut day = now.date_naive();
    if now.hour() < hour {
        day = day.pred_opt().unwrap_or(day);
    }
    let from = at_hour(day, hour);
    (from, from + Duration::hours(24))
}

/// Midnight-based UTC timestamp for a date and hour.
pub fn at_hour(day: NaiveDate, hour: u32) -> DateTime<Utc> {
    let naive = day.and_hms_opt(hour.min(23), 0, 0).unwrap_or_default();
    Utc.from_utc_datetime(&naive)
}

/// Sim "today" used for rack prices and contract validity.
pub fn sim_today(now: DateTime<Utc>) -> NaiveDate {
    now.date_naive()
}

/// Whole minutes between two instants (b - a), saturating into i32.
pub fn minutes_between(a: DateTime<Utc>, b: DateTime<Utc>) -> i32 {
    let m = (b - a).num_minutes();
    i32::try_from(m).unwrap_or(if m < 0 { i32::MIN } else { i32::MAX })
}

pub fn is_snapped(t: DateTime<Utc>) -> bool {
    t.second() == 0 && t.nanosecond() == 0 && t.minute().is_multiple_of(15)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).map(|d| d.with_timezone(&Utc)).unwrap()
    }

    #[test]
    fn plan_window_uses_start_hour() {
        let (f, t) = plan_window(ts("2026-11-23T06:00:00Z"), 4);
        assert_eq!(f, ts("2026-11-23T04:00:00Z"));
        assert_eq!(t, ts("2026-11-24T04:00:00Z"));
        let (f, _) = plan_window(ts("2026-11-24T03:00:00Z"), 4);
        assert_eq!(f, ts("2026-11-23T04:00:00Z"));
    }

    #[test]
    fn snap_check() {
        assert!(is_snapped(ts("2026-11-23T06:45:00Z")));
        assert!(!is_snapped(ts("2026-11-23T06:40:00Z")));
        assert!(!is_snapped(ts("2026-11-23T06:45:10Z")));
    }
}
