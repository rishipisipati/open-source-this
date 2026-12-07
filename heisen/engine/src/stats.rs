//! Flip rate and its Wilson score interval.

/// z for a two-sided 95% interval.
const Z95: f64 = 1.96;

/// Fraction of transitions between consecutive non-skipped results that changed outcome.
pub fn flip_rate(flips: u32, transitions: u32) -> f64 {
    if transitions == 0 {
        0.0
    } else {
        f64::from(flips) / f64::from(transitions)
    }
}

/// Wilson score 95% interval for `successes` out of `trials`.
///
/// Returns `(0.0, 1.0)` when there are no trials: with no data every rate is possible.
pub fn wilson_interval(successes: u32, trials: u32) -> (f64, f64) {
    if trials == 0 {
        return (0.0, 1.0);
    }
    let n = f64::from(trials);
    let p = f64::from(successes.min(trials)) / n;
    let z2 = Z95 * Z95;
    let denom = 1.0 + z2 / n;
    let center = (p + z2 / (2.0 * n)) / denom;
    let margin = Z95 * (p * (1.0 - p) / n + z2 / (4.0 * n * n)).sqrt() / denom;
    ((center - margin).max(0.0), (center + margin).min(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn flip_rate_handles_zero_transitions() {
        assert_eq!(flip_rate(0, 0), 0.0);
        assert!(close(flip_rate(7, 50), 0.14));
    }

    #[test]
    fn wilson_matches_reference_values() {
        // Reference: 7/50 -> [0.0695, 0.2619] (Wilson, z = 1.96).
        let (lo, hi) = wilson_interval(7, 50);
        assert!(close(lo, 0.0695), "{lo}");
        assert!(close(hi, 0.2619), "{hi}");
        // 0/10 -> [0, 0.2775]
        let (lo, hi) = wilson_interval(0, 10);
        assert_eq!(lo, 0.0);
        assert!(close(hi, 0.2775), "{hi}");
        // 10/10 -> [0.7225, 1]
        let (lo, hi) = wilson_interval(10, 10);
        assert!(close(lo, 0.7225), "{lo}");
        assert_eq!(hi, 1.0);
    }

    #[test]
    fn wilson_without_trials_is_uninformative() {
        assert_eq!(wilson_interval(0, 0), (0.0, 1.0));
    }

    #[test]
    fn wilson_interval_contains_point_estimate() {
        for (k, n) in [(1, 3), (5, 100), (49, 50), (0, 1)] {
            let (lo, hi) = wilson_interval(k, n);
            let p = flip_rate(k, n);
            assert!(lo <= p && p <= hi, "{k}/{n}");
        }
    }
}
