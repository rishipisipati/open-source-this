//! Integer money arithmetic. Prices are micro-dollars per gallon, totals are cents.

use crate::model::CostBreakdown;

/// Round-half-up (away from zero for negatives) integer division. `d` must be > 0.
pub fn div_round(n: i128, d: i128) -> i128 {
    if d <= 0 {
        return 0;
    }
    if n >= 0 {
        (n + d / 2) / d
    } else {
        -((-n + d / 2) / d)
    }
}

pub fn to_i64(v: i128) -> i64 {
    i64::try_from(v).unwrap_or(if v < 0 { i64::MIN } else { i64::MAX })
}

/// Cents for `gallons` at `micros_per_gal`: round_half_up(micros x gal / 10_000).
pub fn cents(micros_per_gal: i64, gallons: i32) -> i64 {
    to_i64(div_round(i128::from(micros_per_gal) * i128::from(gallons), 10_000))
}

/// Full breakdown; `total_cents` is the sum of the rounded components so the screen adds up.
pub fn breakdown(rack_micros: i64, freight_micros: i64, tax_micros: i64, gallons: i32) -> CostBreakdown {
    let rack_cents = cents(rack_micros, gallons);
    let freight_cents = cents(freight_micros, gallons);
    let tax_cents = cents(tax_micros, gallons);
    CostBreakdown {
        rack_micros,
        freight_micros,
        tax_micros,
        landed_micros: rack_micros + freight_micros + tax_micros,
        rack_cents,
        freight_cents,
        tax_cents,
        total_cents: rack_cents + freight_cents + tax_cents,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounding_half_up() {
        assert_eq!(div_round(15, 10), 2);
        assert_eq!(div_round(14, 10), 1);
        assert_eq!(div_round(-15, 10), -2);
        assert_eq!(div_round(5, 0), 0);
    }

    #[test]
    fn cents_of_a_load() {
        // 2.3417 $/gal x 3600 gal = 8430.12 $
        assert_eq!(cents(2_341_700, 3600), 843_012);
        // 0.0612 x 3600 = 220.32
        assert_eq!(cents(61_200, 3600), 22_032);
        // half cent rounds up: 0.000005 $/gal... 1 micro x 5000 gal = 0.5 cent
        assert_eq!(cents(1, 5000), 1);
        assert_eq!(cents(1, 4999), 0);
    }

    #[test]
    fn breakdown_adds_up() {
        let b = breakdown(2_341_700, 61_200, 184_000, 3600);
        assert_eq!(b.landed_micros, 2_586_900);
        assert_eq!(b.rack_cents, 843_012);
        assert_eq!(b.freight_cents, 22_032);
        assert_eq!(b.tax_cents, 66_240);
        assert_eq!(b.total_cents, 931_284);
    }
}
