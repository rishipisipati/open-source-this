//! Straight-line distance and distance-based freight.

use super::money::{div_round, to_i64};
use super::PlanSettings;
use crate::model::FreightWhy;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LatLon {
    pub lat: f64,
    pub lon: f64,
}

/// Haversine great-circle distance, rounded to whole metres immediately (the one f64 step).
pub fn haversine_m(a: LatLon, b: LatLon) -> i64 {
    const R: f64 = 6_371_000.0;
    let (p1, p2) = (a.lat.to_radians(), b.lat.to_radians());
    let dp = (b.lat - a.lat).to_radians();
    let dl = (b.lon - a.lon).to_radians();
    let h = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    let c = 2.0 * h.sqrt().min(1.0).asin();
    (R * c).round() as i64
}

/// road_m = round(straight_m x road_factor_milli / 1000).
pub fn road_m(straight_m: i64, road_factor_milli: i32) -> i64 {
    to_i64(div_round(i128::from(straight_m) * i128::from(road_factor_milli), 1000))
}

/// freight_micros = round(road_m x rate / 1000) (rate is micros per gallon per km).
pub fn freight_micros(road_m: i64, rate_micros_per_gal_km: i64) -> i64 {
    to_i64(div_round(i128::from(road_m) * i128::from(rate_micros_per_gal_km), 1000))
}

/// Freight for the outbound route terminal -> stop 1 [-> stop 2]. Each leg is rounded to
/// road metres; the why panel shows the sums.
pub fn route_freight(terminal: LatLon, stops: &[LatLon], s: &PlanSettings) -> (FreightWhy, i64) {
    let mut straight = 0i64;
    let mut road = 0i64;
    let mut prev = terminal;
    for &p in stops {
        let leg = haversine_m(prev, p);
        straight += leg;
        road += road_m(leg, s.road_factor_milli);
        prev = p;
    }
    let why = FreightWhy {
        straight_m: straight,
        road_factor_milli: s.road_factor_milli,
        road_m: road,
        freight_rate_micros_per_gal_km: s.freight_micros_per_gal_km,
    };
    (why, freight_micros(road, s.freight_micros_per_gal_km))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn haversine_known_distance() {
        // One degree of latitude is ~111.195 km.
        let d = haversine_m(LatLon { lat: 41.0, lon: -87.0 }, LatLon { lat: 42.0, lon: -87.0 });
        assert!((111_100..111_300).contains(&d), "{d}");
        assert_eq!(haversine_m(LatLon { lat: 1.0, lon: 1.0 }, LatLon { lat: 1.0, lon: 1.0 }), 0);
    }

    #[test]
    fn road_and_freight() {
        assert_eq!(road_m(67_200, 1250), 84_000);
        // 84 km x 729 micros/gal/km = 61_236 micros/gal
        assert_eq!(freight_micros(84_000, 729), 61_236);
        assert_eq!(freight_micros(0, 729), 0);
    }

    #[test]
    fn route_sums_legs() {
        let s = PlanSettings::default();
        let t = LatLon { lat: 41.0, lon: -87.0 };
        let a = LatLon { lat: 41.1, lon: -87.0 };
        let b = LatLon { lat: 41.2, lon: -87.0 };
        let (one, f1) = route_freight(t, &[a], &s);
        let (two, f2) = route_freight(t, &[a, b], &s);
        assert!(two.straight_m > one.straight_m && f2 > f1);
        assert_eq!(one.road_m, road_m(one.straight_m, 1250));
        assert_eq!(f1, freight_micros(one.road_m, 729));
    }
}
