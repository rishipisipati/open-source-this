//! Speedrun rules (ADR v2): course order + size, par and medals, server gate timing, splits, sum of
//! best, rider titles. Pure; the answer handler, the records endpoints and the demo seed share them.

use super::rng::{Rng, STREAM_COURSE};

/// Course seed of the bank's default course.
pub const DEFAULT_SEED: i32 = 1;
pub const MAX_SEED: i32 = 999_999;
/// Banks up to this size ride as a whole; larger banks get a 20-item course.
pub const WHOLE_BANK_MAX: usize = 40;
pub const LARGE_BANK_COURSE: usize = 20;
/// Fixed lead between serving the next gate (prefetch) and the timing start ("opened").
pub const LEAD_MS: i64 = 1_000;
pub const MIN_GATE_MS: i32 = 300;
/// At most this many splits per course.
pub const MAX_SPLITS: i32 = 5;

pub fn course_size(n_items: usize) -> usize {
    if n_items <= WHOLE_BANK_MAX {
        n_items
    } else {
        LARGE_BANK_COURSE
    }
}

/// Course = the bank's item ids (in seq order) Fisher-Yates shuffled with Rng(seed, 0, COURSE),
/// truncated to `course_size`.
pub fn course(items_by_seq: &[i64], seed: i32) -> Vec<i64> {
    let mut ids = items_by_seq.to_vec();
    let mut rng = Rng::for_gate(i64::from(seed), 0, STREAM_COURSE);
    for i in (1..ids.len()).rev() {
        let j = rng.below(i + 1);
        ids.swap(i, j);
    }
    ids.truncate(course_size(items_by_seq.len()));
    ids
}

/// Whitespace tokens of stem + options (same counter as the gate distance).
pub fn words(stem: &str, options: &[String]) -> usize {
    stem.split_whitespace().count() + options.iter().map(|o| o.split_whitespace().count()).sum::<usize>()
}

/// Reading-time par of one item: round((words / 2.5 + 1) s).
pub fn item_par_ms(words: usize) -> i32 {
    ((words as f64 / 2.5 + 1.0) * 1000.0).round() as i32
}

/// Course par: sum of item pars.
pub fn par_ms(word_counts: impl IntoIterator<Item = usize>) -> i32 {
    word_counts.into_iter().map(item_par_ms).sum()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Medal {
    Bronze,
    Silver,
    Gold,
    Diamond,
}

impl Medal {
    pub const ALL: [Medal; 4] = [Medal::Bronze, Medal::Silver, Medal::Gold, Medal::Diamond];
    pub fn as_str(self) -> &'static str {
        match self {
            Medal::Bronze => "bronze",
            Medal::Silver => "silver",
            Medal::Gold => "gold",
            Medal::Diamond => "diamond",
        }
    }
    fn next(self) -> Option<Medal> {
        match self {
            Medal::Bronze => Some(Medal::Silver),
            Medal::Silver => Some(Medal::Gold),
            Medal::Gold => Some(Medal::Diamond),
            Medal::Diamond => None,
        }
    }
}

/// Thresholds in official ms: diamond strictly under par; gold <= 1.2 par; silver <= 1.5 par; bronze <= 2 par.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MedalTimes {
    pub diamond: i32,
    pub gold: i32,
    pub silver: i32,
    pub bronze: i32,
}

pub fn medal_times(par: i32) -> MedalTimes {
    let p = i64::from(par);
    MedalTimes { diamond: par, gold: (p * 6 / 5) as i32, silver: (p * 3 / 2) as i32, bronze: (p * 2) as i32 }
}

fn threshold(t: &MedalTimes, m: Medal) -> i32 {
    match m {
        Medal::Diamond => t.diamond,
        Medal::Gold => t.gold,
        Medal::Silver => t.silver,
        Medal::Bronze => t.bronze,
    }
}

pub fn medal(official_ms: i32, par: i32) -> Option<Medal> {
    let t = medal_times(par);
    if official_ms < t.diamond {
        Some(Medal::Diamond)
    } else if official_ms <= t.gold {
        Some(Medal::Gold)
    } else if official_ms <= t.silver {
        Some(Medal::Silver)
    } else if official_ms <= t.bronze {
        Some(Medal::Bronze)
    } else {
        None
    }
}

/// Next medal above a PB: (medal, target_ms, gap_ms = pb − target, +1 for the strict diamond).
pub fn next_medal(pb_ms: i32, par: i32) -> Option<(Medal, i32, i32)> {
    let m = match medal(pb_ms, par) {
        None => Medal::Bronze,
        Some(m) => m.next()?,
    };
    let target = threshold(&medal_times(par), m);
    let gap = pb_ms - target + i32::from(m == Medal::Diamond);
    Some((m, target, gap))
}

/// Per-gate cap: cruise time to the gate + 1 s.
pub fn timeout_ms(speed_limit_kmh: i32, gate_distance_m: i32) -> i32 {
    (f64::from(gate_distance_m) * 3600.0 / f64::from(speed_limit_kmh.max(1))).round() as i32 + 1000
}

/// Official gate time: clamp(answered − opened − min(paused, wall), 300, timeout), where
/// `since_opened_ms` = answered_at − opened_at (negative inside the 1 s lead).
pub fn gate_ms(since_opened_ms: i64, paused_ms: i64, timeout_ms: i32) -> i32 {
    let wall = since_opened_ms.max(0);
    let t = since_opened_ms - paused_ms.clamp(0, wall);
    t.clamp(i64::from(MIN_GATE_MS), i64::from(timeout_ms.max(MIN_GATE_MS))) as i32
}

/// Items per split: ceil(n / 5).
pub fn split_len(n: i32) -> i32 {
    (n.max(1) + MAX_SPLITS - 1) / MAX_SPLITS
}

/// cleared_count at which each split ends: min(i·k, n).
pub fn split_boundaries(n: i32) -> Vec<i32> {
    let k = split_len(n);
    let mut out = Vec::new();
    let mut c = 0;
    while c < n {
        c = (c + k).min(n);
        out.push(c);
    }
    out
}

/// Split durations from cumulative boundary times.
pub fn durations(cum: &[i32]) -> Vec<i32> {
    cum.iter().enumerate().map(|(i, &t)| t - if i == 0 { 0 } else { cum[i - 1] }).collect()
}

/// Best duration per split index over runs (cumulative split arrays).
pub fn best_splits<'a>(runs: impl IntoIterator<Item = &'a [i32]>) -> Vec<i32> {
    let mut best: Vec<i32> = Vec::new();
    for r in runs {
        for (i, d) in durations(r).into_iter().enumerate() {
            match best.get_mut(i) {
                Some(b) => *b = (*b).min(d),
                None => best.push(d),
            }
        }
    }
    best
}

/// Sum of best splits; None without runs.
pub fn sum_of_best<'a>(runs: impl IntoIterator<Item = &'a [i32]>) -> Option<i32> {
    let b = best_splits(runs);
    (!b.is_empty()).then(|| b.iter().sum())
}

/// One split as shown live and on the run card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitInfo {
    /// 1-based.
    pub index: i32,
    pub cleared: i32,
    pub elapsed_ms: i32,
    pub split_ms: i32,
    /// elapsed − PB's elapsed at the same split (negative = ahead).
    pub pb_delta_ms: Option<i32>,
    /// Fastest-ever duration for this index (vs `prior_best` from earlier runs).
    pub best: bool,
}

/// Split `i` (0-based) of a run with cumulative times `cum`, against the PB's cumulative splits and the
/// best durations of earlier runs.
pub fn split_info(n: i32, cum: &[i32], i: usize, pb: Option<&[i32]>, prior_best: &[i32]) -> Option<SplitInfo> {
    let elapsed = *cum.get(i)?;
    let dur = elapsed - if i == 0 { 0 } else { cum[i - 1] };
    Some(SplitInfo {
        index: i as i32 + 1,
        cleared: split_boundaries(n).get(i).copied().unwrap_or(n),
        elapsed_ms: elapsed,
        split_ms: dur,
        pb_delta_ms: pb.and_then(|p| p.get(i)).map(|p| elapsed - p),
        best: prior_best.get(i).is_none_or(|&b| dur <= b),
    })
}

pub const TITLE_CLEAN_RUN: &str = "clean_run";
pub const TITLE_BLITZ: &str = "blitz";
pub const TITLE_COMEBACK: &str = "comeback";
/// Blitz: every gate committed (boost) in under this official time.
pub const BLITZ_MS: i32 = 2_000;

/// Rider titles of a finished run. `gates` = (committed with boost, gate_ms) per answered gate.
pub fn titles(penalty_ms: i32, gates: &[(bool, i32)], is_pb: bool, attempt: i64) -> Vec<&'static str> {
    let mut t = Vec::new();
    if penalty_ms == 0 {
        t.push(TITLE_CLEAN_RUN);
    }
    if !gates.is_empty() && gates.iter().all(|&(boost, ms)| boost && ms < BLITZ_MS) {
        t.push(TITLE_BLITZ);
    }
    if is_pb && attempt >= 3 {
        t.push(TITLE_COMEBACK);
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn course_is_whole_bank_up_to_40_else_20_and_seeded() {
        let small: Vec<i64> = (1..=40).collect();
        let c = course(&small, 1);
        assert_eq!(c.len(), 40);
        let mut s = c.clone();
        s.sort();
        assert_eq!(s, small);
        assert_eq!(course(&small, 1), c, "deterministic per seed");
        assert_ne!(course(&small, 2), c, "another seed = another order");
        let big: Vec<i64> = (1..=41).collect();
        let c = course(&big, 7);
        assert_eq!(c.len(), 20);
        assert_eq!(c.iter().collect::<std::collections::BTreeSet<_>>().len(), 20);
        assert_eq!(course(&[1, 2, 3, 4], 9).len(), 4);
    }

    #[test]
    fn par_and_medal_thresholds() {
        // 10 words -> 4 s + 1 s = 5000; 3 words -> 1.2 + 1 = 2200
        let opts: Vec<String> = ["a", "b", "c", "d"].iter().map(|s| s.to_string()).collect();
        assert_eq!(words("one two three four five six", &opts), 10);
        assert_eq!(item_par_ms(10), 5000);
        assert_eq!(item_par_ms(3), 2200);
        assert_eq!(par_ms([10, 3]), 7200);
        let par = 100_000;
        assert_eq!(medal_times(par), MedalTimes { diamond: 100_000, gold: 120_000, silver: 150_000, bronze: 200_000 });
        assert_eq!(medal(99_999, par), Some(Medal::Diamond));
        assert_eq!(medal(100_000, par), Some(Medal::Gold), "diamond is strict");
        assert_eq!(medal(120_000, par), Some(Medal::Gold));
        assert_eq!(medal(120_001, par), Some(Medal::Silver));
        assert_eq!(medal(150_000, par), Some(Medal::Silver));
        assert_eq!(medal(150_001, par), Some(Medal::Bronze));
        assert_eq!(medal(200_000, par), Some(Medal::Bronze));
        assert_eq!(medal(200_001, par), None);
        assert_eq!(next_medal(250_000, par), Some((Medal::Bronze, 200_000, 50_000)));
        assert_eq!(next_medal(124_000, par), Some((Medal::Gold, 120_000, 4_000)));
        assert_eq!(next_medal(110_000, par), Some((Medal::Diamond, 100_000, 10_001)));
        assert_eq!(next_medal(90_000, par), None);
        assert!(Medal::Diamond > Medal::Gold && Medal::Silver > Medal::Bronze);
    }

    #[test]
    fn gate_timing_model() {
        // 300 m at 90 km/h = 12 s cruise + 1 s
        assert_eq!(timeout_ms(90, 300), 13_000);
        assert_eq!(gate_ms(4_000, 0, 13_000), 4_000);
        assert_eq!(gate_ms(4_000, 1_500, 13_000), 2_500, "pauses subtracted");
        assert_eq!(gate_ms(4_000, 9_000, 13_000), 300, "pause capped at wall time, floor 300");
        assert_eq!(gate_ms(-800, 0, 13_000), 300, "inside the 1 s lead");
        assert_eq!(gate_ms(60_000, 0, 13_000), 13_000, "capped at timeout");
    }

    #[test]
    fn splits_and_sum_of_best() {
        assert_eq!(split_boundaries(40), vec![8, 16, 24, 32, 40]);
        assert_eq!(split_boundaries(7), vec![2, 4, 6, 7]);
        assert_eq!(split_boundaries(4), vec![1, 2, 3, 4]);
        assert_eq!(split_boundaries(23), vec![5, 10, 15, 20, 23]);
        for n in 4..=40 {
            assert!(split_boundaries(n).len() <= 5);
            assert_eq!(split_boundaries(n).last(), Some(&n));
        }
        let a = [10, 25, 40];
        let b = [12, 22, 45];
        assert_eq!(durations(&a), vec![10, 15, 15]);
        assert_eq!(best_splits([&a[..], &b[..]]), vec![10, 10, 15]);
        assert_eq!(sum_of_best([&a[..], &b[..]]), Some(35));
        assert_eq!(sum_of_best(std::iter::empty::<&[i32]>()), None);
        let s = split_info(3, &b, 1, Some(&a), &[10, 15, 15]).expect("split");
        assert_eq!(s, SplitInfo { index: 2, cleared: 2, elapsed_ms: 22, split_ms: 10, pb_delta_ms: Some(-3), best: true });
        let s = split_info(3, &b, 0, None, &[]).expect("split");
        assert_eq!((s.pb_delta_ms, s.best), (None, true));
        assert!(split_info(3, &b, 0, None, &[11]).is_some_and(|s| !s.best));
        assert!(split_info(3, &b, 3, None, &[]).is_none());
    }

    #[test]
    fn rider_titles() {
        let fast = [(true, 1_200), (true, 1_900)];
        assert_eq!(titles(0, &fast, false, 1), vec![TITLE_CLEAN_RUN, TITLE_BLITZ]);
        assert_eq!(titles(5_000, &[(true, 1_200), (false, 900)], true, 3), vec![TITLE_COMEBACK]);
        assert_eq!(titles(5_000, &[(true, 2_000)], true, 2), Vec::<&str>::new());
    }
}
