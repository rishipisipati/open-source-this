//! Money and rate arithmetic. Integer cents (`i64`) and basis points (`i32`) only; no floats.

/// Money in integer cents.
pub type Cents = i64;
/// Basis points: 10000 = 100% (rates) or 1.00x (ROI).
pub type Bps = i32;

/// The ONE rounding rule (ADR §4): `floor((2*num*10000 + den) / (2*den))`, i128 intermediate,
/// round half up. `den == 0` gives `None`. Inputs are expected non-negative; negative inputs are
/// handled by [`signed_ratio_bps`].
pub fn ratio_bps(num: i64, den: i64) -> Option<Bps> {
    if den == 0 {
        return None;
    }
    if num < 0 || den < 0 {
        return signed_ratio_bps(num, den);
    }
    let n = 2 * i128::from(num) * 10_000 + i128::from(den);
    let d = 2 * i128::from(den);
    clamp_i32(n.div_euclid(d))
}

/// Signed ratio in bps, rounding half away from zero (KPI deltas).
pub fn signed_ratio_bps(num: i64, den: i64) -> Option<Bps> {
    if den == 0 {
        return None;
    }
    let negative = (num < 0) != (den < 0);
    let n = i128::from(num).abs();
    let d = i128::from(den).abs();
    let mag = (2 * n * 10_000 + d) / (2 * d);
    clamp_i32(if negative { -mag } else { mag })
}

/// `(value - previous) / previous` in bps; `None` when previous is 0 or unknown.
pub fn delta_bps(value: Option<i64>, previous: Option<i64>) -> Option<Bps> {
    match (value, previous) {
        (Some(v), Some(p)) if p != 0 => signed_ratio_bps(v.checked_sub(p)?, p),
        _ => None,
    }
}

/// Commission on an order: `round_half_up(gmv * bps / 10000)`.
pub fn commission_cents(gmv_cents: Cents, commission_bps: Bps) -> Cents {
    let n = i128::from(gmv_cents) * i128::from(commission_bps);
    let v = (2 * n + 10_000) / 20_000;
    i64::try_from(v).unwrap_or(i64::MAX)
}

/// Render a commission rate for templates: 1500 -> "15%", 1250 -> "12.5%", 1234 -> "12.34%".
pub fn format_percent(bps: Bps) -> String {
    let whole = bps / 100;
    let frac = (bps % 100).abs();
    if frac == 0 {
        format!("{whole}%")
    } else if frac % 10 == 0 {
        format!("{whole}.{}%", frac / 10)
    } else {
        format!("{whole}.{frac:02}%")
    }
}

fn clamp_i32(v: i128) -> Option<i32> {
    Some(v.clamp(i128::from(i32::MIN), i128::from(i32::MAX)) as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratio_rounds_half_up() {
        assert_eq!(ratio_bps(1, 3), Some(3333));
        assert_eq!(ratio_bps(2, 3), Some(6667));
        // exactly half a bp rounds up: 1/20000 = 0.5 bp
        assert_eq!(ratio_bps(1, 20_000), Some(1));
        assert_eq!(ratio_bps(1, 20_001), Some(0));
        assert_eq!(ratio_bps(214_000, 8_240), Some(259_709));
        assert_eq!(ratio_bps(0, 5), Some(0));
        assert_eq!(ratio_bps(5, 0), None);
    }

    #[test]
    fn ratio_handles_large_values_without_overflow() {
        assert_eq!(ratio_bps(i64::MAX / 2, i64::MAX / 2), Some(10_000));
        assert_eq!(ratio_bps(i64::MAX, 1), Some(i32::MAX));
    }

    #[test]
    fn signed_rounds_half_away_from_zero() {
        assert_eq!(signed_ratio_bps(-1, 20_000), Some(-1));
        assert_eq!(signed_ratio_bps(1, 20_000), Some(1));
        assert_eq!(signed_ratio_bps(-1, 3), Some(-3333));
        assert_eq!(delta_bps(Some(942_000), Some(1_010_000)), Some(-673));
        assert_eq!(delta_bps(Some(7_895_000), Some(7_049_100)), Some(1200));
        assert_eq!(delta_bps(Some(5), Some(0)), None);
        assert_eq!(delta_bps(None, Some(1)), None);
    }

    #[test]
    fn commission_rounds_half_up() {
        assert_eq!(commission_cents(6800, 1500), 1020);
        assert_eq!(commission_cents(1, 5000), 1); // 0.5 -> 1
        assert_eq!(commission_cents(1, 4999), 0);
        assert_eq!(commission_cents(3333, 1250), 417); // 416.625
    }

    #[test]
    fn percent_formatting() {
        assert_eq!(format_percent(1500), "15%");
        assert_eq!(format_percent(1250), "12.5%");
        assert_eq!(format_percent(1234), "12.34%");
        assert_eq!(format_percent(5), "0.05%");
    }
}
