//! Elusion test arithmetic: Wilson 95% interval, estimated missed documents, recall range, and the
//! seeded simple random sample.

use rand_chacha::rand_core::{RngCore, SeedableRng};
use rand_chacha::ChaCha8Rng;

pub const Z: f64 = 1.96;

/// Wilson score interval for x successes out of n.
pub fn wilson(x: u64, n: u64, z: f64) -> (f64, f64) {
    if n == 0 {
        return (0.0, 1.0);
    }
    let n = n as f64;
    let p = x as f64 / n;
    let z2 = z * z;
    let denom = 1.0 + z2 / n;
    let centre = p + z2 / (2.0 * n);
    let half = z * (p * (1.0 - p) / n + z2 / (4.0 * n * n)).sqrt();
    (
        ((centre - half) / denom).max(0.0),
        ((centre + half) / denom).min(1.0),
    )
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ElusionResult {
    pub z: f64,
    pub elusion_rate: f64,
    pub ci_low: f64,
    pub ci_high: f64,
    pub est_missed: i64,
    pub est_missed_low: i64,
    pub est_missed_high: i64,
    pub recall_point: f64,
    pub recall_low: f64,
    pub recall_high: f64,
    pub formula: String,
}

fn recall(r: f64, missed: f64) -> f64 {
    if r + missed == 0.0 {
        1.0
    } else {
        r / (r + missed)
    }
}

/// N = null set, n = sample size, x = hits in sample, r = coded responsive at creation.
pub fn result(null_set: u64, n: u64, x: u64, r: u64) -> ElusionResult {
    let p = if n == 0 { 0.0 } else { x as f64 / n as f64 };
    let (lo, hi) = wilson(x, n, Z);
    let nn = null_set as f64;
    let missed = (nn * p).round();
    let (mlo, mhi) = ((nn * lo).round(), (nn * hi).round());
    let rf = r as f64;
    ElusionResult {
        z: Z,
        elusion_rate: p,
        ci_low: lo,
        ci_high: hi,
        est_missed: missed as i64,
        est_missed_low: mlo as i64,
        est_missed_high: mhi as i64,
        recall_point: recall(rf, missed),
        recall_low: recall(rf, mhi),
        recall_high: recall(rf, mlo),
        formula: format!(
            "p = x/n = {x}/{n} = {:.3}%; Wilson 95% (z = 1.96): {:.3}%–{:.3}%; missed = N·p = {null_set}·p ≈ {} ({}–{}); recall = R/(R+missed) = {r}/({r}+{}) = {:.1}% ({:.1}%–{:.1}%)",
            p * 100.0,
            lo * 100.0,
            hi * 100.0,
            missed,
            mlo,
            mhi,
            missed,
            recall(rf, missed) * 100.0,
            recall(rf, mhi) * 100.0,
            recall(rf, mlo) * 100.0
        ),
    }
}

/// Simple random sample of `n` distinct items (partial Fisher-Yates, ChaCha8 seeded), in draw order.
pub fn sample<T: Clone>(items: &[T], n: usize, seed: u64) -> Vec<T> {
    let mut idx: Vec<usize> = (0..items.len()).collect();
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let n = n.min(items.len());
    for i in 0..n {
        let span = (idx.len() - i) as u64;
        let j = i + (rng.next_u64() % span) as usize;
        idx.swap(i, j);
    }
    idx[..n].iter().map(|&i| items[i].clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_values() {
        let r = result(15204, 385, 7, 2190);
        assert!((r.elusion_rate * 100.0 - 1.818).abs() < 0.001);
        assert!((r.ci_low * 100.0 - 0.883).abs() < 0.001, "{}", r.ci_low);
        assert!((r.ci_high * 100.0 - 3.705).abs() < 0.001, "{}", r.ci_high);
        assert_eq!((r.est_missed_low, r.est_missed_high), (134, 563));
        assert!(
            (r.recall_low * 100.0 - 79.5).abs() < 0.05,
            "{}",
            r.recall_low
        );
        assert!(
            (r.recall_high * 100.0 - 94.2).abs() < 0.05,
            "{}",
            r.recall_high
        );
    }

    #[test]
    fn zero_hits_and_sampling() {
        let (lo, hi) = wilson(0, 100, Z);
        assert_eq!(lo, 0.0);
        assert!(hi > 0.03 && hi < 0.04);
        let items: Vec<i64> = (1..=1000).collect();
        let a = sample(&items, 50, 7);
        assert_eq!(a, sample(&items, 50, 7));
        let mut d = a.clone();
        d.sort_unstable();
        d.dedup();
        assert_eq!(d.len(), 50);
        assert_ne!(a, sample(&items, 50, 8));
    }
}
