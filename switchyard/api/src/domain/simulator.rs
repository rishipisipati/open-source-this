//! Seeded synthetic population: profiles (plan, country, timezone, signup, contactability) and their
//! events (signup, session_start, add_to_cart, purchase, plan_upgraded) over `days` up to `now`.
//! `ChaCha8Rng::seed_from_u64(seed)`: same inputs -> identical output (simulate and seed_demo).

use chrono::{DateTime, Duration, Utc};
use rand_chacha::ChaCha8Rng;
use rand_core::{RngCore, SeedableRng};
use serde_json::{json, Map};

use super::Profile;

pub const EVENT_NAMES: [&str; 5] = ["signup", "session_start", "add_to_cart", "purchase", "plan_upgraded"];

#[derive(Debug, Clone)]
pub struct SimEvent {
    /// Index into `Synthetic::profiles`.
    pub profile: usize,
    pub ts: DateTime<Utc>,
    pub name: &'static str,
    /// Amount in cents for carts/purchases, platform index for sessions.
    pub value: i64,
}

#[derive(Debug, Clone, Default)]
pub struct Synthetic {
    pub profiles: Vec<Profile>,
    /// Sorted by (profile, ts).
    pub events: Vec<SimEvent>,
}

const FIRST: [&str; 40] = [
    "Ada", "Grace", "Alan", "Linus", "Margaret", "Ken", "Barbara", "Dennis", "Frances", "Edsger", "Hedy", "John", "Katherine",
    "Tim", "Radia", "Guido", "Sophie", "Bjarne", "Anita", "Donald", "Joan", "Niklaus", "Lynn", "Vint", "Mary", "Claude", "Shafi",
    "Leslie", "Adele", "Yukihiro", "Ines", "Mateo", "Priya", "Kenji", "Amara", "Lars", "Chloe", "Rafael", "Mei", "Omar",
];
const LAST: [&str; 40] = [
    "Lovelace", "Hopper", "Turing", "Torvalds", "Hamilton", "Thompson", "Liskov", "Ritchie", "Allen", "Dijkstra", "Lamarr",
    "Backus", "Johnson", "Berners", "Perlman", "Rossum", "Wilson", "Stroustrup", "Borg", "Knuth", "Clarke", "Wirth", "Conway",
    "Cerf", "Kenneth", "Shannon", "Goldwasser", "Lamport", "Goldberg", "Matsumoto", "Moreau", "Garcia", "Patel", "Sato",
    "Okafor", "Nilsson", "Martin", "Costa", "Chen", "Haddad",
];
const PLACES: [(&str, &str); 12] = [
    ("US", "America/New_York"),
    ("US", "America/Los_Angeles"),
    ("GB", "Europe/London"),
    ("DE", "Europe/Berlin"),
    ("FR", "Europe/Paris"),
    ("ES", "Europe/Madrid"),
    ("NL", "Europe/Amsterdam"),
    ("BR", "America/Sao_Paulo"),
    ("IN", "Asia/Kolkata"),
    ("JP", "Asia/Tokyo"),
    ("AU", "Australia/Sydney"),
    ("CA", "America/Toronto"),
];
/// Rough UTC offsets (hours) of PLACES, to put activity in local daytime.
const OFFSETS: [i64; 12] = [-5, -8, 0, 1, 1, 1, 1, -3, 5, 9, 11, -5];

struct R(ChaCha8Rng);

impl R {
    fn f(&mut self) -> f64 {
        #[allow(clippy::cast_precision_loss)]
        let x = (self.0.next_u64() >> 11) as f64;
        x / (1u64 << 53) as f64
    }
    fn below(&mut self, n: usize) -> usize {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
        let i = (self.f() * n as f64) as usize;
        i.min(n.saturating_sub(1))
    }
    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
        let v = lo + (self.f() * (hi - lo) as f64) as i64;
        v.min(hi.max(lo))
    }
    fn chance(&mut self, p: f64) -> bool {
        self.f() < p
    }
    fn poisson(&mut self, lambda: f64) -> u32 {
        let l = (-lambda).exp();
        let mut k = 0;
        let mut p = 1.0;
        loop {
            p *= self.f();
            if p <= l || k > 50 {
                return k;
            }
            k += 1;
        }
    }
}

/// Generate `n` profiles (ids 1..=n) and their events in [now - days, now].
pub fn generate(n: usize, seed: u64, now: DateTime<Utc>, days: i64) -> Synthetic {
    let mut r = R(ChaCha8Rng::seed_from_u64(seed));
    let start = now - Duration::days(days);
    let mut out = Synthetic { profiles: Vec::with_capacity(n), events: Vec::with_capacity(n * 24) };
    for idx in 0..n {
        let id = i64::try_from(idx + 1).unwrap_or(i64::MAX);
        let first = FIRST[r.below(FIRST.len())];
        let last = LAST[r.below(LAST.len())];
        let place = r.below(PLACES.len());
        let (country, tz) = PLACES[place];
        let new_signup = r.chance(0.35);
        let signed_up_at = if new_signup {
            start + Duration::seconds(r.range(0, days * 86_400))
        } else {
            start - Duration::seconds(r.range(0, 120 * 86_400))
        };
        let mut plan = if new_signup {
            if r.chance(0.6) { "trial" } else { "free" }
        } else {
            let x = r.f();
            if x < 0.5 {
                "free"
            } else if x < 0.62 {
                "trial"
            } else {
                "pro"
            }
        };
        let lambda = [0.05, 0.3, 0.7, 1.1, 2.0][r.below(5)] * if plan == "pro" { 1.3 } else { 1.0 };
        let dormant = !new_signup && r.chance(0.18);
        let mut attributes = Map::new();
        let email = r.chance(0.95).then(|| format!("{}.{}{}@example.com", first.to_lowercase(), last.to_lowercase(), id));
        let phone = r.chance(0.55).then(|| format!("+1555{:07}", id));
        attributes.insert("country".into(), json!(country));
        attributes.insert("seats".into(), json!(r.range(1, 51)));
        attributes.insert("unsubscribed".into(), json!(r.chance(0.04)));
        attributes.insert("push_enabled".into(), json!(r.chance(0.7)));
        let first_ev = out.events.len();
        if new_signup {
            out.events.push(SimEvent { profile: idx, ts: signed_up_at, name: "signup", value: 0 });
        }
        // Daily sessions in local daytime; carts and purchases follow some sessions.
        let active_from = signed_up_at.max(start);
        let stop = if dormant { now - Duration::days(r.range(15, 40)) } else { now };
        let mut day = active_from;
        while day < stop {
            for _ in 0..r.poisson(lambda) {
                let local_hour = r.range(7, 23);
                let base = day.date_naive().and_hms_opt(0, 0, 0).map_or(day, |d| d.and_utc());
                let ts = base + Duration::hours(local_hour - OFFSETS[place]) + Duration::seconds(r.range(0, 3_600));
                if ts < active_from || ts > stop {
                    continue;
                }
                out.events.push(SimEvent { profile: idx, ts, name: "session_start", value: i64::try_from(r.below(3)).unwrap_or(0) });
                if r.chance(0.16) {
                    let amount = r.range(1_500, 25_000);
                    let cart_ts = ts + Duration::seconds(r.range(60, 1_200));
                    if cart_ts <= now {
                        out.events.push(SimEvent { profile: idx, ts: cart_ts, name: "add_to_cart", value: amount });
                        if r.chance(0.42) {
                            let buy = cart_ts + Duration::seconds(r.range(120, 8 * 3_600));
                            if buy <= now {
                                out.events.push(SimEvent { profile: idx, ts: buy, name: "purchase", value: amount });
                            }
                        }
                    }
                }
            }
            day += Duration::days(1);
        }
        if plan == "trial" && r.chance(0.3) {
            let up = signed_up_at.max(start) + Duration::seconds(r.range(2 * 86_400, 14 * 86_400));
            if up <= now {
                out.events.push(SimEvent { profile: idx, ts: up, name: "plan_upgraded", value: 0 });
                plan = "pro";
            }
        }
        attributes.insert("plan".into(), json!(plan));
        out.events[first_ev..].sort_by_key(|e| e.ts);
        out.profiles.push(Profile {
            id,
            external_id: format!("u_{id:05}"),
            email,
            phone,
            first_name: Some(first.into()),
            last_name: Some(last.into()),
            timezone: tz.into(),
            signed_up_at: Some(signed_up_at),
            attributes,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_and_realistic() {
        let now = DateTime::parse_from_rfc3339("2026-11-26T12:00:00Z").map(|d| d.with_timezone(&Utc)).unwrap_or_default();
        let a = generate(500, 42, now, 30);
        let b = generate(500, 42, now, 30);
        assert_eq!(a.events.len(), b.events.len());
        assert_eq!(a.profiles[17].email, b.profiles[17].email);
        assert!(a.events.iter().all(|e| e.ts <= now && e.ts >= now - Duration::days(30)));
        assert!(a.events.windows(2).all(|w| w[0].profile < w[1].profile || (w[0].profile == w[1].profile && w[0].ts <= w[1].ts)));
        let per_profile = a.events.len() / 500;
        assert!((15..40).contains(&per_profile), "{per_profile} events per profile");
        let c = generate(500, 43, now, 30);
        assert_ne!(a.events.len(), c.events.len());
        for name in EVENT_NAMES {
            assert!(a.events.iter().any(|e| e.name == name), "{name}");
        }
    }
}
