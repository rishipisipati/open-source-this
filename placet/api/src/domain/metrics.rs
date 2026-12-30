//! Insights arithmetic: integer basis points (null under 5), override-rate ordering.

pub const MIN_DENOMINATOR: i64 = 5;

/// `num / den` in basis points, rounded half up; `None` when `den < 5`.
pub fn rate_bp(num: i64, den: i64) -> Option<i64> {
    if den < MIN_DENOMINATOR || num < 0 {
        return None;
    }
    Some(((num * 10_000 + den / 2) / den).min(10_000))
}

/// Override-rate row ordering: rate desc (null last), then overridden desc, then the given tiebreak.
pub fn override_order(a: (Option<i64>, i64), b: (Option<i64>, i64)) -> std::cmp::Ordering {
    let ra = a.0.unwrap_or(-1);
    let rb = b.0.unwrap_or(-1);
    rb.cmp(&ra).then(b.1.cmp(&a.1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basis_points() {
        assert_eq!(rate_bp(45, 48), Some(9375));
        assert_eq!(rate_bp(21, 52), Some(4038));
        assert_eq!(rate_bp(6, 17), Some(3529));
        assert_eq!(rate_bp(2, 3), None);
        assert_eq!(rate_bp(5, 5), Some(10_000));
        assert_eq!(rate_bp(1, 8), Some(1250));
        assert_eq!(rate_bp(1, 6), Some(1667));
    }

    #[test]
    fn ordering_puts_null_last() {
        let mut v = vec![(None, 3), (Some(5000), 1), (Some(5000), 4), (Some(9000), 0)];
        v.sort_by(|a, b| override_order(*a, *b));
        assert_eq!(v, vec![(Some(9000), 0), (Some(5000), 4), (Some(5000), 1), (None, 3)]);
    }
}
