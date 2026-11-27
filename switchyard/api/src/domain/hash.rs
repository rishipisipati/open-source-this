//! Deterministic holdout assignment (ADR §4):
//! `held = u64(sha256(profile_id ‖ journey_id ‖ seed)[0..8]) % 10_000 < percent * 100`
//! (ids and seed as 8-byte big-endian). Same inputs -> same arm in simulate and live.

use sha2::{Digest, Sha256};

pub fn bucket(profile_id: i64, journey_id: i64, seed: i64) -> u64 {
    let mut h = Sha256::new();
    h.update(profile_id.to_be_bytes());
    h.update(journey_id.to_be_bytes());
    h.update(seed.to_be_bytes());
    let d = h.finalize();
    let mut b = [0u8; 8];
    b.copy_from_slice(&d[..8]);
    u64::from_be_bytes(b) % 10_000
}

pub fn is_held(profile_id: i64, journey_id: i64, seed: i64, percent: u32) -> bool {
    bucket(profile_id, journey_id, seed) < u64::from(percent) * 100
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_and_close_to_percent() {
        assert_eq!(is_held(17, 1, 42, 10), is_held(17, 1, 42, 10));
        let held = (1..=20_000).filter(|p| is_held(*p, 1, 42, 10)).count();
        assert!((1_800..2_200).contains(&held), "{held}");
        let reshuffled = (1..=1000).filter(|p| is_held(*p, 1, 42, 10) != is_held(*p, 1, 43, 10)).count();
        assert!(reshuffled > 50, "changing the seed reshuffles");
    }
}
