//! Holdout uplift: p_treat - p_held with a 95% CI by Newcombe's hybrid score interval
//! (Wilson score per arm, combined; Newcombe 1998 method 10). ADR §3.

use serde::Serialize;

use super::round4;

const Z: f64 = 1.959_963_984_540_054;

/// Arms with fewer profiles than this get `sufficient_data = false`.
pub const MIN_ARM: i64 = 30;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Uplift {
    pub estimate: f64,
    pub ci_low: f64,
    pub ci_high: f64,
    pub confidence: f64,
    pub method: &'static str,
    pub sufficient_data: bool,
}

/// Wilson score interval for x successes out of n (n > 0).
pub fn wilson(x: i64, n: i64) -> (f64, f64) {
    #[allow(clippy::cast_precision_loss)]
    let (x, n) = (x as f64, n as f64);
    let p = x / n;
    let z2 = Z * Z;
    let denom = 1.0 + z2 / n;
    let centre = (p + z2 / (2.0 * n)) / denom;
    let half = Z * ((p * (1.0 - p) / n) + z2 / (4.0 * n * n)).sqrt() / denom;
    ((centre - half).max(0.0), (centre + half).min(1.0))
}

/// Rate rounded to 4 decimals; 0 for an empty arm.
pub fn rate(x: i64, n: i64) -> f64 {
    if n <= 0 {
        0.0
    } else {
        #[allow(clippy::cast_precision_loss)]
        round4(x as f64 / n as f64)
    }
}

/// Uplift of treat over held; None when an arm is empty.
pub fn uplift(treat_conv: i64, treat_n: i64, held_conv: i64, held_n: i64) -> Option<Uplift> {
    if treat_n <= 0 || held_n <= 0 {
        return None;
    }
    #[allow(clippy::cast_precision_loss)]
    let (p1, p2) = (treat_conv as f64 / treat_n as f64, held_conv as f64 / held_n as f64);
    let (l1, u1) = wilson(treat_conv, treat_n);
    let (l2, u2) = wilson(held_conv, held_n);
    let d = p1 - p2;
    let low = d - ((p1 - l1).powi(2) + (u2 - p2).powi(2)).sqrt();
    let high = d + ((u1 - p1).powi(2) + (p2 - l2).powi(2)).sqrt();
    Some(Uplift {
        estimate: round4(d),
        ci_low: round4(low),
        ci_high: round4(high),
        confidence: 0.95,
        method: "newcombe_wilson",
        sufficient_data: treat_n >= MIN_ARM && held_n >= MIN_ARM,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newcombe_reference_values() {
        // Newcombe (1998) table II example: 56/70 vs 48/80 -> 0.2000, CI 0.0524 to 0.3339.
        let u = uplift(56, 70, 48, 80).unwrap_or_else(|| panic!("some"));
        assert_eq!((u.estimate, u.ci_low, u.ci_high), (0.2, 0.0524, 0.3339));
        assert!(u.sufficient_data);
        // Boundary case 9/10 vs 3/10 -> 0.6, CI 0.1705 to 0.8090 (method 10).
        let u = uplift(9, 10, 3, 10).unwrap_or_else(|| panic!("some"));
        assert_eq!((u.ci_low, u.ci_high), (0.1705, 0.809));
        assert!(!u.sufficient_data);
        assert_eq!(uplift(1, 10, 0, 0), None);
        let (l, h) = wilson(0, 10);
        assert!(l == 0.0 && (h - 0.2775).abs() < 1e-4);
        assert_eq!(rate(1, 3), 0.3333);
    }
}
