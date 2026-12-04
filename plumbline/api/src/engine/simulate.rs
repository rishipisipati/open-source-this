//! Seeded response simulator (ChaCha8). Ability ~ N(0,1); response probability is a
//! Rasch-style logistic curve (with an item slope and a small guessing floor); wrong answers
//! pick a distractor in proportion to seeded attractiveness. Same seed, same answers.

use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

use super::normal::phi_inv;
use super::types::OptionLabel;

/// Guessing floor of the response curve.
pub const GUESS: f64 = 0.10;
/// Logistic-to-probit scaling (logistic(x) ~= Phi(x / 1.702)).
const PROBIT: f64 = 1.0 / 1.702;

#[derive(Debug, Clone)]
pub struct SimItem {
    /// Difficulty on the ability scale.
    pub b: f64,
    /// Slope (1.0 = Rasch).
    pub a: f64,
    /// The option a knowing candidate picks (normally the key).
    pub correct: OptionLabel,
    /// Attractiveness of each option when guessing wrong (the `correct` entry is ignored).
    pub weights: [f64; 4],
}

impl SimItem {
    /// Derive generating parameters that reproduce a target marginal p (for N(0,1) ability)
    /// and roughly a target point-biserial.
    pub fn from_targets(p: f64, r_pb: f64, correct: OptionLabel, weights: [f64; 4]) -> SimItem {
        let a = (3.0 * r_pb).clamp(0.05, 3.0);
        let p_star = ((p - GUESS) / (1.0 - GUESS)).clamp(0.02, 0.98);
        let ak = a * PROBIT;
        let b = -phi_inv(p_star) * (1.0 + ak * ak).sqrt() / ak;
        SimItem { b, a, correct, weights }
    }

    fn p_correct(&self, theta: f64) -> f64 {
        GUESS + (1.0 - GUESS) / (1.0 + (-self.a * (theta - self.b)).exp())
    }
}

/// Stable generating targets (p, r_pb) for an item, from its id and cognitive level only, so a
/// simulation does not depend on bank statistics that earlier simulations changed.
pub fn item_targets(item_id: i64, level: &str) -> (f64, f64) {
    let mut rng = ChaCha8Rng::seed_from_u64(0x5EED_0000 ^ item_id as u64);
    let (centre, spread) = match level {
        "recall" => (0.80, 0.12),
        "analysis" => (0.63, 0.14),
        _ => (0.72, 0.14),
    };
    let p = centre + spread * (2.0 * rng.gen::<f64>() - 1.0);
    let r = 0.22 + 0.26 * rng.gen::<f64>();
    (p, r)
}

/// Seeded attractiveness weights for one item (deterministic per seed and position).
pub fn seeded_weights(seed: u64, position: u64) -> [f64; 4] {
    let mut rng = ChaCha8Rng::seed_from_u64(seed ^ position.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let mut w = [0.0; 4];
    for x in &mut w {
        *x = 0.4 + rng.gen::<f64>();
    }
    w
}

/// Build simulator items from target statistics (p, r_pb) and keys.
pub fn items_from_stats(seed: u64, stats: &[(f64, f64, OptionLabel)]) -> Vec<SimItem> {
    stats
        .iter()
        .enumerate()
        .map(|(i, (p, r, key))| SimItem::from_targets(*p, *r, *key, seeded_weights(seed, i as u64 + 1)))
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct SimCandidate {
    pub theta: f64,
    /// One choice per item, in item order.
    pub choices: Vec<OptionLabel>,
}

fn std_normal(rng: &mut ChaCha8Rng) -> f64 {
    // Box-Muller; u1 in (0, 1]
    let u1: f64 = 1.0 - rng.gen::<f64>();
    let u2: f64 = rng.gen::<f64>();
    (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
}

/// Simulate `n` candidates answering `items`. Pure: same (seed, n, items) => same output.
pub fn simulate(seed: u64, n: usize, items: &[SimItem]) -> Vec<SimCandidate> {
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    (0..n)
        .map(|_| {
            let theta = std_normal(&mut rng);
            let choices = items
                .iter()
                .map(|it| {
                    if rng.gen::<f64>() < it.p_correct(theta) {
                        it.correct
                    } else {
                        let wrong: Vec<(OptionLabel, f64)> =
                            OptionLabel::ALL.iter().filter(|l| **l != it.correct).map(|l| (*l, it.weights[usize::from(l.index())].max(0.0))).collect();
                        let total: f64 = wrong.iter().map(|w| w.1).sum();
                        let mut x = rng.gen::<f64>() * total;
                        let mut pick = wrong[wrong.len() - 1].0;
                        for (l, w) in &wrong {
                            if x < *w {
                                pick = *l;
                                break;
                            }
                            x -= w;
                        }
                        pick
                    }
                })
                .collect();
            SimCandidate { theta, choices }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_answers() {
        let items = items_from_stats(7, &[(0.7, 0.4, OptionLabel::B), (0.5, 0.3, OptionLabel::D)]);
        assert_eq!(simulate(42, 50, &items), simulate(42, 50, &items));
        assert_ne!(simulate(42, 50, &items), simulate(43, 50, &items));
    }

    #[test]
    fn marginal_p_is_close_to_target() {
        let items = items_from_stats(1, &[(0.75, 0.4, OptionLabel::A), (0.45, 0.3, OptionLabel::C)]);
        let sims = simulate(2026, 20_000, &items);
        for (i, target) in [(0usize, 0.75), (1, 0.45)] {
            let key = items[i].correct;
            let p = sims.iter().filter(|c| c.choices[i] == key).count() as f64 / sims.len() as f64;
            assert!((p - target).abs() < 0.03, "item {i}: p={p} target={target}");
        }
    }

    #[test]
    fn item_targets_are_stable_and_plausible() {
        assert_eq!(item_targets(42, "recall"), item_targets(42, "recall"));
        for id in 1..200 {
            let (p, r) = item_targets(id, "analysis");
            assert!((0.45..=0.8).contains(&p) && (0.2..=0.5).contains(&r));
        }
    }

    #[test]
    fn zero_weight_distractor_is_never_chosen() {
        let it = SimItem::from_targets(0.5, 0.3, OptionLabel::A, [1.0, 1.0, 1.0, 0.0]);
        let sims = simulate(9, 2000, &[it]);
        assert!(sims.iter().all(|c| c.choices[0] != OptionLabel::D));
    }
}
