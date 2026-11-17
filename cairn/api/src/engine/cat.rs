//! Rasch CAT: EAP estimation, item selection, stop rules (ADR §4). Pure, no I/O.

use rand::Rng;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use super::Domain;

/// Number of quadrature nodes on [-4, 4].
pub const NODES: usize = 61;
/// Randomesque exposure control: pick among the top k.
pub const TOP_K: usize = 5;
/// SE target by test kind. Rasch information is at most 0.25 per item, so the
/// SE after n well-targeted items is about 1/sqrt(1 + 0.25n): 0.38 is reachable
/// near item 25 of 30 and 0.50 near item 12 (lead decision, handoff/arch/changes.md).
pub fn se_target(kind: super::TestKind) -> f64 {
    match kind {
        super::TestKind::Screening => 0.38,
        super::TestKind::Probe => 0.50,
    }
}
/// Domains with fewer eligible items than this relax the 90-day exposure rule.
pub const MIN_DOMAIN_POOL: usize = 5;

/// RNG streams (ADR §4 "RNG").
pub const STREAM_SELECTION: u64 = 1;
pub const STREAM_SIM: u64 = 2;

/// Grade means μ_g in θ for K..6 (index = grade).
pub const GRADE_MEANS: [f64; 7] = [-1.60, -1.00, -0.50, 0.00, 0.45, 0.85, 1.20];

pub fn grade_mean(grade: i16) -> f64 {
    GRADE_MEANS[grade.clamp(0, 6) as usize]
}

/// Item limits (min, max) by test kind.
pub fn limits(kind: super::TestKind) -> (i16, i16) {
    match kind {
        super::TestKind::Screening => (10, 30),
        super::TestKind::Probe => (6, 12),
    }
}

/// Rasch probability of a correct answer.
pub fn p_correct(theta: f64, b: f64) -> f64 {
    1.0 / (1.0 + (-(theta - b)).exp())
}

/// Fisher information P(1-P).
pub fn information(theta: f64, b: f64) -> f64 {
    let p = p_correct(theta, b);
    p * (1.0 - p)
}

/// θ_k = -4 + 8k/60.
pub fn node(k: usize) -> f64 {
    -4.0 + 8.0 * k as f64 / (NODES - 1) as f64
}

/// ln(1 + e^x) without overflow.
fn softplus(x: f64) -> f64 {
    if x > 30.0 {
        x
    } else if x < -30.0 {
        x.exp()
    } else {
        x.exp().ln_1p()
    }
}

/// EAP estimate over 61 nodes with a N(mean, sd) prior.
/// `answers` are (b, correct). Returns (θ̂, SE).
pub fn eap(prior_mean: f64, prior_sd: f64, answers: &[(f64, bool)]) -> (f64, f64) {
    let mut logp = [0.0f64; NODES];
    for (k, lp) in logp.iter_mut().enumerate() {
        let t = node(k);
        let z = (t - prior_mean) / prior_sd;
        let mut acc = -0.5 * z * z;
        for &(b, u) in answers {
            // ln P = -softplus(-(θ-b)); ln(1-P) = -softplus(θ-b)
            let d = t - b;
            acc -= if u { softplus(-d) } else { softplus(d) };
        }
        *lp = acc;
    }
    let max = logp.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mut sw = 0.0;
    let mut st = 0.0;
    let mut w = [0.0f64; NODES];
    for k in 0..NODES {
        w[k] = (logp[k] - max).exp();
        sw += w[k];
        st += node(k) * w[k];
    }
    let mean = st / sw;
    let mut sv = 0.0;
    for (k, wk) in w.iter().enumerate() {
        let d = node(k) - mean;
        sv += d * d * wk;
    }
    (mean, (sv / sw).sqrt())
}

pub fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Per-seq RNG so step-by-step and run-to-end produce identical traces.
pub fn rng_for(seed: i64, seq: i16, stream: u64) -> ChaCha8Rng {
    let s = (seed as u64) ^ ((seq as u64) << 8) ^ stream;
    ChaCha8Rng::seed_from_u64(splitmix64(s))
}

/// A candidate item for selection.
#[derive(Debug, Clone)]
pub struct PoolItem {
    pub id: uuid::Uuid,
    pub code: String,
    pub domain: Domain,
    pub b: f64,
    /// Seen by this student within the exposure window (90 days).
    pub seen_recently: bool,
}

/// Stored selection record (`test_sessions.current_selection`, `responses.reason`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Selection {
    pub rule: String,
    pub item_id: uuid::Uuid,
    pub pick_rank: i32,
    pub top_k: i32,
    pub pool_size: i32,
    pub target_domain: Domain,
    pub previous_domain: Option<Domain>,
    pub theta_before: f64,
    pub se_before: f64,
    pub info: f64,
}

/// Eligible items per domain after applying the exposure rule (relaxed per domain
/// when fewer than 5 remain). `pool` must already exclude items used in this session.
pub fn eligible_by_domain(pool: &[PoolItem]) -> Vec<(Domain, Vec<&PoolItem>)> {
    Domain::ALL
        .iter()
        .map(|&d| {
            let all: Vec<&PoolItem> = pool.iter().filter(|i| i.domain == d).collect();
            let fresh: Vec<&PoolItem> = all.iter().copied().filter(|i| !i.seen_recently).collect();
            if fresh.len() < MIN_DOMAIN_POOL {
                (d, all)
            } else {
                (d, fresh)
            }
        })
        .collect()
}

/// Select the next item: domain round-robin, max information, randomesque top-5.
/// Returns None when no eligible item remains.
pub fn select(
    pool: &[PoolItem],
    theta: f64,
    se: f64,
    previous_domain: Option<Domain>,
    seed: i64,
    seq: i16,
) -> Option<Selection> {
    let by_domain = eligible_by_domain(pool);
    let start = match previous_domain {
        Some(p) => p.index() + 1,
        None => 0,
    };
    let n = Domain::ALL.len();
    let mut target: Option<(Domain, &Vec<&PoolItem>)> = None;
    for off in 0..n {
        let idx = (start + off) % n;
        let (d, items) = &by_domain[idx];
        if !items.is_empty() {
            target = Some((*d, items));
            break;
        }
    }
    let (domain, items) = target?;
    let mut ranked: Vec<(f64, f64, &PoolItem)> = items
        .iter()
        .map(|i| (information(theta, i.b), (i.b - theta).abs(), *i))
        .collect();
    ranked.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then(a.1.total_cmp(&b.1))
            .then_with(|| a.2.code.cmp(&b.2.code))
    });
    let k = TOP_K.min(ranked.len());
    let mut rng = rng_for(seed, seq, STREAM_SELECTION);
    let r = rng.gen_range(0..k);
    let (info, _, item) = ranked[r];
    Some(Selection {
        rule: "max_info_randomesque".into(),
        item_id: item.id,
        pick_rank: (r + 1) as i32,
        top_k: k as i32,
        pool_size: ranked.len() as i32,
        target_domain: domain,
        previous_domain,
        theta_before: theta,
        se_before: se,
        info,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopReason {
    SeTarget,
    MaxItems,
    PoolExhausted,
}

impl StopReason {
    pub fn as_str(self) -> &'static str {
        match self {
            StopReason::SeTarget => "se_target",
            StopReason::MaxItems => "max_items",
            StopReason::PoolExhausted => "pool_exhausted",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "se_target" => Some(StopReason::SeTarget),
            "max_items" => Some(StopReason::MaxItems),
            "pool_exhausted" => Some(StopReason::PoolExhausted),
            _ => None,
        }
    }
}

/// Stop rules 1 and 2 (rule 3, pool exhaustion, is decided by `select` returning None).
pub fn stop_before_selection(n: i16, se: f64, min: i16, max: i16, se_target: f64) -> Option<StopReason> {
    if n >= min && se < se_target {
        Some(StopReason::SeTarget)
    } else if n >= max {
        Some(StopReason::MaxItems)
    } else {
        None
    }
}

pub fn stop_message(reason: StopReason, n: i64, se: f64, se_target: f64, max: i16) -> String {
    match reason {
        StopReason::SeTarget => {
            format!("Stopped at item {n}: SE {se:.2} is below {se_target:.2}.")
        }
        StopReason::MaxItems => {
            format!("Stopped at item {n}: reached the maximum of {max} items (SE {se:.2}).")
        }
        StopReason::PoolExhausted => {
            format!("Stopped at item {n}: no eligible items left in the bank (SE {se:.2}).")
        }
    }
}

/// The annotation sentence for a trace step.
pub fn reason_sentence(sel: &Selection) -> String {
    let head = format!(
        "Max information near θ {:.2} (top {} pool, picked #{})",
        sel.theta_before, sel.top_k, sel.pick_rank
    );
    match sel.previous_domain {
        None => format!("{head}; starts the rotation with {}.", sel.target_domain.label()),
        Some(p) if p == sel.target_domain => format!(
            "{head}; stays in {} (other domains have no eligible items).",
            sel.target_domain.label()
        ),
        Some(p) => format!(
            "{head}; balances {} after {}.",
            sel.target_domain.label(),
            p.label()
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eap_prior_only() {
        let (t, se) = eap(0.0, 1.0, &[]);
        assert!(t.abs() < 1e-9);
        // discretised N(0,1) truncated at ±4 has SD just under 1
        assert!((se - 1.0).abs() < 0.01, "se {se}");
    }

    #[test]
    fn eap_matches_hand_computation() {
        // One correct answer at b = 0 with a N(0,1) prior, computed by direct summation.
        let mut sw = 0.0;
        let mut st = 0.0;
        let mut st2 = 0.0;
        for k in 0..NODES {
            let t = -4.0 + 8.0 * k as f64 / 60.0;
            let w = (-0.5 * t * t).exp() / (1.0 + (-t).exp());
            sw += w;
            st += t * w;
            st2 += t * t * w;
        }
        let mean = st / sw;
        let sd = (st2 / sw - mean * mean).sqrt();
        let (t, se) = eap(0.0, 1.0, &[(0.0, true)]);
        assert!((t - mean).abs() < 1e-9);
        assert!((se - sd).abs() < 1e-9);
        // Known value: posterior mean ≈ 0.40, SD ≈ 0.92
        assert!((t - 0.40).abs() < 0.02, "theta {t}");
        assert!((se - 0.92).abs() < 0.02, "se {se}");
    }

    #[test]
    fn eap_symmetry_and_extremes() {
        let (a, sa) = eap(0.0, 1.0, &[(0.5, true), (-0.5, false)]);
        let (b, sb) = eap(0.0, 1.0, &[(-0.5, true), (0.5, false)]);
        // Rasch: the raw score is sufficient, so the item order of right/wrong does not matter.
        assert!((a - b).abs() < 1e-9);
        let (c, _) = eap(0.0, 1.0, &[(0.0, false), (0.0, true)]);
        assert!(c.abs() < 1e-9);
        assert!(sa > 0.0 && sb > 0.0);
        let all_right: Vec<(f64, bool)> = (0..30).map(|_| (3.5, true)).collect();
        let (t, _) = eap(0.0, 1.0, &all_right);
        assert!(t > 3.0 && t <= 4.0);
    }

    fn pool() -> Vec<PoolItem> {
        let mut v = Vec::new();
        for (di, d) in Domain::ALL.iter().enumerate() {
            for j in 0..20 {
                v.push(PoolItem {
                    id: uuid::Uuid::from_u128((di * 100 + j) as u128 + 1),
                    code: format!("{}-{:04}", d.as_str(), j),
                    domain: *d,
                    b: -2.0 + j as f64 * 0.2,
                    seen_recently: false,
                });
            }
        }
        v
    }

    #[test]
    fn selection_round_robin_and_topk() {
        let p = pool();
        let s1 = select(&p, 0.0, 1.0, None, 7, 1).expect("item");
        assert_eq!(s1.target_domain, Domain::NumberSense);
        assert!(s1.pick_rank >= 1 && s1.pick_rank <= 5);
        assert_eq!(s1.top_k, 5);
        assert_eq!(s1.pool_size, 20);
        let s2 = select(&p, 0.0, 1.0, Some(Domain::NumberSense), 7, 2).expect("item");
        assert_eq!(s2.target_domain, Domain::Operations);
        let s3 = select(&p, 0.0, 1.0, Some(Domain::Ratio), 7, 6).expect("item");
        assert_eq!(s3.target_domain, Domain::NumberSense);
        // picked item is among the 5 closest to θ
        let picked = p.iter().find(|i| i.id == s1.item_id).expect("in pool");
        assert!((picked.b - 0.0).abs() <= 0.45);
        // deterministic
        assert_eq!(select(&p, 0.0, 1.0, None, 7, 1), Some(s1));
    }

    #[test]
    fn selection_skips_empty_domains_and_relaxes_exposure() {
        let mut p: Vec<PoolItem> = pool().into_iter().filter(|i| i.domain != Domain::Operations).collect();
        let s = select(&p, 0.0, 1.0, Some(Domain::NumberSense), 1, 2).expect("item");
        assert_eq!(s.target_domain, Domain::Fractions);
        // all fraction items seen recently -> relaxed (pool still 20)
        for i in p.iter_mut() {
            if i.domain == Domain::Fractions {
                i.seen_recently = true;
            }
        }
        let s = select(&p, 0.0, 1.0, Some(Domain::NumberSense), 1, 2).expect("item");
        assert_eq!(s.pool_size, 20);
        // 10 fresh remain -> only those
        for (n, i) in p.iter_mut().filter(|i| i.domain == Domain::Fractions).enumerate() {
            i.seen_recently = n < 10;
        }
        let s = select(&p, 0.0, 1.0, Some(Domain::NumberSense), 1, 2).expect("item");
        assert_eq!(s.pool_size, 10);
        assert!(select(&[], 0.0, 1.0, None, 1, 1).is_none());
    }

    #[test]
    fn stop_rules() {
        assert_eq!(stop_before_selection(9, 0.2, 10, 30, 0.3), None);
        assert_eq!(stop_before_selection(10, 0.29, 10, 30, 0.3), Some(StopReason::SeTarget));
        assert_eq!(stop_before_selection(10, 0.30, 10, 30, 0.3), None);
        assert_eq!(stop_before_selection(30, 0.35, 10, 30, 0.3), Some(StopReason::MaxItems));
        assert_eq!(stop_before_selection(12, 0.35, 6, 12, 0.3), Some(StopReason::MaxItems));
        assert_eq!(
            stop_message(StopReason::SeTarget, 14, 0.29, 0.30, 30),
            "Stopped at item 14: SE 0.29 is below 0.30."
        );
    }

    #[test]
    fn reason_text() {
        let sel = Selection {
            rule: "max_info_randomesque".into(),
            item_id: uuid::Uuid::nil(),
            pick_rank: 2,
            top_k: 5,
            pool_size: 61,
            target_domain: Domain::Fractions,
            previous_domain: Some(Domain::NumberSense),
            theta_before: 0.28,
            se_before: 0.4,
            info: 0.24,
        };
        assert_eq!(
            reason_sentence(&sel),
            "Max information near θ 0.28 (top 5 pool, picked #2); balances Fractions after Number sense."
        );
    }
}
