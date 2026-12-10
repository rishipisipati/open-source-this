//! Exact rationals over i64 with checked arithmetic. Intermediates use i128 and the result is
//! reduced, then narrowed back to i64; anything that does not fit is `MathError::Overflow`.

use std::cmp::Ordering;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MathError {
    #[error("number too large")]
    Overflow,
    #[error("division by zero")]
    DivByZero,
}

/// Always reduced, `den > 0`, sign on `num`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rational {
    num: i64,
    den: i64,
}

fn gcd(mut a: i128, mut b: i128) -> i128 {
    a = a.abs();
    b = b.abs();
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a
}

// Checked arithmetic returns Result, so the std operator traits do not fit.
#[allow(clippy::should_implement_trait)]
impl Rational {
    pub const ZERO: Rational = Rational { num: 0, den: 1 };
    pub const ONE: Rational = Rational { num: 1, den: 1 };

    fn from_i128(num: i128, den: i128) -> Result<Self, MathError> {
        if den == 0 {
            return Err(MathError::DivByZero);
        }
        let g = gcd(num, den).max(1);
        let (mut n, mut d) = (num / g, den / g);
        if d < 0 {
            n = -n;
            d = -d;
        }
        Ok(Rational {
            num: i64::try_from(n).map_err(|_| MathError::Overflow)?,
            den: i64::try_from(d).map_err(|_| MathError::Overflow)?,
        })
    }

    pub fn new(num: i64, den: i64) -> Result<Self, MathError> {
        Self::from_i128(num.into(), den.into())
    }

    pub const fn int(n: i64) -> Self {
        Rational { num: n, den: 1 }
    }

    pub fn num(&self) -> i64 {
        self.num
    }
    pub fn den(&self) -> i64 {
        self.den
    }
    pub fn is_zero(&self) -> bool {
        self.num == 0
    }
    pub fn is_integer(&self) -> bool {
        self.den == 1
    }
    pub fn is_negative(&self) -> bool {
        self.num < 0
    }

    pub fn add(self, o: Self) -> Result<Self, MathError> {
        let n = i128::from(self.num) * i128::from(o.den) + i128::from(o.num) * i128::from(self.den);
        Self::from_i128(n, i128::from(self.den) * i128::from(o.den))
    }
    pub fn sub(self, o: Self) -> Result<Self, MathError> {
        self.add(o.neg()?)
    }
    pub fn mul(self, o: Self) -> Result<Self, MathError> {
        Self::from_i128(i128::from(self.num) * i128::from(o.num), i128::from(self.den) * i128::from(o.den))
    }
    pub fn div(self, o: Self) -> Result<Self, MathError> {
        if o.num == 0 {
            return Err(MathError::DivByZero);
        }
        Self::from_i128(i128::from(self.num) * i128::from(o.den), i128::from(self.den) * i128::from(o.num))
    }
    pub fn neg(self) -> Result<Self, MathError> {
        Ok(Rational { num: self.num.checked_neg().ok_or(MathError::Overflow)?, den: self.den })
    }
    pub fn abs(self) -> Result<Self, MathError> {
        if self.num < 0 {
            self.neg()
        } else {
            Ok(self)
        }
    }
    pub fn recip(self) -> Result<Self, MathError> {
        Self::ONE.div(self)
    }

    /// Exact value of a decimal literal such as "12", "0.25" or ".5".
    pub fn parse_decimal(s: &str) -> Result<Self, MathError> {
        let (int_part, frac_part) = match s.split_once('.') {
            Some((i, f)) => (i, f),
            None => (s, ""),
        };
        if int_part.len() + frac_part.len() > 18 {
            return Err(MathError::Overflow);
        }
        let digits = format!("{int_part}{frac_part}");
        let n: i64 = if digits.is_empty() { 0 } else { digits.parse().map_err(|_| MathError::Overflow)? };
        let den = 10i64.checked_pow(u32::try_from(frac_part.len()).map_err(|_| MathError::Overflow)?).ok_or(MathError::Overflow)?;
        Self::new(n, den)
    }

    /// ASCII text ("-3/4"), parseable by the solver grammar.
    pub fn text(&self) -> String {
        if self.den == 1 {
            self.num.to_string()
        } else {
            format!("{}/{}", self.num, self.den)
        }
    }

    /// Display with U+2212 minus ("−3/4").
    pub fn display(&self) -> String {
        self.text().replace('-', "\u{2212}")
    }

    pub fn to_f64(&self) -> f64 {
        self.num as f64 / self.den as f64
    }
}

impl PartialOrd for Rational {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Rational {
    fn cmp(&self, o: &Self) -> Ordering {
        (i128::from(self.num) * i128::from(o.den)).cmp(&(i128::from(o.num) * i128::from(self.den)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(n: i64, d: i64) -> Rational {
        Rational::new(n, d).unwrap()
    }

    #[test]
    fn reduces_and_normalizes_sign() {
        assert_eq!(r(6, -8), r(-3, 4));
        assert_eq!(r(-3, 4).num(), -3);
        assert_eq!(r(-3, 4).den(), 4);
        assert_eq!(r(0, -5), Rational::ZERO);
        assert_eq!(Rational::new(1, 0), Err(MathError::DivByZero));
    }

    #[test]
    fn arithmetic() {
        assert_eq!(r(1, 2).add(r(1, 3)).unwrap(), r(5, 6));
        assert_eq!(r(1, 2).sub(r(1, 3)).unwrap(), r(1, 6));
        assert_eq!(r(2, 3).mul(r(3, 4)).unwrap(), r(1, 2));
        assert_eq!(r(2, 3).div(r(4, 3)).unwrap(), r(1, 2));
        assert_eq!(r(2, 3).div(Rational::ZERO), Err(MathError::DivByZero));
        assert!(r(1, 3) < r(1, 2));
        assert!(r(-1, 2) < Rational::ZERO);
    }

    #[test]
    fn overflow_is_an_error() {
        let big = Rational::int(i64::MAX);
        assert_eq!(big.add(Rational::ONE), Err(MathError::Overflow));
        assert_eq!(big.mul(Rational::int(2)), Err(MathError::Overflow));
        assert_eq!(Rational::int(i64::MIN).neg(), Err(MathError::Overflow));
        // i128 intermediates: this fits after reduction
        assert_eq!(big.mul(r(1, 7)).unwrap().mul(Rational::int(7)).unwrap(), big);
    }

    #[test]
    fn decimals_and_rendering() {
        assert_eq!(Rational::parse_decimal("0.25").unwrap(), r(1, 4));
        assert_eq!(Rational::parse_decimal(".5").unwrap(), r(1, 2));
        assert_eq!(Rational::parse_decimal("12").unwrap(), Rational::int(12));
        assert_eq!(Rational::parse_decimal("99999999999999999999"), Err(MathError::Overflow));
        assert_eq!(r(-3, 4).display(), "\u{2212}3/4");
        assert_eq!(r(-3, 4).text(), "-3/4");
        assert_eq!(Rational::int(5).display(), "5");
    }
}
