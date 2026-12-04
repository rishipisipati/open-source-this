//! Passwords (argon2id), opaque session tokens, access codes and an in-process rate limiter.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use argon2::password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use rand::Rng;
use sha2::{Digest, Sha256};

use crate::config::check_password_policy;

fn argon() -> Result<Argon2<'static>, String> {
    let params = Params::new(19 * 1024, 2, 1, None).map_err(|e| e.to_string())?;
    Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
}

/// Hash a password after enforcing the length policy (every path that sets a password uses this).
pub fn hash_password(pw: &str) -> Result<String, String> {
    check_password_policy(pw)?;
    let salt = SaltString::generate(&mut OsRng);
    argon()?.hash_password(pw.as_bytes(), &salt).map(|h| h.to_string()).map_err(|e| e.to_string())
}

pub fn verify_password(pw: &str, phc: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(phc) else { return false };
    match argon() {
        Ok(a) => a.verify_password(pw.as_bytes(), &parsed).is_ok(),
        Err(_) => false,
    }
}

/// A fixed hash used to equalise timing when the email is unknown.
pub const DUMMY_HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$c29tZXNhbHRzb21lc2FsdA$7m3GQbmxR5vdmWYbG6Lw0UQ4QYcJsr1dWVa1FTjOEZ8";

/// New opaque 256-bit token (hex) and its SHA-256 (what the database stores).
pub fn new_token() -> (String, Vec<u8>) {
    let bytes: [u8; 32] = rand::thread_rng().gen();
    let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let hash = hash_token(&token);
    (token, hash)
}

pub fn hash_token(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

/// Crockford base32 alphabet (no I, L, O, U).
const CROCKFORD: &[u8] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Random access code PLX-XXXX-XXXX from the given RNG.
pub fn access_code<R: Rng>(rng: &mut R) -> String {
    let mut s = String::from("PLX-");
    for i in 0..8 {
        if i == 4 {
            s.push('-');
        }
        s.push(char::from(CROCKFORD[rng.gen_range(0..CROCKFORD.len())]));
    }
    s
}

/// Canonicalise user input: case-insensitive, dashes/spaces optional. None if malformed.
pub fn normalize_access_code(input: &str) -> Option<String> {
    let compact: String = input.chars().filter(|c| !matches!(c, '-' | ' ')).map(|c| c.to_ascii_uppercase()).collect();
    if compact.len() != 11 || !compact.starts_with("PLX") || !compact.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    Some(format!("PLX-{}-{}", &compact[3..7], &compact[7..11]))
}

/// Sliding-window failure counter. Fails closed: a poisoned lock or an overfull table
/// is treated as "limited".
pub struct RateLimiter {
    max_failures: usize,
    window: Duration,
    max_keys: usize,
    inner: Mutex<HashMap<String, VecDeque<Instant>>>,
}

impl RateLimiter {
    pub fn new(max_failures: usize, window: Duration) -> Self {
        RateLimiter { max_failures, window, max_keys: 100_000, inner: Mutex::new(HashMap::new()) }
    }

    fn secs(&self) -> u64 {
        self.window.as_secs().max(1)
    }

    /// Ok if none of `keys` has reached the limit; Err(retry_after_secs) otherwise.
    pub fn check(&self, keys: &[&str]) -> Result<(), u64> {
        let now = Instant::now();
        let Ok(mut map) = self.inner.lock() else { return Err(self.secs()) };
        for k in keys {
            if let Some(q) = map.get_mut(*k) {
                while q.front().is_some_and(|t| now.duration_since(*t) >= self.window) {
                    q.pop_front();
                }
                if q.len() >= self.max_failures {
                    let oldest = q.front().copied().unwrap_or(now);
                    let wait = self.window.saturating_sub(now.duration_since(oldest)).as_secs().max(1);
                    return Err(wait);
                }
            }
        }
        Ok(())
    }

    /// Record one failure for each key. Returns Err when the table cannot accept it (fail closed).
    pub fn record_failure(&self, keys: &[&str]) -> Result<(), u64> {
        let now = Instant::now();
        let Ok(mut map) = self.inner.lock() else { return Err(self.secs()) };
        if map.len() >= self.max_keys {
            let window = self.window;
            map.retain(|_, q| q.back().is_some_and(|t| now.duration_since(*t) < window));
            if map.len() >= self.max_keys {
                return Err(self.secs());
            }
        }
        for k in keys {
            map.entry((*k).to_string()).or_default().push_back(now);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_normalise() {
        assert_eq!(normalize_access_code("plx-demo-0001").as_deref(), Some("PLX-DEMO-0001"));
        assert_eq!(normalize_access_code("PLXDEMO0001").as_deref(), Some("PLX-DEMO-0001"));
        assert!(normalize_access_code("ABC-DEMO-0001").is_none());
        let mut rng = rand::thread_rng();
        let c = access_code(&mut rng);
        assert_eq!(normalize_access_code(&c), Some(c.clone()));
        assert!(!c[4..].contains(['I', 'L', 'O', 'U']));
    }

    #[test]
    fn limiter_blocks_after_max_failures() {
        let rl = RateLimiter::new(3, Duration::from_secs(60));
        for _ in 0..3 {
            assert!(rl.check(&["ip:1"]).is_ok());
            assert!(rl.record_failure(&["ip:1"]).is_ok());
        }
        assert!(rl.check(&["ip:1"]).is_err());
        assert!(rl.check(&["ip:2"]).is_ok());
    }

    #[test]
    fn password_hash_round_trip_and_policy() {
        assert!(hash_password("short").is_err());
        let h = hash_password("correct horse battery").unwrap_or_default();
        assert!(verify_password("correct horse battery", &h));
        assert!(!verify_password("wrong horse battery", &h));
        assert!(!verify_password("anything at all", DUMMY_HASH));
    }
}
