//! Deterministic, dependency-free RNG (SplitMix64). Streams are derived per (ride seed, gate seq) so a
//! ride is reproducible step by step. Not cryptographic; only for selection, shuffles and the demo seed.

pub const STREAM_SELECTION: u64 = 1;
pub const STREAM_SHUFFLE: u64 = 2;
pub const STREAM_SIM: u64 = 3;
/// Speedrun course order (seeded by the course seed, seq 0).
pub const STREAM_COURSE: u64 = 4;
/// Rematch delay after a wrong answer (3-5 gates).
pub const STREAM_REMATCH: u64 = 5;
/// Road curve direction.
pub const STREAM_CURVE: u64 = 6;

pub fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(splitmix64(seed))
    }

    /// Per-gate stream: identical for the same (seed, seq, stream).
    pub fn for_gate(seed: i64, seq: i32, stream: u64) -> Self {
        Rng::new((seed as u64) ^ ((seq as u64) << 8) ^ stream.wrapping_mul(0x0100_0000_01B3))
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        splitmix64(self.0)
    }

    /// Uniform integer in [0, n). `n` must be > 0 (returns 0 otherwise).
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            return 0;
        }
        (self.next_u64() % n as u64) as usize
    }

    /// Uniform float in [0, 1).
    pub fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_and_in_range() {
        let mut a = Rng::for_gate(42, 3, STREAM_SHUFFLE);
        let mut b = Rng::for_gate(42, 3, STREAM_SHUFFLE);
        let mut c = Rng::for_gate(42, 4, STREAM_SHUFFLE);
        let xa: Vec<u64> = (0..5).map(|_| a.next_u64()).collect();
        let xb: Vec<u64> = (0..5).map(|_| b.next_u64()).collect();
        let xc: Vec<u64> = (0..5).map(|_| c.next_u64()).collect();
        assert_eq!(xa, xb);
        assert_ne!(xa, xc);
        let mut r = Rng::new(7);
        for _ in 0..1000 {
            assert!(r.below(5) < 5);
            let u = r.unit();
            assert!((0.0..1.0).contains(&u));
        }
    }
}
