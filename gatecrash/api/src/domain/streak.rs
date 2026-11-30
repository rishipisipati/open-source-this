//! Daily streak with freezes (ADR v2). Credit = the answer that makes a ride's 5th gate, on the
//! player's local day (IANA tz resolved by Postgres). Read-time view, no cron: a broken streak reads 0
//! and freezes already needed for missed days are not counted.

use chrono::NaiveDate;

/// Answered gates in one ride that credit the day.
pub const CREDIT_GATES: i32 = 5;
pub const MAX_FREEZES: i16 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Streak {
    pub current: i32,
    pub best: i32,
    pub freezes: i16,
    pub last_day: Option<NaiveDate>,
}

impl Streak {
    pub const EMPTY: Streak = Streak { current: 0, best: 0, freezes: 0, last_day: None };
}

/// Days strictly between `last` and `day` (0 when consecutive or same/earlier).
fn missed(last: NaiveDate, day: NaiveDate) -> i64 {
    ((day - last).num_days() - 1).max(0)
}

/// Credit local day `day`: same day no-op; next day +1; a gap of g missed days ≤ freezes spends g
/// freezes and +1; otherwise the streak restarts at 1. An earlier day (tz change) is a no-op.
pub fn credit(s: Streak, day: NaiveDate) -> Streak {
    let mut n = s;
    match s.last_day {
        Some(l) if day <= l => return s,
        Some(l) => {
            let g = missed(l, day);
            if g == 0 {
                n.current += 1;
            } else if g <= i64::from(s.freezes) {
                n.freezes -= g as i16;
                n.current += 1;
            } else {
                n.current = 1;
            }
        }
        None => n.current = 1,
    }
    n.last_day = Some(day);
    n.best = n.best.max(n.current);
    n
}

/// One more freeze, capped at 3.
pub fn add_freeze(s: Streak) -> Streak {
    Streak { freezes: (s.freezes + 1).min(MAX_FREEZES), ..s }
}

/// What the garage shows for local day `today`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct View {
    pub current: i32,
    pub best: i32,
    pub freezes: i16,
    pub today_done: bool,
    pub at_risk: bool,
}

pub fn view(s: Streak, today: NaiveDate) -> View {
    let (current, freezes, today_done) = match s.last_day {
        None => (0, s.freezes, false),
        Some(l) if l >= today => (s.current, s.freezes, true),
        Some(l) => {
            // Days before today without a credit; today itself can still be ridden.
            let g = missed(l, today);
            if g <= i64::from(s.freezes) {
                (s.current, s.freezes - g as i16, false)
            } else {
                (0, s.freezes, false)
            }
        }
    };
    View { current, best: s.best, freezes, today_done, at_risk: current > 0 && !today_done }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, day).unwrap_or_default()
    }

    #[test]
    fn credit_days_and_freezes() {
        let s = credit(Streak::EMPTY, d(1));
        assert_eq!((s.current, s.best, s.last_day), (1, 1, Some(d(1))));
        assert_eq!(credit(s, d(1)), s, "same day is a no-op");
        let s = credit(s, d(2));
        assert_eq!(s.current, 2);
        // one missed day (3rd) with a freeze: kept, freeze spent
        let s = credit(add_freeze(s), d(4));
        assert_eq!((s.current, s.freezes), (3, 0));
        // two missed days without freezes: restart
        let s = credit(s, d(7));
        assert_eq!((s.current, s.best), (1, 3));
        assert_eq!(credit(s, d(6)), s, "earlier day (tz change) is a no-op");
        let mut f = Streak::EMPTY;
        for _ in 0..5 {
            f = add_freeze(f);
        }
        assert_eq!(f.freezes, MAX_FREEZES);
    }

    #[test]
    fn read_time_view() {
        let s = Streak { current: 4, best: 6, freezes: 1, last_day: Some(d(10)) };
        assert_eq!(view(s, d(10)), View { current: 4, best: 6, freezes: 1, today_done: true, at_risk: false });
        assert_eq!(view(s, d(11)), View { current: 4, best: 6, freezes: 1, today_done: false, at_risk: true });
        // one missed day (11th) covered by the freeze
        assert_eq!(view(s, d(12)), View { current: 4, best: 6, freezes: 0, today_done: false, at_risk: true });
        // two missed days: broken
        assert_eq!(view(s, d(13)), View { current: 0, best: 6, freezes: 1, today_done: false, at_risk: false });
        assert_eq!(view(Streak::EMPTY, d(1)).current, 0);
        // view and credit agree: riding on the 12th keeps the streak
        assert_eq!(credit(s, d(12)).current, 5);
    }
}
