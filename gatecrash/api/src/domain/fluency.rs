//! Fluency per player × item (ADR v2): New → Learned (first correct) → Fluent (fast correct on 2
//! distinct rides) → Locked in (fast correct ≥ 3 days after becoming Fluent). No demotion; θ unaffected.
//! fast = correct ∧ gate_ms ≤ (words / 2.5 + 1.5) s, measured with the server gate time.

use chrono::{DateTime, Duration, Utc};

/// Days between becoming Fluent and the fast answer that locks an item in.
pub const LOCK_AFTER_DAYS: i64 = 3;
/// Distinct rides with a fast correct answer needed for Fluent.
pub const FAST_RIDES: i16 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    New,
    Learned,
    Fluent,
    Locked,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::New => "new",
            Level::Learned => "learned",
            Level::Fluent => "fluent",
            Level::Locked => "locked",
        }
    }
}

/// Fluent-time limit for an item: round((words / 2.5 + 1.5) s).
pub fn fluent_ms(words: usize) -> i32 {
    ((words as f64 / 2.5 + 1.5) * 1000.0).round() as i32
}

/// One `item_fluency` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fluency {
    pub learned_at: DateTime<Utc>,
    pub fast_rides: i16,
    pub last_fast_ride_id: Option<i64>,
    pub fluent_at: Option<DateTime<Utc>>,
    pub locked_at: Option<DateTime<Utc>>,
}

impl Fluency {
    pub fn level(&self) -> Level {
        if self.locked_at.is_some() {
            Level::Locked
        } else if self.fluent_at.is_some() {
            Level::Fluent
        } else {
            Level::Learned
        }
    }
}

pub fn level_of(f: Option<&Fluency>) -> Level {
    f.map_or(Level::New, Fluency::level)
}

/// Apply one answer. Returns the new row (None = unchanged / still New) and the raised level, if any.
pub fn update(
    prev: Option<&Fluency>,
    correct: bool,
    gate_ms: i32,
    words: usize,
    ride_id: i64,
    now: DateTime<Utc>,
) -> (Option<Fluency>, Option<Level>) {
    if !correct {
        return (None, None);
    }
    let before = level_of(prev);
    let mut f = prev.cloned().unwrap_or(Fluency {
        learned_at: now,
        fast_rides: 0,
        last_fast_ride_id: None,
        fluent_at: None,
        locked_at: None,
    });
    let fast = gate_ms <= fluent_ms(words);
    if fast {
        match f.fluent_at {
            None => {
                if f.last_fast_ride_id != Some(ride_id) {
                    f.fast_rides = (f.fast_rides + 1).min(FAST_RIDES);
                    f.last_fast_ride_id = Some(ride_id);
                    if f.fast_rides >= FAST_RIDES {
                        f.fluent_at = Some(now);
                    }
                }
            }
            Some(at) => {
                if f.locked_at.is_none() && now >= at + Duration::days(LOCK_AFTER_DAYS) {
                    f.locked_at = Some(now);
                }
            }
        }
    }
    let after = f.level();
    let changed = prev != Some(&f);
    (changed.then_some(f), (after > before).then_some(after))
}

/// Items per level of a bank: (new, learned, fluent, locked); new = item_count − rows.
pub fn counts(item_count: i64, learned: i64, fluent: i64, locked: i64) -> [i64; 4] {
    [(item_count - learned - fluent - locked).max(0), learned, fluent, locked]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_progress_and_never_demote() {
        let t0 = DateTime::<Utc>::from_timestamp(1_700_000_000, 0).unwrap_or_default();
        let words = 10; // fluent limit 5.5 s
        assert_eq!(fluent_ms(words), 5_500);
        // wrong: nothing
        assert_eq!(update(None, false, 1_000, words, 1, t0), (None, None));
        // slow correct: learned
        let (f, up) = update(None, true, 9_000, words, 1, t0);
        assert_eq!(up, Some(Level::Learned));
        let f = f.expect("row");
        assert_eq!((f.fast_rides, f.level()), (0, Level::Learned));
        // fast on ride 1, again on ride 1 -> counts once
        let (f, up) = update(Some(&f), true, 5_500, words, 1, t0);
        let f = f.expect("row");
        assert_eq!((f.fast_rides, up), (1, None));
        let (same, up) = update(Some(&f), true, 4_000, words, 1, t0);
        assert_eq!((same, up), (None, None));
        // fast on ride 2 -> fluent
        let t1 = t0 + Duration::hours(5);
        let (f, up) = update(Some(&f), true, 4_000, words, 2, t1);
        let f = f.expect("row");
        assert_eq!((up, f.fluent_at), (Some(Level::Fluent), Some(t1)));
        // fast < 3 days later: still fluent; slow after 3 days: still fluent; wrong: no demotion
        assert_eq!(update(Some(&f), true, 4_000, words, 3, t1 + Duration::days(2)), (None, None));
        assert_eq!(update(Some(&f), true, 9_000, words, 3, t1 + Duration::days(4)), (None, None));
        assert_eq!(update(Some(&f), false, 100, words, 3, t1 + Duration::days(4)), (None, None));
        let (f, up) = update(Some(&f), true, 5_000, words, 4, t1 + Duration::days(3));
        assert_eq!(up, Some(Level::Locked));
        assert_eq!(level_of(f.as_ref()), Level::Locked);
        assert_eq!(level_of(None), Level::New);
        assert_eq!(counts(40, 10, 5, 2), [23, 10, 5, 2]);
    }
}
