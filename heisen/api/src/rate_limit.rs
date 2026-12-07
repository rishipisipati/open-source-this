//! In-process token buckets for sign-in (per IP and per email). Fails closed.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::request::Parts;
use axum::http::HeaderMap;

/// Attempts per minute per key.
pub const ATTEMPTS_PER_MINUTE: f64 = 5.0;
/// Upper bound on tracked keys; beyond it (after pruning idle buckets) requests are denied.
const MAX_KEYS: usize = 100_000;

#[derive(Debug, Clone, Copy)]
struct Bucket {
    tokens: f64,
    updated: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Deny { retry_after_secs: u64 },
}

#[derive(Debug)]
pub struct RateLimiter {
    buckets: Mutex<HashMap<String, Bucket>>,
    capacity: f64,
    refill_per_sec: f64,
    max_keys: usize,
}

impl Default for RateLimiter {
    fn default() -> Self {
        Self::new(ATTEMPTS_PER_MINUTE, MAX_KEYS)
    }
}

impl RateLimiter {
    pub fn new(per_minute: f64, max_keys: usize) -> Self {
        Self {
            buckets: Mutex::new(HashMap::new()),
            capacity: per_minute,
            refill_per_sec: per_minute / 60.0,
            max_keys,
        }
    }

    fn refill(&self, b: &mut Bucket, now: Instant) {
        let elapsed = now.saturating_duration_since(b.updated).as_secs_f64();
        b.tokens = (b.tokens + elapsed * self.refill_per_sec).min(self.capacity);
        b.updated = now;
    }

    /// Take one token from every key. Denies (without consuming) if any key is empty, if the
    /// limiter state is unavailable, or if it cannot track a new key.
    pub fn check(&self, keys: &[String], now: Instant) -> Decision {
        let deny_default = Decision::Deny {
            retry_after_secs: 60,
        };
        let Ok(mut buckets) = self.buckets.lock() else {
            return deny_default;
        };
        let new_keys = keys.iter().filter(|k| !buckets.contains_key(*k)).count();
        if buckets.len() + new_keys > self.max_keys {
            let mut to_prune = Vec::new();
            for (k, b) in buckets.iter_mut() {
                let mut copy = *b;
                self.refill(&mut copy, now);
                if copy.tokens >= self.capacity {
                    to_prune.push(k.clone());
                }
            }
            for k in to_prune {
                buckets.remove(&k);
            }
            if buckets.len() + new_keys > self.max_keys {
                return deny_default;
            }
        }
        let mut wait = 0.0_f64;
        for key in keys {
            let b = buckets.entry(key.clone()).or_insert(Bucket {
                tokens: self.capacity,
                updated: now,
            });
            self.refill(b, now);
            if b.tokens < 1.0 {
                wait = wait.max((1.0 - b.tokens) / self.refill_per_sec);
            }
        }
        if wait > 0.0 {
            return Decision::Deny {
                retry_after_secs: Duration::from_secs_f64(wait).as_secs().max(1) + 1,
            };
        }
        for key in keys {
            if let Some(b) = buckets.get_mut(key) {
                b.tokens -= 1.0;
            }
        }
        Decision::Allow
    }
}

/// The socket peer address, when the server was started with connect info.
#[derive(Debug, Clone, Copy)]
pub struct PeerAddr(pub Option<SocketAddr>);

impl<S: Send + Sync> FromRequestParts<S> for PeerAddr {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        // The extractor also honours `MockConnectInfo` (tests).
        let info = ConnectInfo::<SocketAddr>::from_request_parts(parts, state)
            .await
            .ok();
        Ok(Self(info.map(|c| c.0)))
    }
}

/// The client address for rate limiting: the socket peer, or — behind `hops` trusted
/// proxies — the entry that the outermost trusted proxy appended to `X-Forwarded-For`.
/// Returns `None` when it cannot be determined (callers fail closed).
pub fn client_ip(peer: Option<SocketAddr>, headers: &HeaderMap, hops: usize) -> Option<IpAddr> {
    if hops == 0 {
        return peer.map(|p| p.ip());
    }
    let forwarded: Vec<&str> = headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    // Each trusted proxy appends the address it received the request from, so the
    // client is `hops` entries from the right.
    forwarded
        .len()
        .checked_sub(hops)
        .and_then(|i| forwarded.get(i))
        .and_then(|s| s.parse().ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    #[test]
    fn allows_five_then_denies_with_retry_after() {
        let rl = RateLimiter::default();
        let now = Instant::now();
        let keys = ["ip:1.2.3.4".to_string()];
        for _ in 0..5 {
            assert_eq!(rl.check(&keys, now), Decision::Allow);
        }
        match rl.check(&keys, now) {
            Decision::Deny { retry_after_secs } => assert!((1..=13).contains(&retry_after_secs)),
            Decision::Allow => panic!("sixth attempt allowed"),
        }
        // Refills over time.
        assert_eq!(
            rl.check(&keys, now + Duration::from_secs(13)),
            Decision::Allow
        );
    }

    #[test]
    fn email_key_limits_across_ips() {
        let rl = RateLimiter::default();
        let now = Instant::now();
        for i in 0..5 {
            let keys = [format!("ip:10.0.0.{i}"), "email:a@b.c".to_string()];
            assert_eq!(rl.check(&keys, now), Decision::Allow);
        }
        let keys = ["ip:10.0.0.99".to_string(), "email:a@b.c".to_string()];
        assert!(matches!(rl.check(&keys, now), Decision::Deny { .. }));
    }

    #[test]
    fn fails_closed_when_full() {
        let rl = RateLimiter::new(5.0, 1);
        let now = Instant::now();
        assert_eq!(rl.check(&["a".to_string()], now), Decision::Allow);
        assert!(matches!(
            rl.check(&["b".to_string()], now),
            Decision::Deny { .. }
        ));
    }

    #[test]
    fn client_ip_uses_socket_unless_proxies_are_trusted() {
        let peer: SocketAddr = "10.1.1.1:5555".parse().unwrap();
        let mut h = HeaderMap::new();
        h.insert(
            "x-forwarded-for",
            HeaderValue::from_static("6.6.6.6, 203.0.113.9, 10.0.0.2"),
        );
        assert_eq!(
            client_ip(Some(peer), &h, 0),
            Some("10.1.1.1".parse().unwrap())
        );
        assert_eq!(
            client_ip(Some(peer), &h, 1),
            Some("10.0.0.2".parse().unwrap())
        );
        assert_eq!(
            client_ip(Some(peer), &h, 2),
            Some("203.0.113.9".parse().unwrap())
        );
        assert_eq!(client_ip(Some(peer), &h, 5), None);
        assert_eq!(client_ip(None, &HeaderMap::new(), 0), None);
    }
}
