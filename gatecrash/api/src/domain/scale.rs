//! Friendly rating scale: rating = clamp(round(1000 + 200θ), 200, 1800), band ± round(200·SE).

pub fn rating(theta: f64) -> i32 {
    (1000.0 + 200.0 * theta).round().clamp(200.0, 1800.0) as i32
}

pub fn rating_pm(se: f64) -> i32 {
    (200.0 * se).round().max(0.0) as i32
}

/// (lo, hi) band for the θ trace.
pub fn band(theta: f64, se: f64) -> (i32, i32) {
    let r = rating(theta);
    let pm = rating_pm(se);
    (r - pm, r + pm)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mapping() {
        assert_eq!(rating(0.0), 1000);
        assert_eq!(rating(0.61), 1122);
        assert_eq!(rating(-0.0025), 1000); // 999.5 rounds away from zero
        assert_eq!(rating(-9.0), 200);
        assert_eq!(rating(9.0), 1800);
        assert_eq!(rating_pm(0.83), 166);
        assert_eq!(band(0.61, 0.83), (956, 1288));
    }
}
