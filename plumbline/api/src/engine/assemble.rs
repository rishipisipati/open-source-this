//! Deterministic greedy auto-fill with a human-readable reason per pick.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::bank::{BankItem, BlueprintSpec, Enemies};
use super::types::{fmt, ItemStatus};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct AssemblePick {
    pub item_id: i64,
    pub domain_id: i64,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct AssembleUnfilled {
    pub domain_id: i64,
    pub missing: i32,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct AssembleResult {
    pub item_ids: Vec<i64>,
    pub picks: Vec<AssemblePick>,
    pub unfilled: Vec<AssembleUnfilled>,
}

/// Keep `kept` (known ids, first occurrence), then fill each domain to its quota from approved,
/// not over-exposed items that are not enemies of anything already chosen. Ranking: inside the
/// target p band first, then highest r_pb, then lowest id. Same input, same output.
pub fn assemble(bp: &BlueprintSpec, length: i32, kept: &[i64], bank: &HashMap<i64, BankItem>, enemies: &Enemies) -> AssembleResult {
    let mut chosen: Vec<i64> = Vec::new();
    let mut chosen_set: HashSet<i64> = HashSet::new();
    for id in kept {
        if bank.contains_key(id) && chosen_set.insert(*id) {
            chosen.push(*id);
        }
    }
    let mut slots_left = (length.max(0) as usize).saturating_sub(chosen.len());
    let band = format!("{:.2}-{:.2}", bp.target_p_min, bp.target_p_max);

    let mut picks = Vec::new();
    let mut unfilled = Vec::new();
    for (domain_id, quota) in bp.quotas(length) {
        let name = bp.domain_name(domain_id);
        let have = chosen.iter().filter(|id| bank.get(id).is_some_and(|i| i.domain_id == domain_id)).count() as i32;
        let need = (quota - have).max(0);
        if need == 0 {
            continue;
        }
        let mut cands: Vec<&BankItem> = bank
            .values()
            .filter(|i| {
                i.domain_id == domain_id && i.status == ItemStatus::Approved && !i.over_exposed(bp) && !chosen_set.contains(&i.id)
            })
            .collect();
        let eligible_total = cands.len();
        cands.sort_by(|a, b| {
            bp.in_band(b.p)
                .cmp(&bp.in_band(a.p))
                .then(b.r_pb.partial_cmp(&a.r_pb).unwrap_or(std::cmp::Ordering::Equal))
                .then(a.id.cmp(&b.id))
        });
        let mut got = 0;
        let mut enemy_skips = 0;
        let mut pending_skips: Vec<String> = Vec::new();
        for c in cands {
            if got >= need || slots_left == 0 {
                break;
            }
            if let Some(foe) = chosen.iter().find(|x| enemies.are_enemies(**x, c.id)) {
                enemy_skips += 1;
                let foe_code = bank.get(foe).map_or_else(|| format!("#{foe}"), |f| f.code.clone());
                pending_skips.push(format!("{} (enemy of {foe_code})", c.code));
                continue;
            }
            got += 1;
            let rank = if got == 1 { "Highest" } else { "Next-highest" };
            let mut reason = if bp.in_band(c.p) {
                format!("{rank} r_pb ({}) in {name} within p {band}", fmt(c.r_pb, 2))
            } else {
                format!(
                    "No in-band item left in {name}; {} r_pb ({}) with p {} outside {band}",
                    rank.to_lowercase(),
                    fmt(c.r_pb, 2),
                    fmt(c.p, 2)
                )
            };
            if c.estimated {
                reason.push_str(" (domain prior, no history yet)");
            }
            if pending_skips.is_empty() {
                reason.push_str(", no enemies");
            } else {
                reason.push_str(&format!("; skipped {}", pending_skips.join(", ")));
                pending_skips.clear();
            }
            reason.push_str(&format!(" - pick {} of {need} for {name}", got));
            picks.push(AssemblePick { item_id: c.id, domain_id, reason });
            chosen.push(c.id);
            chosen_set.insert(c.id);
            slots_left -= 1;
        }
        if got < need {
            let missing = need - got;
            let reason = if slots_left == 0 && eligible_total > got as usize + enemy_skips {
                format!("The form is already full ({length} items); {name} keeps {} of its quota of {quota}.", have + got)
            } else if enemy_skips > 0 {
                format!(
                    "Only {} eligible items in {name} for {need} open slots ({enemy_skips} excluded as enemies of chosen items).",
                    eligible_total - enemy_skips
                )
            } else {
                format!("Only {eligible_total} eligible items in {name} for {need} open slots.")
            };
            unfilled.push(AssembleUnfilled { domain_id, missing, reason });
        }
    }
    AssembleResult { item_ids: chosen, picks, unfilled }
}

#[cfg(test)]
mod tests {
    use super::super::bank::fixtures::{blueprint, item};
    use super::*;

    fn bank() -> HashMap<i64, BankItem> {
        let mut v = Vec::new();
        let mut id = 1;
        for d in 1..=5 {
            for j in 0..20 {
                let p = 0.3 + 0.03 * f64::from(j);
                let r = 0.1 + 0.015 * f64::from((j * 7) % 20);
                v.push(item(id, d, p, r));
                id += 1;
            }
        }
        v.into_iter().map(|i| (i.id, i)).collect()
    }

    #[test]
    fn fills_quotas_deterministically() {
        let bp = blueprint();
        let b = bank();
        let en = Enemies::default();
        let r1 = assemble(&bp, 60, &[], &b, &en);
        let r2 = assemble(&bp, 60, &[], &b, &en);
        assert_eq!(r1, r2);
        assert_eq!(r1.item_ids.len(), 60);
        assert!(r1.unfilled.is_empty());
        for (d, q) in bp.quotas(60) {
            assert_eq!(r1.item_ids.iter().filter(|id| b[id].domain_id == d).count() as i32, q);
        }
        // first pick in domain 1 is the in-band item with highest r_pb
        let first = &r1.picks[0];
        let best = b
            .values()
            .filter(|i| i.domain_id == 1 && bp.in_band(i.p))
            .max_by(|a, c| a.r_pb.partial_cmp(&c.r_pb).unwrap_or(std::cmp::Ordering::Equal).then(c.id.cmp(&a.id)))
            .map(|i| i.id);
        assert_eq!(Some(first.item_id), best);
        assert!(first.reason.starts_with("Highest r_pb"));
    }

    #[test]
    fn skips_enemies_and_over_exposed_and_reports_unfilled() {
        let bp = blueprint();
        let mut b = bank();
        let first = assemble(&bp, 60, &[], &b, &Enemies::default()).picks[0].item_id;
        // make the best item an enemy of a kept item
        let en = Enemies::new([(first, 21)]);
        let r = assemble(&bp, 60, &[21], &b, &en);
        assert!(!r.item_ids.contains(&first));
        assert!(r.picks.iter().any(|p| p.reason.contains("enemy of PL-0021")));
        assert_eq!(r.item_ids[0], 21);
        // over-expose everything in domain 5 -> unfilled
        for i in b.values_mut() {
            if i.domain_id == 5 {
                i.exposure = 10_000;
            }
        }
        let r = assemble(&bp, 60, &[], &b, &Enemies::default());
        let u = r.unfilled.iter().find(|u| u.domain_id == 5).map(|u| u.missing);
        assert_eq!(u, Some(9));
    }
}
