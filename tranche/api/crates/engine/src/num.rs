//! Exact rationals and the output rounding conventions of domain-math §0.
//!
//! Every engine quantity is a [`Q`] (an arbitrary-precision rational). Decimal strings from the
//! API convert to `Q` exactly; results are rounded exactly once, at output.

use num_bigint::BigInt;
use num_integer::Integer;
use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};

/// The exact rational type used everywhere in the engine.
pub type Q = BigRational;

/// Prices per share are emitted at this many decimal places (A3).
pub const PRICE_SCALE: u32 = 6;
/// Ratios and ownership are emitted at this many decimal places (A4).
pub const RATIO_SCALE: u32 = 10;
/// Money is emitted at this many decimal places (A5).
pub const MONEY_SCALE: u32 = 2;

/// An integer as a rational.
pub fn q(n: i64) -> Q {
    Q::from_integer(BigInt::from(n))
}

/// `num / den` as a rational. Panics never: a zero denominator yields zero.
pub fn frac(num: i64, den: i64) -> Q {
    if den == 0 {
        return Q::zero();
    }
    Q::new(BigInt::from(num), BigInt::from(den))
}

/// Parses a plain non-negative or negative decimal string (`"1"`, `"0.2"`, `"-3.50"`) exactly.
/// No exponents, separators or whitespace are accepted.
pub fn parse_decimal(s: &str) -> Option<Q> {
    let (neg, body) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s),
    };
    if body.is_empty() {
        return None;
    }
    let (int_part, frac_part) = match body.split_once('.') {
        Some((i, f)) => (i, f),
        None => (body, ""),
    };
    if int_part.is_empty() || !int_part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if body.contains('.') && frac_part.is_empty() {
        return None;
    }
    if !frac_part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let digits = format!("{int_part}{frac_part}");
    let n: BigInt = digits.parse().ok()?;
    let den = BigInt::from(10u32).pow(frac_part.len() as u32);
    let v = Q::new(n, den);
    Some(if neg { -v } else { v })
}

/// Number of decimal places written in a decimal string (`"1.250"` → 3).
pub fn decimal_places(s: &str) -> usize {
    s.split_once('.').map(|(_, f)| f.len()).unwrap_or(0)
}

/// Floor of a rational.
pub fn floor(x: &Q) -> BigInt {
    x.numer().div_floor(x.denom())
}

/// Ceiling of a rational.
pub fn ceil(x: &Q) -> BigInt {
    -((-x.numer()).div_floor(x.denom()))
}

/// Floor of a rational as i64 (saturating; share counts are bounded to 2^53 at the boundary).
pub fn floor_i64(x: &Q) -> i64 {
    floor(x).to_i64().unwrap_or(if x.is_negative() { i64::MIN } else { i64::MAX })
}

/// Ceiling of a rational as i64 (saturating).
pub fn ceil_i64(x: &Q) -> i64 {
    ceil(x).to_i64().unwrap_or(if x.is_negative() { i64::MIN } else { i64::MAX })
}

/// Rounds half away from zero to `dp` decimal places, returning the scaled integer.
fn round_scaled(x: &Q, dp: u32) -> BigInt {
    let scale = BigInt::from(10u32).pow(dp);
    let y = x * Q::from_integer(scale);
    let half = Q::new(BigInt::one(), BigInt::from(2));
    let n = floor(&(y.abs() + half));
    if y.is_negative() {
        -n
    } else {
        n
    }
}

/// Rounds half-up (away from zero) to `dp` places and returns the rounded rational.
pub fn round_half_up(x: &Q, dp: u32) -> Q {
    let scale = BigInt::from(10u32).pow(dp);
    Q::new(round_scaled(x, dp), scale)
}

/// Formats a rational rounded half-up to exactly `dp` decimal places (`"2.000000"`).
pub fn fmt_fixed(x: &Q, dp: u32) -> String {
    let n = round_scaled(x, dp);
    fmt_scaled(&n, dp)
}

/// Formats a scaled integer (value × 10^dp) as a decimal string with exactly `dp` places.
pub fn fmt_scaled(n: &BigInt, dp: u32) -> String {
    let neg = n.is_negative();
    let digits = n.abs().to_string();
    let dp = dp as usize;
    let body = if dp == 0 {
        digits
    } else if digits.len() <= dp {
        format!("0.{}{}", "0".repeat(dp - digits.len()), digits)
    } else {
        let (i, f) = digits.split_at(digits.len() - dp);
        format!("{i}.{f}")
    };
    if neg && n.abs() > BigInt::zero() {
        format!("-{body}")
    } else {
        body
    }
}

/// Money at 2 dp, half-up.
pub fn fmt_money(x: &Q) -> String {
    fmt_fixed(x, MONEY_SCALE)
}

/// Price at 6 dp, half-up.
pub fn fmt_price(x: &Q) -> String {
    fmt_fixed(x, PRICE_SCALE)
}

/// Ratio / ownership at 10 dp, half-up.
pub fn fmt_ratio(x: &Q) -> String {
    fmt_fixed(x, RATIO_SCALE)
}

/// A ratio input echoed back without padding: the shortest exact decimal if it terminates within
/// 10 dp, otherwise 10 dp rounded (`"1"`, `"0.2"`).
pub fn fmt_ratio_short(x: &Q) -> String {
    fmt_short(x, RATIO_SCALE)
}

/// Shortest exact decimal representation if one exists within `max_dp` places, else rounded.
pub fn fmt_short(x: &Q, max_dp: u32) -> String {
    for dp in 0..=max_dp {
        let scale = Q::from_integer(BigInt::from(10u32).pow(dp));
        let y = x * &scale;
        if y.is_integer() {
            return fmt_scaled(&y.to_integer(), dp);
        }
    }
    fmt_fixed(x, max_dp)
}

/// `a / b`, or zero when `b` is zero (ownership of an empty table is 0).
pub fn ratio(a: &Q, b: &Q) -> Q {
    if b.is_zero() {
        Q::zero()
    } else {
        a / b
    }
}

/// `a / b` for integer counts, zero when `b` is zero.
pub fn ratio_i(a: i64, b: i64) -> Q {
    frac(a, b)
}

/// Rational to money cents (floor), used by largest-remainder allocation.
pub fn to_cents_floor(x: &Q) -> BigInt {
    floor(&(x * Q::from_integer(BigInt::from(100))))
}

/// Formats an integer with thousands separators for explain text (`10140625` → `10,140,625`).
pub fn group_int(n: &BigInt) -> String {
    let neg = n.is_negative();
    let s = n.abs().to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if neg {
        format!("-{out}")
    } else {
        out
    }
}

/// Human formatting for explain `substituted` text: shares with separators.
pub fn human_shares(n: i64) -> String {
    group_int(&BigInt::from(n))
}

/// Human money for explain text: `$1,234.50`.
pub fn human_money(x: &Q) -> String {
    let s = fmt_money(x);
    let (i, f) = s.split_once('.').unwrap_or((s.as_str(), "00"));
    let neg = i.starts_with('-');
    let digits: BigInt = i.trim_start_matches('-').parse().unwrap_or_default();
    format!("{}${}.{}", if neg { "-" } else { "" }, group_int(&digits), f)
}

/// Human price for explain text: `$2.111117`.
pub fn human_price(x: &Q) -> String {
    format!("${}", fmt_price(x))
}

/// Converts an i64 share count to a rational.
pub fn shares(n: i64) -> Q {
    q(n)
}

/// A BigInt to i64, saturating.
pub fn big_to_i64(n: &BigInt) -> i64 {
    n.to_i64().unwrap_or(if n.is_negative() { i64::MIN } else { i64::MAX })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_formats() {
        assert_eq!(parse_decimal("0.2"), Some(frac(1, 5)));
        assert_eq!(parse_decimal("10"), Some(q(10)));
        assert_eq!(parse_decimal("-1.5"), Some(frac(-3, 2)));
        assert_eq!(parse_decimal("1."), None);
        assert_eq!(parse_decimal(".5"), None);
        assert_eq!(parse_decimal("1e5"), None);
        assert_eq!(parse_decimal(""), None);
        assert_eq!(fmt_price(&q(2)), "2.000000");
        assert_eq!(fmt_ratio(&frac(7, 15)), "0.4666666667");
        assert_eq!(fmt_ratio(&frac(-49, 120)), "-0.4083333333");
        assert_eq!(fmt_money(&frac(4_700_000, 3)), "1566666.67");
        assert_eq!(fmt_ratio(&q(0)), "0.0000000000");
        assert_eq!(fmt_ratio_short(&frac(1, 5)), "0.2");
        assert_eq!(fmt_ratio_short(&q(1)), "1");
        assert_eq!(fmt_fixed(&frac(1, 2), 0), "1");
        assert_eq!(fmt_fixed(&frac(-1, 2), 0), "-1");
    }

    #[test]
    fn floors_and_ceils() {
        assert_eq!(floor_i64(&frac(7, 2)), 3);
        assert_eq!(ceil_i64(&frac(7, 2)), 4);
        assert_eq!(floor_i64(&frac(-7, 2)), -4);
        assert_eq!(ceil_i64(&frac(-7, 2)), -3);
        assert_eq!(ceil_i64(&q(5)), 5);
    }

    #[test]
    fn human() {
        assert_eq!(human_shares(10_140_625), "10,140,625");
        assert_eq!(human_money(&q(24_000_000)), "$24,000,000.00");
        assert_eq!(human_money(&frac(-1, 2)), "-$0.50");
        assert_eq!(group_int(&BigInt::from(-1000)), "-1,000");
    }
}
