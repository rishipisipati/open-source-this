//! Travel-time model: `route_m = round(haversine * 1.3)`; walk 80 m/min; transit legs over 1 km
//! take `8 + ceil(route_m / 333)` minutes with a 400 m access walk (ADR "Travel-time model").

use super::{Mode, Place};

const EARTH_R_M: f64 = 6_371_008.8;
pub const DETOUR: f64 = 1.3;
pub const WALK_M_PER_MIN: i32 = 80;
pub const TRANSIT_M_PER_MIN: i32 = 333;
pub const TRANSIT_OVERHEAD_MIN: i32 = 8;
pub const TRANSIT_ACCESS_WALK_M: i32 = 400;
pub const TRANSIT_MIN_ROUTE_M: i32 = 1000;

/// Great-circle distance in metres.
pub fn haversine_m(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let (p1, p2) = (lat1.to_radians(), lat2.to_radians());
    let dp = (lat2 - lat1).to_radians();
    let dl = (lon2 - lon1).to_radians();
    let a = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    2.0 * EARTH_R_M * a.sqrt().min(1.0).asin()
}

pub fn straight_m(a: &Place, b: &Place) -> i32 {
    haversine_m(a.lat, a.lon, b.lat, b.lon).round() as i32
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Leg {
    /// Mode actually used (short transit legs are walked).
    pub walked: bool,
    pub minutes: i32,
    pub distance_m: i32,
    pub walk_m: i32,
}

impl Leg {
    pub fn mode(&self) -> Mode {
        if self.walked {
            Mode::Walk
        } else {
            Mode::Transit
        }
    }
}

fn ceil_div(a: i32, b: i32) -> i32 {
    (a + b - 1) / b
}

/// One leg between two coordinates for the trip's mode.
pub fn leg(lat1: f64, lon1: f64, lat2: f64, lon2: f64, mode: Mode) -> Leg {
    let route_m = (haversine_m(lat1, lon1, lat2, lon2) * DETOUR).round() as i32;
    let walk = Leg { walked: true, minutes: ceil_div(route_m, WALK_M_PER_MIN), distance_m: route_m, walk_m: route_m };
    match mode {
        Mode::Walk => walk,
        Mode::Transit if route_m <= TRANSIT_MIN_ROUTE_M => walk,
        Mode::Transit => Leg {
            walked: false,
            minutes: TRANSIT_OVERHEAD_MIN + ceil_div(route_m, TRANSIT_M_PER_MIN),
            distance_m: route_m,
            walk_m: TRANSIT_ACCESS_WALK_M,
        },
    }
}

/// Precomputed legs between `n` points plus the stay (index `n`).
#[derive(Debug, Clone)]
pub struct LegMatrix {
    n: usize,
    legs: Vec<Leg>,
}

impl LegMatrix {
    pub fn new(points: &[Place], stay: Option<&Place>, mode: Mode) -> LegMatrix {
        let n = points.len();
        let coord = |i: usize| -> Option<(f64, f64)> {
            if i < n {
                Some((points[i].lat, points[i].lon))
            } else {
                stay.map(|s| (s.lat, s.lon))
            }
        };
        let mut legs = vec![Leg::default(); (n + 1) * (n + 1)];
        for i in 0..=n {
            for j in 0..=n {
                if i == j {
                    continue;
                }
                if let (Some(a), Some(b)) = (coord(i), coord(j)) {
                    legs[i * (n + 1) + j] = leg(a.0, a.1, b.0, b.1, mode);
                }
            }
        }
        LegMatrix { n, legs }
    }

    /// Index of the stay.
    pub fn stay(&self) -> usize {
        self.n
    }

    pub fn get(&self, from: usize, to: usize) -> Leg {
        self.legs[from * (self.n + 1) + to]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn haversine_one_degree_lat() {
        let d = haversine_m(40.0, -70.0, 41.0, -70.0);
        assert!((d - 111_195.0).abs() < 50.0, "{d}");
    }

    #[test]
    fn walk_leg_uses_detour_and_ceil() {
        // ~1000 m straight north-south -> 1300 m route -> ceil(1300/80) = 17 min.
        let dlat = 1000.0 / 111_195.0;
        let l = leg(40.1, -70.0, 40.1 + dlat, -70.0, Mode::Walk);
        assert_eq!(l.distance_m, 1300);
        assert_eq!(l.minutes, 17);
        assert_eq!(l.walk_m, 1300);
        assert!(l.walked);
    }

    #[test]
    fn transit_short_legs_are_walked_long_legs_ride() {
        let dlat = 500.0 / 111_195.0;
        let short = leg(40.1, -70.0, 40.1 + dlat, -70.0, Mode::Transit);
        assert!(short.walked && short.distance_m == 650 && short.minutes == 9);
        let dlat = 5000.0 / 111_195.0;
        let long = leg(40.1, -70.0, 40.1 + dlat, -70.0, Mode::Transit);
        assert!(!long.walked);
        assert_eq!(long.distance_m, 6500);
        assert_eq!(long.minutes, 8 + 20); // ceil(6500/333) = 20
        assert_eq!(long.walk_m, 400);
    }

    #[test]
    fn matrix_without_stay_has_zero_stay_legs() {
        use crate::domain::testutil::place;
        use crate::domain::Kind;
        let pts = vec![place(1, Kind::Sight, 0.0, 0.0, &[], 0, 60), place(2, Kind::Sight, 800.0, 0.0, &[], 0, 60)];
        let m = LegMatrix::new(&pts, None, Mode::Walk);
        assert_eq!(m.get(0, m.stay()), Leg::default());
        assert!((1030..=1050).contains(&m.get(0, 1).distance_m));
        assert_eq!(m.get(0, 1), m.get(1, 0));
    }
}
