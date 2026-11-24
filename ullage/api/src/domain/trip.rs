//! Trip timing: terminal -> load -> drive -> unload per drop -> return to terminal.

use chrono::{DateTime, Duration, Utc};

use super::geo::{haversine_m, road_m, LatLon};
use super::PlanSettings;
use crate::model::{EvalTrip, LegKind, TripLeg};

#[derive(Debug, Clone, Copy)]
pub struct Stop {
    pub site_id: i64,
    pub pos: LatLon,
}

#[derive(Debug, Clone)]
pub struct Trip {
    pub start_at: DateTime<Utc>,
    pub end_at: DateTime<Utc>,
    pub duration_minutes: i32,
    pub legs: Vec<TripLeg>,
    /// Arrival (start of unload) per stop, in visit order.
    pub arrivals: Vec<DateTime<Utc>>,
}

impl Trip {
    pub fn to_eval(&self) -> EvalTrip {
        EvalTrip {
            start_at: self.start_at,
            end_at: self.end_at,
            duration_minutes: self.duration_minutes,
            legs: self.legs.clone(),
        }
    }
}

/// Driving minutes for `road_m` at `speed_kmh`, rounded up.
pub fn drive_minutes(road_m: i64, speed_kmh: i32) -> i32 {
    let per_min_m = i64::from(speed_kmh.max(1)) * 1000; // metres per hour
    let m = (road_m.max(0) * 60 + per_min_m - 1) / per_min_m;
    i32::try_from(m).unwrap_or(i32::MAX)
}

pub fn plan_trip(start_at: DateTime<Utc>, terminal: LatLon, stops: &[Stop], s: &PlanSettings) -> Trip {
    let mut legs = Vec::with_capacity(2 + stops.len() * 2);
    let mut arrivals = Vec::with_capacity(stops.len());
    let mut minutes: i32 = s.load_minutes;
    legs.push(TripLeg { kind: LegKind::Load, to_site_id: None, road_m: Some(0), minutes: s.load_minutes });
    let mut prev = terminal;
    for stop in stops {
        let r = road_m(haversine_m(prev, stop.pos), s.road_factor_milli);
        let dm = drive_minutes(r, s.avg_speed_kmh);
        legs.push(TripLeg { kind: LegKind::Drive, to_site_id: Some(stop.site_id), road_m: Some(r), minutes: dm });
        minutes = minutes.saturating_add(dm);
        arrivals.push(start_at + Duration::minutes(i64::from(minutes)));
        legs.push(TripLeg {
            kind: LegKind::Unload,
            to_site_id: Some(stop.site_id),
            road_m: None,
            minutes: s.unload_minutes,
        });
        minutes = minutes.saturating_add(s.unload_minutes);
        prev = stop.pos;
    }
    let r = road_m(haversine_m(prev, terminal), s.road_factor_milli);
    let dm = drive_minutes(r, s.avg_speed_kmh);
    legs.push(TripLeg { kind: LegKind::Return, to_site_id: None, road_m: Some(r), minutes: dm });
    minutes = minutes.saturating_add(dm);
    Trip {
        start_at,
        end_at: start_at + Duration::minutes(i64::from(minutes)),
        duration_minutes: minutes,
        legs,
        arrivals,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).map(|d| d.with_timezone(&Utc)).unwrap()
    }

    #[test]
    fn drive_minutes_round_up() {
        assert_eq!(drive_minutes(84_000, 60), 84);
        assert_eq!(drive_minutes(84_001, 60), 85);
        assert_eq!(drive_minutes(0, 60), 0);
    }

    #[test]
    fn single_drop_trip() {
        let s = PlanSettings::default();
        let t = LatLon { lat: 41.0, lon: -87.0 };
        let a = LatLon { lat: 41.5, lon: -87.0 };
        let trip = plan_trip(ts("2026-11-23T06:45:00Z"), t, &[Stop { site_id: 12, pos: a }], &s);
        assert_eq!(trip.legs.len(), 4);
        let drive = trip.legs[1].minutes;
        assert_eq!(trip.arrivals[0], ts("2026-11-23T06:45:00Z") + Duration::minutes(i64::from(30 + drive)));
        assert_eq!(trip.duration_minutes, 30 + drive + 45 + trip.legs[3].minutes);
        assert_eq!(trip.legs[1].road_m, trip.legs[3].road_m);
        assert_eq!(trip.end_at - trip.start_at, Duration::minutes(i64::from(trip.duration_minutes)));
    }

    #[test]
    fn two_drop_trip_visits_in_order() {
        let s = PlanSettings::default();
        let t = LatLon { lat: 41.0, lon: -87.0 };
        let stops = [
            Stop { site_id: 1, pos: LatLon { lat: 41.2, lon: -87.0 } },
            Stop { site_id: 2, pos: LatLon { lat: 41.3, lon: -87.0 } },
        ];
        let trip = plan_trip(ts("2026-11-23T06:00:00Z"), t, &stops, &s);
        assert_eq!(trip.legs.len(), 6);
        assert!(trip.arrivals[1] > trip.arrivals[0] + Duration::minutes(45));
        assert_eq!(trip.legs[3].to_site_id, Some(2));
    }
}
