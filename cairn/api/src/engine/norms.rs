//! Local norms and tiers (ADR §5). The SQL layer computes B, E, N with window functions;
//! these functions turn them into a percentile and a tier.

use super::Tier;
use serde::{Deserialize, Serialize};

/// PR = clamp(round(100·(B + 0.5·E)/N), 1, 99).
pub fn percentile(below: i64, equal: i64, n: i64) -> i32 {
    if n <= 0 {
        return 50;
    }
    let pr = (100.0 * (below as f64 + 0.5 * equal as f64) / n as f64).round();
    pr.clamp(1.0, 99.0) as i32
}

/// Percentile for a result that is not part of the live group (simulated): it counts itself.
pub fn percentile_outside(below: i64, equal: i64, n: i64) -> i32 {
    percentile(below, equal + 1, n + 1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Cuts {
    pub on_track_min: i16,
    pub watch_min: i16,
    pub support_min: i16,
}

impl Cuts {
    pub const DEFAULT: Cuts = Cuts { on_track_min: 40, watch_min: 25, support_min: 10 };

    pub fn is_valid(&self) -> bool {
        self.on_track_min <= 99
            && self.on_track_min > self.watch_min
            && self.watch_min > self.support_min
            && self.support_min >= 1
    }
}

pub fn tier(pr: i32, cuts: &Cuts) -> Tier {
    if pr >= cuts.on_track_min as i32 {
        Tier::OnTrack
    } else if pr >= cuts.watch_min as i32 {
        Tier::Watch
    } else if pr >= cuts.support_min as i32 {
        Tier::Support
    } else {
        Tier::Intensive
    }
}

/// Rank a set of CS values like the SQL window functions do; returns (B, E, N) per input.
pub fn rank_group(scores: &[i32]) -> Vec<(i64, i64, i64)> {
    let n = scores.len() as i64;
    scores
        .iter()
        .map(|&s| {
            let b = scores.iter().filter(|&&x| x < s).count() as i64;
            let e = scores.iter().filter(|&&x| x == s).count() as i64;
            (b, e, n)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentile_formula() {
        // lowest of 10 distinct: (0 + 0.5)/10 = 5
        assert_eq!(percentile(0, 1, 10), 5);
        assert_eq!(percentile(9, 1, 10), 95);
        assert_eq!(percentile(0, 1, 1), 50);
        assert_eq!(percentile(0, 1, 200), 1); // clamp low
        assert_eq!(percentile(199, 1, 200), 99); // 99.75 -> clamp
        // simulated result equal to 2 of 9 live scores, 3 below
        assert_eq!(percentile_outside(3, 2, 9), 45);
    }

    #[test]
    fn tiers_from_cuts() {
        let c = Cuts::DEFAULT;
        assert_eq!(tier(40, &c), Tier::OnTrack);
        assert_eq!(tier(39, &c), Tier::Watch);
        assert_eq!(tier(25, &c), Tier::Watch);
        assert_eq!(tier(24, &c), Tier::Support);
        assert_eq!(tier(10, &c), Tier::Support);
        assert_eq!(tier(9, &c), Tier::Intensive);
        assert!(c.is_valid());
        assert!(!Cuts { on_track_min: 25, watch_min: 25, support_min: 10 }.is_valid());
    }

    #[test]
    fn group_ranks() {
        let r = rank_group(&[400, 450, 450, 500]);
        assert_eq!(r[0], (0, 1, 4));
        assert_eq!(r[1], (1, 2, 4));
        assert_eq!(r[3], (3, 1, 4));
    }
}
