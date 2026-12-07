//! Small shared helpers: hashing, random tokens, time conversions.

use chrono::{DateTime, Duration, Utc};
use rand::rngs::OsRng;
use rand::{Rng, RngCore};
use sha2::{Digest, Sha256};

pub fn sha256(bytes: &[u8]) -> Vec<u8> {
    Sha256::digest(bytes).to_vec()
}

/// `n` random bytes from the OS CSPRNG.
pub fn random_bytes(n: usize) -> Vec<u8> {
    let mut buf = vec![0u8; n];
    OsRng.fill_bytes(&mut buf);
    buf
}

const BASE62: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

/// `len` random base62 characters (OS CSPRNG, uniform).
pub fn random_base62(len: usize) -> String {
    let mut rng = OsRng;
    (0..len)
        .map(|_| char::from(BASE62[rng.gen_range(0..BASE62.len())]))
        .collect()
}

/// Unix seconds -> UTC timestamp (clamped to the epoch on overflow).
pub fn from_unix(secs: i64) -> DateTime<Utc> {
    DateTime::from_timestamp(secs, 0).unwrap_or_default()
}

pub fn days(n: i64) -> Duration {
    Duration::days(n)
}

/// Quarantine state from its expiry: expired, expiring (within 3 days) or active.
pub fn quarantine_state(expires_at: DateTime<Utc>, now: DateTime<Utc>) -> &'static str {
    if expires_at <= now {
        "expired"
    } else if expires_at <= now + Duration::days(3) {
        "expiring"
    } else {
        "active"
    }
}

/// Truncate to at most `max` bytes on a char boundary.
pub fn truncate(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base62_tokens_have_requested_length_and_alphabet() {
        let t = random_base62(32);
        assert_eq!(t.len(), 32);
        assert!(t.bytes().all(|b| b.is_ascii_alphanumeric()));
    }

    #[test]
    fn truncate_respects_char_boundaries() {
        assert_eq!(truncate("héllo", 2), "h");
        assert_eq!(truncate("abc", 10), "abc");
    }

    #[test]
    fn quarantine_states() {
        let now = from_unix(1_000_000);
        assert_eq!(quarantine_state(now, now), "expired");
        assert_eq!(quarantine_state(now + Duration::hours(20), now), "expiring");
        assert_eq!(quarantine_state(now + Duration::days(10), now), "active");
    }
}
