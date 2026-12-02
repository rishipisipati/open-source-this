//! Deterministic demo catalog and creator roster. Pure.

use std::collections::BTreeSet;

use rand::Rng;

use super::rules::{Condition, ConditionField as F, ConditionOp as O, ConditionValue as V, Rule, RuleAction};
use super::sim::stream;

pub struct SeedProduct {
    pub sku: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub price_cents: i64,
    pub cogs_cents: i64,
    pub shipping_cents: i64,
    pub commission_bps: i32,
    pub sample_stock: i32,
}

#[allow(clippy::too_many_arguments)]
const fn p(
    sku: &'static str,
    name: &'static str,
    category: &'static str,
    price_cents: i64,
    cogs_cents: i64,
    shipping_cents: i64,
    commission_bps: i32,
    sample_stock: i32,
) -> SeedProduct {
    SeedProduct { sku, name, category, price_cents, cogs_cents, shipping_cents, commission_bps, sample_stock }
}

pub const PRODUCTS: [SeedProduct; 12] = [
    p("HS-30", "Hydra-Silk Serum 30ml", "skincare", 3_400, 840, 520, 1_500, 160),
    p("BRC-50", "Barrier Repair Cream 50ml", "skincare", 2_800, 610, 560, 1_500, 150),
    p("GT-150", "Rice Water Glow Toner 150ml", "skincare", 2_200, 420, 610, 1_200, 140),
    p("SPF-50F", "Mineral SPF 50 Daily Fluid", "skincare", 3_000, 700, 480, 1_800, 140),
    p("VLT-01", "Velvet Matte Lip Tint", "makeup", 1_800, 290, 380, 2_000, 170),
    p("STN-20", "Second-Skin Tint SPF 20", "makeup", 3_200, 760, 450, 1_500, 120),
    p("BSG-05", "Brow Sculpt Clear Gel", "makeup", 1_600, 240, 380, 2_000, 160),
    p("LLM-10", "Lash Lift Tubing Mascara", "makeup", 2_400, 450, 400, 1_800, 140),
    p("BRM-200", "Bond Repair Hair Mask 200ml", "haircare", 3_600, 880, 690, 1_200, 110),
    p("SRS-50", "Scalp Renew Peptide Serum", "haircare", 3_800, 950, 520, 1_500, 100),
    p("SPH-150", "Silk Press Heat Shield Spray", "haircare", 2_000, 380, 610, 1_500, 120),
    p("CDC-250", "Curl Define Whipped Cream", "haircare", 2_600, 520, 650, 1_500, 120),
];

pub const CATEGORIES: [&str; 3] = ["skincare", "makeup", "haircare"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeedCreator {
    pub handle: String,
    pub display_name: String,
    pub followers: i64,
    pub avg_views: i64,
    pub categories: Vec<String>,
}

const FIRST: [&str; 48] = [
    "Maya", "Jun", "Ava", "Priya", "Sofia", "Lena", "Chloe", "Imani", "Zoe", "Hana", "Leila", "Nora", "Camila", "Aisha", "Mei",
    "Grace", "Elena", "Jade", "Tara", "Kiara", "Ruby", "Yuna", "Amara", "Noor", "Isla", "Bianca", "Daniela", "Sana", "Lucia",
    "Naomi", "Rosa", "Freya", "Olivia", "Ines", "Marcus", "Theo", "Kai", "Andre", "Diego", "Sam", "Jordan", "Riley", "Alex",
    "Malik", "Ethan", "Luca", "Mateo", "Noah",
];
const LAST: [&str; 40] = [
    "Chen", "Park", "Ortiz", "Patel", "Rossi", "Novak", "Dubois", "Okafor", "Kim", "Sato", "Haddad", "Larsen", "Reyes", "Khan",
    "Lin", "Walker", "Moreno", "Nguyen", "Shah", "Silva", "Tanaka", "Mensah", "Ali", "Brooks", "Costa", "Ferreira", "Hughes",
    "Ibrahim", "Jensen", "Lopez", "Morgan", "Nakamura", "Owens", "Perez", "Quinn", "Rivera", "Santos", "Torres", "Vega",
    "Wright",
];
const PREFIX: [&str; 24] = [
    "glowwith",
    "skinby",
    "dewy",
    "beautyby",
    "lashes",
    "curlsby",
    "the",
    "its",
    "makeupby",
    "simply",
    "hello",
    "glam",
    "barefaced",
    "softlook",
    "shelfie",
    "routine",
    "dailydew",
    "facetime",
    "hairby",
    "tintedby",
    "sunkissed",
    "selfcare",
    "minimal",
    "honest",
];
const SUFFIX: [&str; 12] = ["", "", "", ".beauty", "_glow", ".skin", "_mua", ".co", "daily", "_x", ".hair", "loves"];

fn log_uniform<R: Rng>(r: &mut R, lo: f64, hi: f64) -> i64 {
    let u: f64 = r.gen();
    (lo.ln() + u * (hi.ln() - lo.ln())).exp().round() as i64
}

pub fn creators(seed: i64, count: usize) -> Vec<SeedCreator> {
    let mut r = stream(seed, 0, "roster");
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut out = Vec::with_capacity(count);
    while out.len() < count {
        let first = FIRST[r.gen_range(0..FIRST.len())];
        let last = LAST[r.gen_range(0..LAST.len())];
        let style: u8 = r.gen_range(0..4);
        let mut handle = match style {
            0 => format!("{}{}", PREFIX[r.gen_range(0..PREFIX.len())], first.to_lowercase()),
            1 => format!("{}.{}", first.to_lowercase(), last.to_lowercase()),
            2 => format!("{}{}", first.to_lowercase(), SUFFIX[r.gen_range(0..SUFFIX.len())]),
            _ => format!("{}_{}{}", first.to_lowercase(), &last.to_lowercase()[..1], r.gen_range(1..99)),
        };
        handle.truncate(28);
        while seen.contains(&handle) {
            handle = format!("{}{}", &handle[..handle.len().min(26)], r.gen_range(2..99));
        }
        seen.insert(handle.clone());
        let tier: f64 = r.gen();
        let followers = if tier < 0.45 {
            log_uniform(&mut r, 1_200.0, 9_999.0)
        } else if tier < 0.80 {
            log_uniform(&mut r, 10_000.0, 99_999.0)
        } else if tier < 0.95 {
            log_uniform(&mut r, 100_000.0, 499_999.0)
        } else {
            log_uniform(&mut r, 500_000.0, 2_800_000.0)
        };
        let engagement: f64 = r.gen_range(0.04..0.45) * if followers < 10_000 { 1.4 } else { 1.0 };
        let avg_views = ((followers as f64) * engagement).round() as i64;
        let c: f64 = r.gen();
        let primary = if c < 0.45 {
            CATEGORIES[0]
        } else if c < 0.8 {
            CATEGORIES[1]
        } else {
            CATEGORIES[2]
        };
        let mut categories = vec![primary.to_string()];
        if r.gen::<f64>() < 0.35 {
            let other = CATEGORIES[r.gen_range(0..CATEGORIES.len())];
            if other != primary {
                categories.push(other.to_string());
            }
        }
        out.push(SeedCreator { handle, display_name: format!("{first} {last}"), followers, avg_views, categories });
    }
    out
}

fn c(field: F, op: O, value: V) -> Condition {
    Condition { field, op, value }
}

/// Live rule set v1 for the demo.
pub fn rules_v1() -> Vec<Rule> {
    vec![
        Rule {
            id: "r_block_tiny".into(),
            name: "Block tiny accounts".into(),
            action: RuleAction::AutoReject,
            conditions: vec![c(F::Followers, O::Lte, V::Int(1_500))],
        },
        Rule {
            id: "r_ghosters".into(),
            name: "Reject chronic no-shows".into(),
            action: RuleAction::AutoReject,
            conditions: vec![c(F::PostingRateBps, O::Lte, V::Int(2_500))],
        },
        Rule {
            id: "r_proven".into(),
            name: "Proven sellers".into(),
            action: RuleAction::AutoApprove,
            conditions: vec![c(F::Gmv30dCents, O::Gte, V::Int(50_000)), c(F::PostingRateBps, O::Gte, V::Int(6_000))],
        },
        Rule {
            id: "r_fit_micro".into(),
            name: "On-category micro and up".into(),
            action: RuleAction::AutoApprove,
            conditions: vec![
                c(F::Followers, O::Gte, V::Int(10_000)),
                c(F::CategoryMatch, O::Eq, V::Bool(true)),
                c(F::OpenSamples, O::Lte, V::Int(1)),
            ],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::rules::validate;

    #[test]
    fn roster_is_deterministic_unique_and_valid() {
        let a = creators(7, 400);
        assert_eq!(a, creators(7, 400));
        let handles: BTreeSet<_> = a.iter().map(|c| c.handle.as_str()).collect();
        assert_eq!(handles.len(), 400);
        for c in &a {
            assert!((2..=32).contains(&c.handle.len()), "{}", c.handle);
            assert!(c.handle.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'_'));
        }
        let macro_count = a.iter().filter(|c| c.followers >= 500_000).count();
        assert!((5..=40).contains(&macro_count));
    }

    #[test]
    fn demo_rules_are_valid() {
        assert!(validate(&rules_v1()).is_ok());
        for p in &PRODUCTS {
            assert!(p.cogs_cents < p.price_cents);
        }
    }
}
