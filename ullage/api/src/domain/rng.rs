//! Deterministic pseudo-random numbers (SplitMix64). Stable across platforms and crate
//! versions, so the same seed always yields the same demo data and simulator steps.

/// SplitMix64 finaliser: a good 64-bit mix of `x`.
pub fn mix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// Hash of a seed and a key tuple: the simulator keys noise by (seed, step, tank).
pub fn keyed(seed: i64, a: i64, b: i64) -> u64 {
    mix(mix(mix(seed as u64) ^ (a as u64)) ^ (b as u64))
}

/// Uniform integer in `lo..=hi` from a hash.
pub fn range_from(h: u64, lo: i64, hi: i64) -> i64 {
    if hi <= lo {
        return lo;
    }
    let span = (hi - lo + 1) as u64;
    lo + (h % span) as i64
}

/// Sequential generator for seed data.
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: i64) -> Self {
        Rng(mix(seed as u64))
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        mix(self.0)
    }
    /// Uniform integer in `lo..=hi`.
    pub fn range(&mut self, lo: i64, hi: i64) -> i64 {
        let h = self.next_u64();
        range_from(h, lo, hi)
    }
    pub fn range_i32(&mut self, lo: i32, hi: i32) -> i32 {
        i32::try_from(self.range(i64::from(lo), i64::from(hi))).unwrap_or(lo)
    }
}

/// Sales noise factor in per-mille (850..=1150) for one tank-hour of a step.
pub fn draw_noise_milli(seed: i64, step_index: i64, tank_id: i64) -> i64 {
    range_from(keyed(seed, step_index, tank_id), 850, 1150)
}

/// Gallons drawn in one hour at `rate` gal/h with `noise_milli`.
pub fn hour_draw(rate: i32, noise_milli: i64) -> i32 {
    i32::try_from(i64::from(rate.max(0)) * noise_milli / 1000).unwrap_or(0)
}

/// Next day's rack price: seeded random walk of up to +/- 1.2 cents, kept 4-decimal
/// (multiple of 100 micros) and above 0.10 $/gal.
pub fn price_walk(prev_micros: i64, seed: i64, day_ordinal: i64, key: i64) -> i64 {
    let step = range_from(keyed(seed, day_ordinal, key), -120, 120) * 100;
    let p = ((prev_micros + step) / 100) * 100;
    p.max(100_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_and_in_range() {
        assert_eq!(draw_noise_milli(42, 3, 7), draw_noise_milli(42, 3, 7));
        for i in 0..1000 {
            let n = draw_noise_milli(42, i, 7);
            assert!((850..=1150).contains(&n));
        }
        let mut a = Rng::new(42);
        let mut b = Rng::new(42);
        assert_eq!(a.range(0, 100), b.range(0, 100));
        assert_ne!(Rng::new(1).next_u64(), Rng::new(2).next_u64());
        assert_eq!(range_from(5, 3, 3), 3);
    }

    #[test]
    fn draw_and_price_walk() {
        assert_eq!(hour_draw(300, 1000), 300);
        assert_eq!(hour_draw(300, 850), 255);
        assert_eq!(hour_draw(-5, 1000), 0);
        for d in 0..200 {
            let p = price_walk(2_341_700, 42, d, 9);
            assert_eq!(p % 100, 0);
            assert!((2_341_700 - 12_000..=2_341_700 + 12_000).contains(&p));
        }
        assert_eq!(price_walk(100_000, 1, 1, 1).max(100_000), price_walk(100_000, 1, 1, 1));
    }
}
