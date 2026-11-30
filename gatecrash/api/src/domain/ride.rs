//! Ride rules: item selection, option shuffle, speed limit, gate distance, difficulty label, scoring,
//! health and streak. Pure; the answer handler and the demo seed both drive rides through `apply`.

use super::rasch::p_correct;
use super::rng::{Rng, STREAM_CURVE, STREAM_REMATCH, STREAM_SELECTION, STREAM_SHUFFLE};

/// Randomesque exposure control: pick uniformly among the top k candidates.
pub const TOP_K: usize = 5;
/// Banks need at least this many items to ride (4 gates' worth of distinct questions).
pub const MIN_BANK_ITEMS: i64 = 4;
/// Boost factor after commit (client animation; documented here for the timer formula).
pub const BOOST: f64 = 1.6;
/// Target success probability (brief A1: 75-80 %); b ≈ θ − 1.2.
pub const TARGET_P: f64 = 0.77;
/// Review (after the bank is cleared) skips items served in the last min(REVIEW_WINDOW, n/2) gates.
pub const REVIEW_WINDOW: usize = 10;

/// A candidate item for selection, as derived from the ride's presentation rows.
#[derive(Debug, Clone, PartialEq)]
pub struct PoolItem {
    pub id: i64,
    pub b: f64,
    /// Highest seq at which this item was served in this ride (None = not yet seen).
    pub last_seen: Option<i32>,
    /// Pending rematch: the item's latest presentation in this ride was wrong; due at this seq.
    pub rematch_at: Option<i32>,
}

/// Selected item; `rematch` = re-serve of an item missed earlier in this ride.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pick {
    pub id: i64,
    pub rematch: bool,
}

fn due_rematch(pool: &[PoolItem], seq: i32) -> Option<Pick> {
    pool.iter()
        .filter(|i| i.rematch_at.is_some_and(|d| d <= seq))
        .min_by_key(|i| (i.rematch_at, i.id))
        .map(|i| Pick { id: i.id, rematch: true })
}

fn earliest_pending(pool: &[PoolItem]) -> Option<Pick> {
    pool.iter()
        .filter(|i| i.rematch_at.is_some())
        .min_by_key(|i| (i.rematch_at, i.id))
        .map(|i| Pick { id: i.id, rematch: true })
}

/// Rank by |P(θ, b) − 0.77| (ties by id) and pick uniformly among the top 5 (seeded per gate).
fn targeted(mut cands: Vec<&PoolItem>, theta: f64, seed: i64, seq: i32) -> Option<i64> {
    if cands.is_empty() {
        return None;
    }
    let dist = |b: f64| (p_correct(theta, b) - TARGET_P).abs();
    cands.sort_by(|a, c| dist(a.b).total_cmp(&dist(c.b)).then(a.id.cmp(&c.id)));
    let k = TOP_K.min(cands.len());
    let pick = Rng::for_gate(seed, seq, STREAM_SELECTION).below(k);
    Some(cands[pick].id)
}

/// Classic selection (ADR v2): (1) a due rematch (earliest due); (2) unseen items targeting P = 0.77,
/// randomesque top 5; (3) the earliest pending rematch even if not due; (4) review once everything is
/// cleared: items not served in the last min(10, n/2) gates, same 0.77 rule (fallback: least recently
/// seen). None only for an empty pool.
pub fn select(pool: &[PoolItem], theta: f64, seed: i64, seq: i32) -> Option<Pick> {
    if let Some(p) = due_rematch(pool, seq) {
        return Some(p);
    }
    let unseen: Vec<&PoolItem> = pool.iter().filter(|i| i.last_seen.is_none()).collect();
    if let Some(id) = targeted(unseen, theta, seed, seq) {
        return Some(Pick { id, rematch: false });
    }
    if let Some(p) = earliest_pending(pool) {
        return Some(p);
    }
    let window = REVIEW_WINDOW.min(pool.len() / 2) as i32;
    let fresh: Vec<&PoolItem> = pool.iter().filter(|i| i.last_seen.is_none_or(|s| s < seq - window)).collect();
    if let Some(id) = targeted(fresh, theta, seed, seq) {
        return Some(Pick { id, rematch: false });
    }
    pool.iter().min_by_key(|i| (i.last_seen, i.id)).map(|i| Pick { id: i.id, rematch: false })
}

/// Speedrun selection (fixed order beats targeting so PBs compare): (1) a due rematch, (2) the next
/// unserved course item in course order, (3) the earliest pending rematch. `pool` holds the course
/// items. None once every course item is served and none is pending (course cleared).
pub fn select_course(course: &[i64], pool: &[PoolItem], seq: i32) -> Option<Pick> {
    if let Some(p) = due_rematch(pool, seq) {
        return Some(p);
    }
    let unserved = course
        .iter()
        .find(|id| pool.iter().any(|i| i.id == **id && i.last_seen.is_none()));
    if let Some(&id) = unserved {
        return Some(Pick { id, rematch: false });
    }
    earliest_pending(pool)
}

/// Gates until a missed item returns: 3-5 (stream REMATCH). `rematch_at_seq = seq + rematch_in`.
pub fn rematch_in(seed: i64, seq: i32) -> i32 {
    3 + Rng::for_gate(seed, seq, STREAM_REMATCH).below(3) as i32
}

/// Road curve in [−1, 1]: sign (stream CURVE) · clamp((b + 2) / 5, 0, 1) in 0.05 steps. Harder = tighter.
pub fn curve(b: f64, seed: i64, seq: i32) -> f64 {
    let mag = (((b + 2.0) / 5.0).clamp(0.0, 1.0) * 20.0).round() / 20.0;
    if Rng::for_gate(seed, seq, STREAM_CURVE).below(2) == 0 {
        -mag
    } else {
        mag
    }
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

/// HUD counters the server owns. `pips`/`health` are None in Speedrun (no health).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RideState {
    pub pips: Option<i32>,
    pub health: Option<i32>,
    pub score: i32,
    pub streak: i32,
    pub best_streak: i32,
    pub gates: i32,
    pub correct_count: i32,
}

impl RideState {
    /// Classic ride with `pips` health.
    pub fn new(pips: i32) -> Self {
        RideState { pips: Some(pips), health: Some(pips), score: 0, streak: 0, best_streak: 0, gates: 0, correct_count: 0 }
    }
    /// Speedrun: no health, wrong gates cost time instead.
    pub fn speedrun() -> Self {
        RideState { pips: None, health: None, ..RideState::new(0) }
    }
    pub fn is_speedrun(&self) -> bool {
        self.pips.is_none()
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

/// Speedrun wrong gate: +5 s on the official time.
pub const PENALTY_MS: i32 = 5_000;
/// Classic pip regen: every this-many correct in a row restores one pip (up to `pips`).
pub const REGEN_STREAK: i32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GateScore {
    pub points: i32,
    pub early_bonus: i32,
    /// Health reached 0 on this gate (Classic).
    pub ended: bool,
    /// Classic: this correct answer made a 3-streak and restored a pip.
    pub pip_restored: bool,
    /// Speedrun wrong = 5000, else 0.
    pub penalty_ms: i32,
}

/// Fraction of the gate distance left when the player committed, in [0, 1].
pub fn remaining_fraction(speed_limit_kmh: i32, gate_distance_m: i32, response_ms: i32) -> f64 {
    let travelled = speed_limit_kmh as f64 / 3.6 * response_ms as f64 / 1000.0;
    (1.0 - travelled / gate_distance_m.max(1) as f64).clamp(0.0, 1.0)
}

/// Score one gate and advance the ride state. Correct = 100·(1 + max(0,b)/3) + early bonus
/// round(50·remaining) (boost only), ×1.5 when the streak including this gate is >= 5; Classic: a
/// streak multiple of 3 restores a pip (if below `pips`). Wrong = 0 points, streak reset, and −1
/// health (Classic) or +5 s penalty (Speedrun). θ is not touched here (correctness-only EAP elsewhere).
pub fn apply(state: &mut RideState, g: &Gate) -> GateScore {
    state.gates += 1;
    let mut pip_restored = false;
    let mut penalty_ms = 0;
    let (points, early_bonus) = if g.correct {
        state.correct_count += 1;
        state.streak += 1;
        state.best_streak = state.best_streak.max(state.streak);
        if let (Some(h), Some(p)) = (state.health, state.pips) {
            if state.streak % REGEN_STREAK == 0 && h < p {
                state.health = Some(h + 1);
                pip_restored = true;
            }
        }
        let base = 100.0 * (1.0 + g.b_served.max(0.0) / 3.0);
        let early = match g.commit {
            Commit::Boost => (50.0 * remaining_fraction(g.speed_limit_kmh, g.gate_distance_m, g.response_ms)).round(),
            Commit::Timeout => 0.0,
        };
        let mult = if state.streak >= 5 { 1.5 } else { 1.0 };
        (((base + early) * mult).round() as i32, early as i32)
    } else {
        state.streak = 0;
        match state.health {
            Some(h) => state.health = Some((h - 1).max(0)),
            None => penalty_ms = PENALTY_MS,
        }
        (0, 0)
    };
    state.score += points;
    GateScore { points, early_bonus, ended: state.health == Some(0), pip_restored, penalty_ms }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pool(n: i64) -> Vec<PoolItem> {
        (1..=n).map(|i| PoolItem { id: i, b: -2.0 + 0.2 * i as f64, last_seen: None, rematch_at: None }).collect()
    }

    fn serve(p: &mut [PoolItem], id: i64, seq: i32, wrong_due: Option<i32>) {
        if let Some(it) = p.iter_mut().find(|i| i.id == id) {
            it.last_seen = Some(seq);
            it.rematch_at = wrong_due;
        }
    }

    #[test]
    fn selection_targets_p_077_top5_and_is_deterministic() {
        let p = pool(20); // b = -1.8 .. 2.0 step 0.2
        for seq in 1..30 {
            let pick = select(&p, 0.0, 99, seq).expect("item");
            assert!(!pick.rematch);
            let b = p.iter().find(|i| i.id == pick.id).map(|i| i.b).unwrap_or(9.0);
            // P(0, b) = 0.77 at b ≈ -1.21: the 5 nearest are b in [-1.6, -0.8].
            assert!((-1.61..=-0.79).contains(&b), "picked b {b} not among the 5 closest to P=0.77");
            assert_eq!(select(&p, 0.0, 99, seq), Some(pick));
        }
        // a higher θ shifts the target up (b ≈ θ - 1.2)
        let pick = select(&p, 2.0, 99, 1).expect("item");
        let b = p.iter().find(|i| i.id == pick.id).map(|i| i.b).unwrap_or(9.0);
        assert!((0.39..=1.21).contains(&b), "θ=2 picked {b}");
        assert_eq!(select(&[], 0.0, 1, 1), None);
    }

    #[test]
    fn no_repeats_until_exhausted_then_review_skips_recent() {
        let mut p = pool(6);
        let mut seen = Vec::new();
        for seq in 1..=6 {
            let pick = select(&p, 0.0, 5, seq).expect("item");
            assert!(!seen.contains(&pick.id), "repeat before exhaustion");
            seen.push(pick.id);
            serve(&mut p, pick.id, seq, None);
        }
        // Review: window min(10, 6/2) = 3 -> only items last served at seq <= 3 qualify.
        for seq in 7..20 {
            let pick = select(&p, 0.0, 5, seq).expect("item");
            let last = p.iter().find(|i| i.id == pick.id).and_then(|i| i.last_seen).unwrap_or(0);
            assert!(last < seq - 3, "review repeated an item from the last 3 gates");
            assert!(!pick.rematch);
            serve(&mut p, pick.id, seq, None);
        }
    }

    #[test]
    fn due_rematch_first_then_pending_before_review() {
        let mut p = pool(8);
        serve(&mut p, 3, 1, Some(5)); // wrong at seq 1, due at 5
        serve(&mut p, 4, 2, None);
        // not due yet: unseen items first
        let pick = select(&p, 0.0, 1, 3).expect("item");
        assert!(!pick.rematch && pick.id != 3 && pick.id != 4);
        // due: rematch wins over unseen
        assert_eq!(select(&p, 0.0, 1, 5), Some(Pick { id: 3, rematch: true }));
        // two due: earliest due first
        serve(&mut p, 5, 3, Some(4));
        assert_eq!(select(&p, 0.0, 1, 6), Some(Pick { id: 5, rematch: true }));
        // everything seen, rematch not due yet: pending is served before review
        let mut q = pool(4);
        for id in 1..=4 {
            serve(&mut q, id, id as i32, None);
        }
        serve(&mut q, 2, 4, Some(8));
        assert_eq!(select(&q, 0.0, 1, 5), Some(Pick { id: 2, rematch: true }));
        for seq in 1..40 {
            let d = rematch_in(77, seq);
            assert!((3..=5).contains(&d));
        }
    }

    #[test]
    fn speedrun_course_order_with_rematches() {
        let course = vec![5, 2, 7, 1];
        let mut p: Vec<PoolItem> = pool(8).into_iter().filter(|i| course.contains(&i.id)).collect();
        assert_eq!(select_course(&course, &p, 1), Some(Pick { id: 5, rematch: false }));
        serve(&mut p, 5, 1, Some(4)); // wrong -> due at 4
        assert_eq!(select_course(&course, &p, 2), Some(Pick { id: 2, rematch: false }));
        serve(&mut p, 2, 2, None);
        assert_eq!(select_course(&course, &p, 3), Some(Pick { id: 7, rematch: false }));
        serve(&mut p, 7, 3, None);
        assert_eq!(select_course(&course, &p, 4), Some(Pick { id: 5, rematch: true }));
        serve(&mut p, 5, 4, None); // cleared
        assert_eq!(select_course(&course, &p, 5), Some(Pick { id: 1, rematch: false }));
        serve(&mut p, 1, 5, Some(9)); // wrong on the last item: pending is served right away
        assert_eq!(select_course(&course, &p, 6), Some(Pick { id: 1, rematch: true }));
        serve(&mut p, 1, 6, None);
        assert_eq!(select_course(&course, &p, 7), None);
    }

    #[test]
    fn curve_follows_difficulty() {
        for seq in 1..20 {
            assert_eq!(curve(-2.5, 3, seq), 0.0);
            assert_eq!(curve(3.0, 3, seq).abs(), 1.0);
            let c = curve(0.5, 3, seq);
            assert!((c.abs() - 0.5).abs() < 1e-9, "{c}");
            assert!(curve(1.0, 3, seq).abs() > curve(0.0, 3, seq).abs());
        }
        let signs: std::collections::HashSet<bool> = (1..20).map(|s| curve(1.0, 3, s) > 0.0).collect();
        assert_eq!(signs.len(), 2);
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
        assert_eq!(
            apply(&mut s, &g(true, Commit::Boost, 10_000)),
            GateScore { points: 175, early_bonus: 25, ended: false, pip_restored: false, penalty_ms: 0 }
        );
        // timeout-correct: no bonus
        assert_eq!(apply(&mut s, &g(true, Commit::Timeout, 1_000)).points, 150);
        for _ in 0..2 {
            apply(&mut s, &g(true, Commit::Timeout, 0));
        }
        // 5th in a row: ×1.5
        assert_eq!(apply(&mut s, &g(true, Commit::Timeout, 0)).points, 225);
        assert_eq!((s.streak, s.best_streak, s.correct_count), (5, 5, 5));
        let w = apply(&mut s, &g(false, Commit::Boost, 0));
        assert_eq!(w, GateScore { points: 0, early_bonus: 0, ended: false, pip_restored: false, penalty_ms: 0 });
        assert_eq!((s.health, s.streak, s.best_streak), (Some(1), 0, 5));
        assert!(apply(&mut s, &g(false, Commit::Boost, 0)).ended);
        assert_eq!(s.health, Some(0));
        assert_eq!(s.gates, 7);
        assert_eq!(s.score, 175 + 150 + 150 + 150 + 225);
        // overshoot clamps the bonus to 0; easy items get base 100
        assert_eq!(remaining_fraction(130, 260, 600_000), 0.0);
        assert_eq!(remaining_fraction(130, 260, 0), 1.0);
    }

    #[test]
    fn pip_regen_on_every_three_streak_and_speedrun_penalty() {
        let g = |correct| Gate {
            b_served: 0.0,
            correct,
            commit: Commit::Timeout,
            response_ms: 0,
            speed_limit_kmh: 90,
            gate_distance_m: 300,
        };
        let mut s = RideState::new(3);
        apply(&mut s, &g(false));
        apply(&mut s, &g(false));
        assert_eq!(s.health, Some(1));
        let r: Vec<bool> = (0..6).map(|_| apply(&mut s, &g(true)).pip_restored).collect();
        assert_eq!(r, vec![false, false, true, false, false, true]);
        assert_eq!(s.health, Some(3));
        // full health: a 3-streak restores nothing
        for _ in 0..3 {
            assert!(!apply(&mut s, &g(true)).pip_restored);
        }
        assert_eq!(s.health, Some(3));

        let mut sp = RideState::speedrun();
        let w = apply(&mut sp, &g(false));
        assert_eq!((w.penalty_ms, w.ended, sp.health), (PENALTY_MS, false, None));
        for _ in 0..3 {
            assert!(!apply(&mut sp, &g(true)).pip_restored);
        }
        assert_eq!(apply(&mut s, &g(false)).penalty_ms, 0);
    }
}
