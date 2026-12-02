//! Deterministic shop simulator step functions. Pure: callers pass the world facts, these return events.
//!
//! Randomness: `ChaCha8Rng::from_seed(sha256(seed || key || tag))`. Per-day streams (`requests`, `orders`) are
//! keyed by sim day; per-entity streams (`traits`, `post`, `invite`, `human`) by entity id, so a decision made
//! by a user never shifts unrelated draws. Entities are always iterated in id order.

use std::collections::BTreeMap;

use chrono::{DateTime, Duration, Utc};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use sha2::{Digest, Sha256};

use super::attribution::is_attributed;
use super::money::commission_cents;
use super::rules::Snapshot;
use super::stage::Stage;

pub const ORDER_TAIL_DAYS: i32 = 45;
pub const BASE_REQUEST_RATE: f64 = 0.032;

pub fn stream(seed: i64, key: i64, tag: &str) -> ChaCha8Rng {
    let mut h = Sha256::new();
    h.update(seed.to_le_bytes());
    h.update(key.to_le_bytes());
    h.update(tag.as_bytes());
    ChaCha8Rng::from_seed(h.finalize().into())
}

/// Hidden, deterministic creator behaviour (never stored, never shown).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Traits {
    pub post_prob: f64,
    pub sell_mult: f64,
    pub request_rate: f64,
}

pub fn traits(seed: i64, creator_id: i64, followers: i64, avg_views: i64) -> Traits {
    let mut r = stream(seed, creator_id, "traits");
    let engagement = if followers > 0 { avg_views as f64 / followers as f64 } else { 0.0 };
    let u1: f64 = r.gen();
    let u2: f64 = r.gen();
    let u3: f64 = r.gen();
    Traits {
        post_prob: (0.12 + 0.75 * u1 + (engagement - 0.2) * 0.6).clamp(0.05, 0.97),
        sell_mult: (0.15 + 2.6 * u2 * u2) * (0.6 + engagement * 2.0),
        request_rate: 0.4 + 1.2 * u3,
    }
}

pub fn tier_of(followers: i64) -> &'static str {
    match followers {
        f if f < 10_000 => "nano",
        f if f < 100_000 => "micro",
        f if f < 500_000 => "mid",
        _ => "macro",
    }
}

#[derive(Debug, Clone)]
pub struct CreatorFacts {
    pub id: i64,
    pub followers: i64,
    pub avg_views: i64,
    pub categories: Vec<String>,
    pub stage: Stage,
    /// Has ever accepted an invite, has no pending request and did not decline.
    pub can_request: bool,
}

#[derive(Debug, Clone)]
pub struct ProductFacts {
    pub id: i64,
    pub category: String,
    pub price_cents: i64,
    pub commission_bps: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRequest {
    pub creator_id: i64,
    pub product_id: i64,
    pub requested_at: DateTime<Utc>,
}

/// New sample requests arriving on `day` (requests stream).
pub fn new_requests(
    seed: i64,
    day: i32,
    day_start: DateTime<Utc>,
    creators: &[CreatorFacts],
    products: &[ProductFacts],
) -> Vec<NewRequest> {
    let mut r = stream(seed, i64::from(day), "requests");
    let mut out = Vec::new();
    if products.is_empty() {
        return out;
    }
    for c in creators {
        // draw for every creator so eligibility changes don't shift later creators' draws
        let u: f64 = r.gen();
        let pick: f64 = r.gen();
        let which: f64 = r.gen();
        let secs: i64 = r.gen_range(8 * 3600..22 * 3600);
        if !c.can_request {
            continue;
        }
        let t = traits(seed, c.id, c.followers, c.avg_views);
        if u >= BASE_REQUEST_RATE * t.request_rate {
            continue;
        }
        let matching: Vec<&ProductFacts> = products.iter().filter(|p| c.categories.contains(&p.category)).collect();
        let pool: Vec<&ProductFacts> = if pick < 0.8 && !matching.is_empty() { matching } else { products.iter().collect() };
        let idx = ((which * pool.len() as f64) as usize).min(pool.len() - 1);
        out.push(NewRequest { creator_id: c.id, product_id: pool[idx].id, requested_at: day_start + Duration::seconds(secs) });
    }
    out
}

/// Seeded "human" reviewer used only while generating demo history.
pub fn human_approves(seed: i64, request_id: i64, s: &Snapshot) -> bool {
    let mut r = stream(seed, request_id, "human");
    let u: f64 = r.gen();
    let good = s.followers >= 2_500 && s.posting_rate_bps.is_none_or(|p| p >= 3_500) && s.open_samples <= 2;
    u < if good { 0.82 } else { 0.25 }
}

/// Posting plan for one shipped sample: (days after the ship day, views) per video.
pub fn post_plan(seed: i64, request_id: i64, t: &Traits, avg_views: i64) -> Vec<(i32, i64)> {
    let mut r = stream(seed, request_id, "post");
    let u: f64 = r.gen();
    let first: i32 = r.gen_range(1..=12);
    let second: f64 = r.gen();
    let gap: i32 = r.gen_range(3..=10);
    let f1: f64 = r.gen_range(0.35..2.2);
    let f2: f64 = r.gen_range(0.25..1.6);
    if u >= t.post_prob {
        return Vec::new();
    }
    let views = |f: f64| ((avg_views as f64) * f).round().max(0.0) as i64;
    let mut v = vec![(first, views(f1))];
    if second < 0.3 && first + gap < 30 {
        v.push((first + gap, views(f2)));
    }
    v
}

#[derive(Debug, Clone)]
pub struct VideoFacts {
    pub id: i64,
    pub creator_id: i64,
    pub product_id: i64,
    pub sample_request_id: Option<i64>,
    pub sample_shipped_at: Option<DateTime<Utc>>,
    pub posted_day: i32,
    pub views: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewOrder {
    pub video_id: i64,
    pub creator_id: i64,
    pub product_id: i64,
    pub sample_request_id: Option<i64>,
    pub ordered_at: DateTime<Utc>,
    pub qty: i32,
    pub gmv_cents: i64,
    pub commission_cents: i64,
    pub attributed: bool,
}

fn poisson(r: &mut ChaCha8Rng, lambda: f64) -> u32 {
    if lambda <= 0.0 {
        return 0;
    }
    if lambda < 30.0 {
        let l = (-lambda).exp();
        let mut k = 0u32;
        let mut p = 1.0f64;
        loop {
            p *= r.gen::<f64>();
            if p <= l || k > 500 {
                return k;
            }
            k += 1;
        }
    }
    let u1: f64 = r.gen::<f64>().max(f64::MIN_POSITIVE);
    let u2: f64 = r.gen();
    let z = (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos();
    (lambda + lambda.sqrt() * z).round().max(0.0) as u32
}

/// Orders placed on `day` from videos posted on earlier days (orders stream).
pub fn orders_for_day(
    seed: i64,
    day: i32,
    day_start: DateTime<Utc>,
    videos: &[VideoFacts],
    creators: &BTreeMap<i64, Traits>,
    products: &BTreeMap<i64, ProductFacts>,
) -> Vec<NewOrder> {
    let mut r = stream(seed, i64::from(day), "orders");
    let mut out = Vec::new();
    for v in videos {
        let age = day - v.posted_day;
        if !(1..=ORDER_TAIL_DAYS).contains(&age) {
            continue;
        }
        let (Some(t), Some(p)) = (creators.get(&v.creator_id), products.get(&v.product_id)) else { continue };
        let price_factor = (2_500.0 / p.price_cents.max(1) as f64).sqrt().clamp(0.5, 1.6);
        // diminishing returns on very large audiences
        let views = v.views as f64;
        let effective = if views > 50_000.0 { 50_000.0 + (views - 50_000.0) * 0.3 } else { views };
        let total = effective * 0.00016 * t.sell_mult * price_factor;
        let lambda = total * 0.2 * 0.8f64.powi(age - 1);
        let n = poisson(&mut r, lambda);
        for _ in 0..n {
            let q: f64 = r.gen();
            let qty = if q < 0.8 {
                1
            } else if q < 0.95 {
                2
            } else {
                3
            };
            let secs: i64 = r.gen_range(0..86_400);
            let ordered_at = day_start + Duration::seconds(secs);
            let gmv = p.price_cents * i64::from(qty);
            out.push(NewOrder {
                video_id: v.id,
                creator_id: v.creator_id,
                product_id: v.product_id,
                sample_request_id: v.sample_request_id,
                ordered_at,
                qty,
                gmv_cents: gmv,
                commission_cents: commission_cents(gmv, p.commission_bps),
                attributed: is_attributed(v.sample_shipped_at, ordered_at),
            });
        }
    }
    out
}

/// How a creator answers an invite: (accepted, days after sending).
pub fn invite_response(seed: i64, message_id: i64, followers: i64) -> (bool, i32) {
    let mut r = stream(seed, message_id, "invite");
    let u: f64 = r.gen();
    let delay: i32 = r.gen_range(1..=4);
    let p = match tier_of(followers) {
        "nano" => 0.66,
        "micro" => 0.56,
        "mid" => 0.42,
        _ => 0.28,
    };
    (u < p, delay)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn day0() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 8, 3, 0, 0, 0).single().unwrap_or_default()
    }

    fn creators() -> Vec<CreatorFacts> {
        (1..=300)
            .map(|i| CreatorFacts {
                id: i,
                followers: 1_000 * i,
                avg_views: 300 * i,
                categories: vec![if i % 2 == 0 { "skincare".into() } else { "makeup".into() }],
                stage: Stage::Accepted,
                can_request: i % 7 != 0,
            })
            .collect()
    }

    fn products() -> Vec<ProductFacts> {
        vec![
            ProductFacts { id: 1, category: "skincare".into(), price_cents: 3_400, commission_bps: 1_500 },
            ProductFacts { id: 2, category: "makeup".into(), price_cents: 1_800, commission_bps: 1_200 },
        ]
    }

    #[test]
    fn same_seed_same_world() {
        let a = new_requests(42, 10, day0(), &creators(), &products());
        let b = new_requests(42, 10, day0(), &creators(), &products());
        assert_eq!(a, b);
        assert!(!a.is_empty());
        let c = new_requests(43, 10, day0(), &creators(), &products());
        assert_ne!(a, c);
        assert!(a.iter().all(|r| r.creator_id % 7 != 0));
        assert!(a.windows(2).all(|w| w[0].creator_id < w[1].creator_id));
    }

    #[test]
    fn eligibility_does_not_shift_other_draws() {
        let mut cs = creators();
        let a = new_requests(7, 3, day0(), &cs, &products());
        cs[0].can_request = false;
        let b = new_requests(7, 3, day0(), &cs, &products());
        let a2: Vec<_> = a.into_iter().filter(|r| r.creator_id != 1).collect();
        assert_eq!(a2, b);
    }

    #[test]
    fn orders_are_deterministic_and_attributed_by_window() {
        let shipped = day0() + Duration::hours(14);
        let videos = vec![VideoFacts {
            id: 1,
            creator_id: 1,
            product_id: 1,
            sample_request_id: Some(9),
            sample_shipped_at: Some(shipped),
            posted_day: 1,
            views: 5_000_000,
        }];
        let tr: BTreeMap<i64, Traits> = [(1, Traits { post_prob: 1.0, sell_mult: 1.0, request_rate: 1.0 })].into();
        let pr: BTreeMap<i64, ProductFacts> = products().into_iter().map(|p| (p.id, p)).collect();
        let d2 = day0() + Duration::days(2);
        let a = orders_for_day(1, 2, d2, &videos, &tr, &pr);
        let b = orders_for_day(1, 2, d2, &videos, &tr, &pr);
        assert_eq!(a, b);
        assert!(!a.is_empty());
        assert!(a.iter().all(|o| o.attributed && o.gmv_cents == 3_400 * i64::from(o.qty)));
        assert!(a.iter().all(|o| o.commission_cents == commission_cents(o.gmv_cents, 1_500)));
        let d40 = day0() + Duration::days(40);
        let late = orders_for_day(1, 40, d40, &videos, &tr, &pr);
        assert!(late.iter().all(|o| !o.attributed));
        assert!(orders_for_day(1, 1, day0() + Duration::days(1), &videos, &tr, &pr).is_empty());
    }

    #[test]
    fn plans_and_traits_are_stable() {
        let t = traits(5, 10, 20_000, 4_000);
        assert_eq!(t, traits(5, 10, 20_000, 4_000));
        assert!((0.05..=0.97).contains(&t.post_prob));
        let certain = Traits { post_prob: 1.0, ..t };
        let p = post_plan(5, 99, &certain, 4_000);
        assert_eq!(p, post_plan(5, 99, &certain, 4_000));
        assert!(!p.is_empty() && p.iter().all(|(d, _)| (1..30).contains(d)));
        assert!(post_plan(5, 99, &Traits { post_prob: 0.0, ..t }, 4_000).is_empty());
        assert_eq!(invite_response(3, 4, 5_000), invite_response(3, 4, 5_000));
    }

    #[test]
    fn poisson_mean_is_close() {
        let mut r = stream(1, 1, "t");
        let n = 4_000;
        let small: u32 = (0..n).map(|_| poisson(&mut r, 2.5)).sum();
        let big: u32 = (0..n).map(|_| poisson(&mut r, 80.0)).sum();
        assert!((f64::from(small) / f64::from(n) - 2.5).abs() < 0.15);
        assert!((f64::from(big) / f64::from(n) - 80.0).abs() < 1.5);
    }
}
