//! Auto-suggest grouping: pair up to two nearby tanks of the same product into one load.

use super::geo::{haversine_m, LatLon};

#[derive(Debug, Clone)]
pub struct Needy {
    pub tank_id: i64,
    pub site_id: i64,
    pub product_id: i64,
    pub pos: LatLon,
    pub gallons: i32,
    /// Minutes until the tank reaches safety (smaller = more urgent); None = beyond horizon.
    pub urgency_minutes: Option<i32>,
}

/// Greedy grouping: most urgent first; each tank is paired with the nearest unused tank of the
/// same product whose combined volume fits `max_gal` and lies within `max_pair_m` straight-line.
/// Returns groups of indices into `needy`, the more urgent tank first.
pub fn group(needy: &[Needy], max_gal: i32, max_pair_m: i64) -> Vec<Vec<usize>> {
    let mut order: Vec<usize> = (0..needy.len()).collect();
    order.sort_by_key(|&i| (needy[i].urgency_minutes.unwrap_or(i32::MAX), needy[i].tank_id));
    let mut used = vec![false; needy.len()];
    let mut groups = Vec::new();
    for &i in &order {
        if used[i] {
            continue;
        }
        used[i] = true;
        let a = &needy[i];
        let partner = order
            .iter()
            .copied()
            .filter(|&j| !used[j])
            .filter(|&j| {
                let b = &needy[j];
                b.product_id == a.product_id && b.site_id != a.site_id && a.gallons + b.gallons <= max_gal
            })
            .map(|j| (haversine_m(a.pos, needy[j].pos), j))
            .filter(|(d, _)| *d <= max_pair_m)
            .min();
        match partner {
            Some((_, j)) => {
                used[j] = true;
                groups.push(vec![i, j]);
            }
            None => groups.push(vec![i]),
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(tank: i64, product: i64, lat: f64, gal: i32, urg: Option<i32>) -> Needy {
        Needy { tank_id: tank, site_id: tank, product_id: product, pos: LatLon { lat, lon: -87.0 }, gallons: gal, urgency_minutes: urg }
    }

    #[test]
    fn pairs_nearby_small_drops_of_same_product() {
        let v = vec![
            n(1, 2, 41.00, 3_600, Some(100)),
            n(2, 2, 41.05, 3_600, Some(500)),
            n(3, 1, 41.01, 9_000, Some(50)),
            n(4, 2, 42.50, 3_600, Some(200)),
        ];
        let g = group(&v, 9_000, 40_000);
        assert_eq!(g, vec![vec![2], vec![0, 1], vec![3]]);
    }

    #[test]
    fn does_not_exceed_truck_volume() {
        let v = vec![n(1, 1, 41.0, 5_400, Some(1)), n(2, 1, 41.0001, 5_400, Some(2))];
        assert_eq!(group(&v, 9_000, 40_000), vec![vec![0], vec![1]]);
    }
}
