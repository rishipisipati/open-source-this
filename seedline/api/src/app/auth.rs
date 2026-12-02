//! Password hashing (argon2id), session tokens and the in-process login rate limiter.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::Engine;
use rand::RngCore;
use sha2::{Digest, Sha256};

use crate::config::MIN_PASSWORD_LEN;

fn argon() -> Result<Argon2<'static>, String> {
    let params = Params::new(19_456, 2, 1, None).map_err(|e| e.to_string())?;
    Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
}

/// Hash a new password. Every path that sets a password goes through here (min length enforced).
pub fn hash_password(password: &str) -> Result<String, String> {
    if password.chars().count() < MIN_PASSWORD_LEN {
        return Err(format!("Password must be at least {MIN_PASSWORD_LEN} characters."));
    }
    if password.len() > 256 {
        return Err("Password must be at most 256 bytes.".into());
    }
    let salt = SaltString::generate(&mut OsRng);
    argon()?.hash_password(password.as_bytes(), &salt).map(|h| h.to_string()).map_err(|e| e.to_string())
}

pub fn verify_password(hash: &str, password: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hash) else { return false };
    argon().is_ok_and(|a| a.verify_password(password.as_bytes(), &parsed).is_ok())
}

/// A hash to verify against for unknown emails so timing doesn't reveal which accounts exist.
pub fn dummy_hash() -> String {
    let mut b = [0u8; 24];
    OsRng.fill_bytes(&mut b);
    let pw = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b);
    hash_password(&pw).unwrap_or_default()
}

/// New 256-bit session token (base64url) and its storage hash.
pub fn new_token(secret: Option<&str>) -> (String, [u8; 32]) {
    let mut b = [0u8; 32];
    OsRng.fill_bytes(&mut b);
    let token = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b);
    let h = token_hash(&token, secret);
    (token, h)
}

/// SHA-256 of the token, optionally peppered with SESSION_SECRET.
pub fn token_hash(token: &str, secret: Option<&str>) -> [u8; 32] {
    let mut h = Sha256::new();
    if let Some(s) = secret {
        h.update(s.as_bytes());
        h.update([0u8]);
    }
    h.update(token.as_bytes());
    h.finalize().into()
}

pub const WINDOW: Duration = Duration::from_secs(15 * 60);
pub const EMAIL_LIMIT: usize = 5;
pub const IP_LIMIT: usize = 20;

/// Sliding-window failure counter per key. Fails closed: if its state is unusable, logins are refused.
#[derive(Default)]
pub struct RateLimiter {
    inner: Mutex<HashMap<String, VecDeque<Instant>>>,
}

impl RateLimiter {
    /// `Err(retry_after_secs)` if any key is at its limit.
    pub fn check(&self, keys: &[(&str, usize)]) -> Result<(), u64> {
        let Ok(mut map) = self.inner.lock() else { return Err(WINDOW.as_secs()) };
        let now = Instant::now();
        let mut retry = 0u64;
        for (key, limit) in keys {
            if let Some(q) = map.get_mut(*key) {
                while q.front().is_some_and(|t| now.duration_since(*t) >= WINDOW) {
                    q.pop_front();
                }
                if q.len() >= *limit {
                    let oldest = q.front().copied().unwrap_or(now);
                    let wait = WINDOW.saturating_sub(now.duration_since(oldest)).as_secs().max(1);
                    retry = retry.max(wait);
                }
            }
        }
        if retry > 0 {
            Err(retry)
        } else {
            Ok(())
        }
    }

    pub fn record_failure(&self, keys: &[&str]) {
        let Ok(mut map) = self.inner.lock() else { return };
        let now = Instant::now();
        if map.len() > 50_000 {
            map.retain(|_, q| q.back().is_some_and(|t| now.duration_since(*t) < WINDOW));
        }
        for key in keys {
            map.entry((*key).to_string()).or_default().push_back(now);
        }
    }

    pub fn reset(&self, key: &str) {
        if let Ok(mut map) = self.inner.lock() {
            map.remove(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_policy_and_verify() {
        assert!(hash_password("short").is_err());
        let h = hash_password("seedline-demo").unwrap_or_default();
        assert!(h.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"));
        assert!(verify_password(&h, "seedline-demo"));
        assert!(!verify_password(&h, "seedline-demO"));
        assert!(!verify_password("garbage", "x"));
    }

    #[test]
    fn tokens_are_random_and_hashed() {
        let (a, ha) = new_token(None);
        let (b, _) = new_token(None);
        assert_ne!(a, b);
        assert_eq!(a.len(), 43);
        assert_eq!(token_hash(&a, None), ha);
        assert_ne!(token_hash(&a, Some("pepper")), ha);
    }

    #[test]
    fn limiter_blocks_after_limit() {
        let l = RateLimiter::default();
        for _ in 0..EMAIL_LIMIT {
            assert!(l.check(&[("e:a", EMAIL_LIMIT)]).is_ok());
            l.record_failure(&["e:a"]);
        }
        let retry = l.check(&[("e:a", EMAIL_LIMIT), ("ip:1", IP_LIMIT)]);
        assert!(matches!(retry, Err(s) if s > 0 && s <= 900));
        assert!(l.check(&[("e:b", EMAIL_LIMIT)]).is_ok());
        l.reset("e:a");
        assert!(l.check(&[("e:a", EMAIL_LIMIT)]).is_ok());
    }
}
