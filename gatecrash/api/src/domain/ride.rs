//! Ride rules: item selection, option shuffle, speed limit, gate distance, difficulty label, scoring,
//! health and streak. Pure; the answer handler and the demo seed both drive rides through `apply`.

use super::rasch::information;
use super::rng::{Rng, STREAM_SELECTION, STREAM_SHUFFLE};

/// Randomesque exposure control: pick uniformly among the top k by information.
pub const TOP_K: usize = 5;
/// Banks need at least this many items to ride (4 gates' worth of distinct questions).
pub const MIN_BANK_ITEMS: i64 = 4;
/// Boost factor after commit (client animation; documented here for the timer formula).
pub const BOOST: f64 = 1.6;

/// A candidate item for selection.
#[derive(Debug, Clone, PartialEq)]
pub struct PoolItem {
    pub id: i64,
    pub b: f64,
    /// Highest seq at which this item was served in this ride (None = not yet seen).
    pub last_seen: Option<i32>,
}

/// Next item: max information at θ among unseen items (randomesque top 5, seeded per gate);
/// once every item has been seen, the least-recently-seen item. None only for an empty pool.
pub fn select(pool: &[PoolItem], theta: f64, seed: i64, seq: i32) -> Option<i64> {
    let mut unseen: Vec<&PoolItem> = pool.iter().filter(|i| i.last_seen.is_none()).collect();
    if unseen.is_empty() {
        return pool.iter().min_by_key(|i| (i.last_seen, i.id)).map(|i| i.id);
    }
    unseen.sort_by(|a, c| {
        information(theta, c.b)
            .total_cmp(&information(theta, a.b))
            .then(a.id.cmp(&c.id))
    });
    let k = TOP_K.min(unseen.len());
    let pick = Rng::for_gate(seed, seq, STREAM_SELECTION).below(k);
    Some(unseen[pick].id)
}

/// Option order for one presentation: `order[lane]` = index into the item's options (Fisher-Yates).
pub fn shuffle(seed: i64, seq: i32) -> [i16; 4] {
    let mut order = [0i16, 1, 2, 3];
    let mut rng = Rng::for_gate(seed, seq, STREAM_SHUFFLE);
    for i in (1..4).rev() {
        let j = rng.below(i + 1);
        order.swap(i, j);
    }
    order
}

/// Lane that shows the item's correct option.
pub fn correct_lane(order: &[i16; 4], correct: i16) -> i16 {
    order.iter().position(|&o| o == correct).unwrap_or(0) as i16
}

/// `round_to_10(130 − (b+3)/6 · 80)` clamped to [50, 130].
pub fn speed_limit_kmh(b: f64) -> i32 {
    let raw = 130.0 - (b + 3.0) / 6.0 * 80.0;
    let r = ((raw / 10.0).round() * 10.0) as i32;
    r.clamp(50, 130)
}

/// `260 m + 3 m × words(stem + options)`, capped at 520 m.
pub fn gate_distance_m(stem: &str, options: &[String]) -> i32 {
    let words = stem.split_whitespace().count() + options.iter().map(|o| o.split_whitespace().count()).sum::<usize>();
    (260 + 3 * words as i64).min(520) as i32
}

/// easy b < −0.5, hard b > 0.5, else medium.
pub fn difficulty_label(b: f64) -> &'static str {
    if b < -0.5 {
        "easy"
    } else if b > 0.5 {
        "hard"
    } else {
        "medium"
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Commit {
    Boost,
    Timeout,
}

impl Commit {
    pub fn as_str(self) -> &'static str {
        match self {
            Commit::Boost => "boost",
            Commit::Timeout => "timeout",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "boost" => Some(Commit::Boost),
            "timeout" => Some(Commit::Timeout),
            _ => None,
        }
    }
}

/// HUD counters the server owns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RideState {
    pub health: i32,
    pub score: i32,
    pub streak: i32,
    pub best_streak: i32,
    pub gates: i32,
    pub correct_count: i32,
}

impl RideState {
    pub fn new(pips: i32) -> Self {
        RideState { health: pips, score: 0, streak: 0, best_streak: 0, gates: 0, correct_count: 0 }
    }
}

/// One answered gate as the rules see it.
#[derive(Debug, Clone, Copy)]
pub struct Gate {
    pub b_served: f64,
    pub correct: bool,
    pub commit: Commit,
    pub response_ms: i32,
    pub speed_limit_kmh: i32,
    pub gate_distance_m: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GateScore {
    pub points: i32,
    pub early_bonus: i32,
    /// Health reached 0 on this gate.
    pub ended: bool,
}

/// Fraction of the gate distance left when the player committed, in [0, 1].
pub fn remaining_fraction(speed_limit_kmh: i32, gate_distance_m: i32, response_ms: i32) -> f64 {
    let travelled = speed_limit_kmh as f64 / 3.6 * response_ms as f64 / 1000.0;
    (1.0 - travelled / gate_distance_m.max(1) as f64).clamp(0.0, 1.0)
}

/// Score one gate and advance the ride state. Correct = 100·(1 + max(0,b)/3) + early bonus
/// round(50·remaining) (boost only), ×1.5 when the streak including this gate is >= 5. Wrong = 0
/// points, −1 health, streak reset. θ is not touched here (correctness-only EAP elsewhere).
pub fn apply(state: &mut RideState, g: &Gate) -> GateScore {
    state.gates += 1;
    let (points, early_bonus) = if g.correct {
        state.correct_count += 1;
        state.streak += 1;
        state.best_streak = state.best_streak.max(state.streak);
        let base = 100.0 * (1.0 + g.b_served.max(0.0) / 3.0);
        let early = match g.commit {
            Commit::Boost => (50.0 * remaining_fraction(g.speed_limit_kmh, g.gate_distance_m, g.response_ms)).round(),
            Commit::Timeout => 0.0,
        };
        let mult = if state.streak >= 5 { 1.5 } else { 1.0 };
        (((base + early) * mult).round() as i32, early as i32)
    } else {
        state.streak = 0;
        state.health = (state.health - 1).max(0);
        (0, 0)
    };
    state.score += points;
    GateScore { points, early_bonus, ended: state.health == 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pool(n: i64) -> Vec<PoolItem> {
        (1..=n).map(|i| PoolItem { id: i, b: -2.0 + 0.2 * i as f64, last_seen: None }).collect()
    }

    #[test]
    fn selection_is_max_info_top5_and_deterministic() {
        let p = pool(20);
        for seq in 1..30 {
            let id = select(&p, 0.0, 99, seq).expect("item");
            let b = p.iter().find(|i| i.id == id).map(|i| i.b).unwrap_or(9.0);
            assert!(b.abs() <= 0.41, "picked b {b} not among the 5 nearest to θ=0");
            assert_eq!(select(&p, 0.0, 99, seq), Some(id));
        }
        assert_eq!(select(&[], 0.0, 1, 1), None);
    }

    #[test]
    fn no_repeats_until_exhausted_then_least_recently_seen() {
        let mut p = pool(6);
        let mut seen = Vec::new();
        for seq in 1..=6 {
            let id = select(&p, 0.0, 5, seq).expect("item");
            assert!(!seen.contains(&id), "repeat before exhaustion");
            seen.push(id);
            if let Some(it) = p.iter_mut().find(|i| i.id == id) {
                it.last_seen = Some(seq);
            }
        }
        // All seen: the item served first comes back first.
        assert_eq!(select(&p, 0.0, 5, 7), Some(seen[0]));
    }

    #[test]
    fn shuffle_is_a_permutation_and_varies() {
        let mut distinct = std::collections::HashSet::new();
        for seq in 1..40 {
            let o = shuffle(1234, seq);
            let mut s = o;
            s.sort();
            assert_eq!(s, [0, 1, 2, 3]);
            assert_eq!(o[correct_lane(&o, 2) as usize], 2);
            distinct.insert(o);
        }
        assert!(distinct.len() > 8);
        assert_eq!(shuffle(1234, 3), shuffle(1234, 3));
    }

    #[test]
    fn speed_and_distance_formulas() {
        assert_eq!(speed_limit_kmh(-3.0), 130);
        assert_eq!(speed_limit_kmh(3.0), 50);
        assert_eq!(speed_limit_kmh(0.0), 90);
        assert_eq!(speed_limit_kmh(-1.0), 100); // 103.3 -> 100
        assert_eq!(speed_limit_kmh(4.0), 50);
        assert_eq!(speed_limit_kmh(-4.0), 130);
        let opts: Vec<String> = ["401", "404", "500", "302"].iter().map(|s| s.to_string()).collect();
        // 10 stem words + 4 option words = 14 -> 302 m
        assert_eq!(gate_distance_m("Which HTTP status code means the resource was not found?", &opts), 302);
        let long = "word ".repeat(200);
        assert_eq!(gate_distance_m(&long, &opts), 520);
        assert_eq!(difficulty_label(-0.6), "easy");
        assert_eq!(difficulty_label(0.5), "medium");
        assert_eq!(difficulty_label(0.51), "hard");
    }

    #[test]
    fn scoring_bonus_streak_and_health() {
        let mut s = RideState::new(2);
        let g = |correct, commit, ms| Gate {
            b_served: 1.5,
            correct,
            commit,
            response_ms: ms,
            speed_limit_kmh: 72,
            gate_distance_m: 400,
        };
        // 72 km/h = 20 m/s; 10 s -> 200 m of 400 -> remaining 0.5 -> bonus 25; base 150.
        assert_eq!(apply(&mut s, &g(true, Commit::Boost, 10_000)), GateScore { points: 175, early_bonus: 25, ended: false });
        // timeout-correct: no bonus
        assert_eq!(apply(&mut s, &g(true, Commit::Timeout, 1_000)).points, 150);
        for _ in 0..2 {
            apply(&mut s, &g(true, Commit::Timeout, 0));
        }
        // 5th in a row: ×1.5
        assert_eq!(apply(&mut s, &g(true, Commit::Timeout, 0)).points, 225);
        assert_eq!((s.streak, s.best_streak, s.correct_count), (5, 5, 5));
        let w = apply(&mut s, &g(false, Commit::Boost, 0));
        assert_eq!(w, GateScore { points: 0, early_bonus: 0, ended: false });
        assert_eq!((s.health, s.streak, s.best_streak), (1, 0, 5));
        assert!(apply(&mut s, &g(false, Commit::Boost, 0)).ended);
        assert_eq!(s.health, 0);
        assert_eq!(s.gates, 7);
        assert_eq!(s.score, 175 + 150 + 150 + 150 + 225);
        // overshoot clamps the bonus to 0; easy items get base 100
        assert_eq!(remaining_fraction(130, 260, 600_000), 0.0);
        assert_eq!(remaining_fraction(130, 260, 0), 1.0);
    }
}
