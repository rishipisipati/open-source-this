//! Vesting: cliff + periodic schedule as of a date (domain-math §2).

use chrono::{Datelike, Months, NaiveDate};

/// Last day of a month.
pub fn last_day_of_month(year: i32, month: u32) -> u32 {
    let (ny, nm) = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
    NaiveDate::from_ymd_opt(ny, nm, 1)
        .and_then(|d| d.pred_opt())
        .map(|d| d.day())
        .unwrap_or(28)
}

/// Whole months elapsed from `start` to `as_of` (−1 when `as_of < start`).
pub fn months_elapsed(start: NaiveDate, as_of: NaiveDate) -> i64 {
    if as_of < start {
        return -1;
    }
    let mut m = (as_of.year() as i64 - start.year() as i64) * 12 + (as_of.month() as i64 - start.month() as i64);
    let anchor = start.day().min(last_day_of_month(as_of.year(), as_of.month()));
    if as_of.day() < anchor {
        m -= 1;
    }
    m
}

/// `start` plus `n` months, clamping the day to the month's end (Jan 31 + 1 → Feb 28/29).
pub fn add_months(start: NaiveDate, n: u32) -> NaiveDate {
    start.checked_add_months(Months::new(n)).unwrap_or(start)
}

/// Frequency in months for the API's `vestingFrequency` value.
pub fn frequency_months(freq: &str) -> Option<u32> {
    match freq {
        "monthly" => Some(1),
        "quarterly" => Some(3),
        "annually" => Some(12),
        _ => None,
    }
}

/// Vesting terms of a grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Terms {
    pub quantity: i64,
    pub start: NaiveDate,
    pub months: u32,
    pub cliff: u32,
    pub frequency: u32,
}

impl Terms {
    /// Cumulative vested (including exercised) as of `as_of`, stopping at `termination` if set.
    pub fn vested(&self, as_of: NaiveDate, termination: Option<NaiveDate>) -> i64 {
        let d = match termination {
            Some(t) if t < as_of => t,
            _ => as_of,
        };
        let m = months_elapsed(self.start, d);
        if m < 0 || m < self.cliff as i64 || self.months == 0 {
            return 0;
        }
        let f = self.frequency.max(1) as i64;
        let capped = m.min(self.months as i64);
        let m_f = (capped / f) * f;
        // floor(Q · m_f / M) with i128 to avoid overflow.
        ((self.quantity as i128 * m_f as i128) / self.months as i128) as i64
    }

    /// The cliff date (`None` when there is no cliff).
    pub fn cliff_date(&self) -> Option<NaiveDate> {
        if self.cliff == 0 {
            None
        } else {
            Some(add_months(self.start, self.cliff))
        }
    }

    /// Fully vested date.
    pub fn end_date(&self) -> NaiveDate {
        add_months(self.start, self.months)
    }

    /// One point per vesting period from the start to the end (the start carries 0).
    pub fn schedule(&self) -> Vec<(NaiveDate, i64)> {
        let f = self.frequency.max(1);
        let mut out = vec![(self.start, 0)];
        let mut k = f;
        while k <= self.months {
            if k >= self.cliff {
                let d = add_months(self.start, k);
                out.push((d, self.vested(d, None)));
            }
            k += f;
        }
        if !self.months.is_multiple_of(f) {
            let d = self.end_date();
            out.push((d, self.vested(d, None)));
        }
        out
    }

    /// Typical installment after the cliff.
    pub fn per_period(&self) -> i64 {
        if self.months == 0 {
            return 0;
        }
        let f = self.frequency.max(1) as i128;
        ((self.quantity as i128 * f) / self.months as i128) as i64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn t(q: i64, s: &str) -> Terms {
        Terms { quantity: q, start: d(s), months: 48, cliff: 12, frequency: 1 }
    }

    /// Fixture `vesting_01` (domain-math Example 1b, all 10 rows).
    #[test]
    fn vesting_01() {
        let g = t(48_000, "2024-03-01");
        assert_eq!(months_elapsed(g.start, d("2025-02-28")), 11);
        assert_eq!(g.vested(d("2025-02-28"), None), 0);
        assert_eq!(months_elapsed(g.start, d("2025-03-01")), 12);
        assert_eq!(g.vested(d("2025-03-01"), None), 12_000);
        assert_eq!(months_elapsed(g.start, d("2025-06-30")), 15);
        assert_eq!(g.vested(d("2025-06-30"), None), 15_000);
        assert_eq!(months_elapsed(g.start, d("2029-03-01")), 60);
        assert_eq!(g.vested(d("2029-03-01"), None), 48_000);

        let h = t(10_000, "2024-01-15");
        assert_eq!(months_elapsed(h.start, d("2025-02-14")), 12);
        assert_eq!(h.vested(d("2025-02-14"), None), 2_500);
        assert_eq!(months_elapsed(h.start, d("2025-02-15")), 13);
        assert_eq!(h.vested(d("2025-02-15"), None), 2_708);
        assert_eq!(months_elapsed(h.start, d("2028-01-15")), 48);
        assert_eq!(h.vested(d("2028-01-15"), None), 10_000);

        assert_eq!(months_elapsed(d("2024-01-31"), d("2024-02-28")), 0);
        assert_eq!(months_elapsed(d("2024-01-31"), d("2024-02-29")), 1);
        assert_eq!(months_elapsed(d("2024-01-31"), d("2025-02-28")), 13);
    }

    #[test]
    fn before_start_and_termination_and_quarterly() {
        let g = t(48_000, "2024-03-01");
        assert_eq!(months_elapsed(g.start, d("2024-02-01")), -1);
        assert_eq!(g.vested(d("2024-02-01"), None), 0);
        assert_eq!(g.vested(d("2029-01-01"), Some(d("2025-06-30"))), 15_000);
        let qtr = Terms { frequency: 3, ..g };
        assert_eq!(qtr.vested(d("2025-05-31"), None), 12_000);
        assert_eq!(qtr.vested(d("2025-06-01"), None), 15_000);
    }

    #[test]
    fn schedule_points() {
        let g = t(48_000, "2024-03-01");
        let s = g.schedule();
        assert_eq!(s.first(), Some(&(d("2024-03-01"), 0)));
        assert_eq!(s[1], (d("2025-03-01"), 12_000));
        assert_eq!(s.last(), Some(&(d("2028-03-01"), 48_000)));
        assert_eq!(s.len(), 1 + 37);
        assert_eq!(g.per_period(), 1_000);
        assert_eq!(g.cliff_date(), Some(d("2025-03-01")));
        assert_eq!(add_months(d("2024-01-31"), 1), d("2024-02-29"));
    }
}
