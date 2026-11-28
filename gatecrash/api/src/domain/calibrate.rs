//! Bank recalibration (JMLE-style, ADR "Calibration"). Pure.
//!
//! Alternates person θ (one per ride; Newton step with a N(0,1) prior so perfect rides stay finite)
//! and item b (Newton step with a weak N(prior_b, 2²) regulariser so all-right / all-wrong items stay
//! finite), up to 10 iterations or max |Δb| < 0.01. Then centres the responded items' b to their
//! prior mean, shrinks items with n < 20 toward the prior, `b = (n·b̂ + 20·prior)/(n + 20)`, and
//! clamps to [−4, 4].

use super::rasch::p_correct;

pub const MAX_ITERATIONS: u32 = 10;
pub const CONVERGED: f64 = 0.01;
/// Responses needed for an item to count as calibrated (and for no shrinkage).
pub const MIN_RESPONSES: usize = 20;
/// |Δb| above which an item counts as "moved" in the report.
pub const MOVED: f64 = 0.05;
const ITEM_PRIOR_VAR: f64 = 4.0;
const MAX_STEP: f64 = 1.0;

#[derive(Debug, Clone)]
pub struct ItemIn {
    pub prior_b: f64,
    /// Current b (for the shift report).
    pub b: f64,
}

/// One response: indices into the persons (rides) and items slices.
#[derive(Debug, Clone, Copy)]
pub struct Response {
    pub person: usize,
    pub item: usize,
    pub correct: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ItemOut {
    pub b: f64,
    pub calibrated: bool,
    pub n: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub items: Vec<ItemOut>,
    pub iterations: u32,
    pub items_moved: usize,
    pub largest_shift: f64,
    pub mean_abs_shift: f64,
    pub calibrated_count: usize,
    pub responses_used: usize,
}

fn step(g: f64, h: f64) -> f64 {
    if h.abs() < 1e-12 {
        0.0
    } else {
        (g / h).clamp(-MAX_STEP, MAX_STEP)
    }
}

pub fn recalibrate(items: &[ItemIn], persons: usize, responses: &[Response]) -> Report {
    let responses: Vec<Response> = responses
        .iter()
        .copied()
        .filter(|r| r.item < items.len() && r.person < persons)
        .collect();
    let mut n = vec![0usize; items.len()];
    for r in &responses {
        n[r.item] += 1;
    }
    let mut b: Vec<f64> = items.iter().map(|i| i.prior_b).collect();
    let mut theta = vec![0.0f64; persons];
    let mut iterations = 0;
    for _ in 0..MAX_ITERATIONS {
        iterations += 1;
        // persons: maximise Σ log P + log N(0,1)
        let mut g = vec![0.0f64; persons];
        let mut h = vec![0.0f64; persons];
        for r in &responses {
            let p = p_correct(theta[r.person], b[r.item]);
            g[r.person] += f64::from(u8::from(r.correct)) - p;
            h[r.person] += p * (1.0 - p);
        }
        for (k, t) in theta.iter_mut().enumerate() {
            *t += step(g[k] - *t, h[k] + 1.0);
        }
        // items: maximise Σ log P + log N(prior, 4)
        let mut g = vec![0.0f64; items.len()];
        let mut h = vec![0.0f64; items.len()];
        for r in &responses {
            let p = p_correct(theta[r.person], b[r.item]);
            g[r.item] += p - f64::from(u8::from(r.correct));
            h[r.item] += p * (1.0 - p);
        }
        let mut max_delta = 0.0f64;
        for (i, bi) in b.iter_mut().enumerate() {
            if n[i] == 0 {
                continue;
            }
            let d = step(g[i] - (*bi - items[i].prior_b) / ITEM_PRIOR_VAR, h[i] + 1.0 / ITEM_PRIOR_VAR);
            *bi += d;
            max_delta = max_delta.max(d.abs());
        }
        if max_delta < CONVERGED {
            break;
        }
    }
    // Centre responded items to their prior mean (the Rasch scale origin is arbitrary).
    let responded: Vec<usize> = (0..items.len()).filter(|&i| n[i] > 0).collect();
    if !responded.is_empty() {
        let k = responded.len() as f64;
        let shift = responded.iter().map(|&i| items[i].prior_b - b[i]).sum::<f64>() / k;
        for &i in &responded {
            b[i] += shift;
        }
    }
    let out: Vec<ItemOut> = items
        .iter()
        .enumerate()
        .map(|(i, it)| {
            let ni = n[i];
            let est = if ni == 0 {
                it.prior_b
            } else if ni < MIN_RESPONSES {
                (ni as f64 * b[i] + MIN_RESPONSES as f64 * it.prior_b) / (ni + MIN_RESPONSES) as f64
            } else {
                b[i]
            };
            ItemOut { b: est.clamp(-4.0, 4.0), calibrated: ni >= MIN_RESPONSES, n: ni }
        })
        .collect();
    let shifts: Vec<f64> = out.iter().zip(items).map(|(o, i)| (o.b - i.b).abs()).collect();
    Report {
        iterations,
        items_moved: shifts.iter().filter(|s| **s > MOVED).count(),
        largest_shift: shifts.iter().copied().fold(0.0, f64::max),
        mean_abs_shift: if shifts.is_empty() { 0.0 } else { shifts.iter().sum::<f64>() / shifts.len() as f64 },
        calibrated_count: out.iter().filter(|o| o.calibrated).count(),
        responses_used: responses.len(),
        items: out,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::rng::Rng;

    /// 10 items with true b from -2..2, all imported at prior 0; 300 persons ~ N(0,1)-ish.
    #[test]
    fn recovers_direction_on_synthetic_data() {
        let true_b: Vec<f64> = (0..10).map(|i| -2.0 + 4.0 * i as f64 / 9.0).collect();
        let items: Vec<ItemIn> = true_b.iter().map(|_| ItemIn { prior_b: 0.0, b: 0.0 }).collect();
        let mut rng = Rng::new(2026);
        let persons = 300;
        let mut rs = Vec::new();
        for p in 0..persons {
            let theta = (rng.unit() + rng.unit() + rng.unit() - 1.5) * 2.0;
            for (i, tb) in true_b.iter().enumerate() {
                rs.push(Response { person: p, item: i, correct: rng.unit() < p_correct(theta, *tb) });
            }
        }
        let rep = recalibrate(&items, persons, &rs);
        assert_eq!(rep.responses_used, 3000);
        assert_eq!(rep.calibrated_count, 10);
        assert!(rep.items_moved >= 8, "{rep:?}");
        // easy items moved down, hard items up, order preserved at the ends, mean stays at the prior mean
        assert!(rep.items[0].b < -1.2 && rep.items[9].b > 1.2, "{rep:?}");
        assert!(rep.items[0].b < rep.items[4].b && rep.items[4].b < rep.items[9].b);
        let mean: f64 = rep.items.iter().map(|o| o.b).sum::<f64>() / 10.0;
        assert!(mean.abs() < 1e-6);
        for (o, tb) in rep.items.iter().zip(&true_b) {
            assert!((o.b - tb).abs() < 0.5, "b {} vs true {tb}", o.b);
        }
        assert!(rep.iterations <= MAX_ITERATIONS);
    }

    #[test]
    fn sparse_items_are_shrunk_and_unseen_keep_prior() {
        // item 0: 5 responses, all wrong (hard); item 1: 5 responses, all right; item 2: none.
        let items = vec![
            ItemIn { prior_b: 0.0, b: 0.0 },
            ItemIn { prior_b: 0.0, b: 0.0 },
            ItemIn { prior_b: 1.0, b: 1.0 },
        ];
        let mut rs = Vec::new();
        for p in 0..5 {
            rs.push(Response { person: p, item: 0, correct: false });
            rs.push(Response { person: p, item: 1, correct: true });
        }
        let rep = recalibrate(&items, 5, &rs);
        assert!(rep.items[0].b > 0.0 && rep.items[1].b < 0.0, "{rep:?}");
        // shrinkage: at most n/(n+20) = 20% of the raw distance
        assert!(rep.items[0].b < 1.0 && rep.items[1].b > -1.0);
        assert_eq!(rep.items[2], ItemOut { b: 1.0, calibrated: false, n: 0 });
        assert_eq!(rep.calibrated_count, 0);
        assert!(recalibrate(&items, 0, &[]).items_moved == 0);
    }
}
