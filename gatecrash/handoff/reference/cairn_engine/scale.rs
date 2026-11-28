//! Cairn Scale mapping (ADR §4).

/// CS = clamp(round(500 + 100·θ), 100, 900), round half away from zero.
pub fn cs(theta: f64) -> i32 {
    ((500.0 + 100.0 * theta).round()).clamp(100.0, 900.0) as i32
}

/// cs_se = round(100·SE).
pub fn cs_se(se: f64) -> i32 {
    (100.0 * se).round() as i32
}

/// Round to `dp` decimals (display helper).
pub fn round_dp(x: f64, dp: i32) -> f64 {
    let f = 10f64.powi(dp);
    (x * f).round() / f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cs_mapping() {
        assert_eq!(cs(0.0), 500);
        assert_eq!(cs(-0.48), 452);
        assert_eq!(cs(0.005), 501); // 500.5 rounds away from zero
        assert_eq!(cs(-6.0), 100);
        assert_eq!(cs(6.0), 900);
        assert_eq!(cs_se(0.29), 29);
        assert_eq!(cs_se(0.2851), 29);
        assert_eq!(round_dp(2.84, 1), 2.8);
    }
}
