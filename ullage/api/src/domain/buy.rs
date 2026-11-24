//! Landed cost and best-buy ranking with allocation limits.

use crate::model::{BuyOption, ExcludedReason, FreightWhy, SupplierRef, TerminalRef};

use super::money::cents;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PriceInfo {
    pub id: i64,
    pub micros: i64,
    /// False when the price is the latest one before today (no price posted today).
    pub is_today: bool,
}

/// One contract valid today for (terminal, product), with its price and freight to the site.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub terminal: TerminalRef,
    pub supplier: SupplierRef,
    pub contract_id: i64,
    pub price: Option<PriceInfo>,
    pub allocation_gal: i32,
    /// Gallons on all loads referencing the contract (planned loads reserve).
    pub used_gal: i64,
    pub freight: FreightWhy,
    pub freight_micros: i64,
}

/// Landed = rack + freight + tax (per gallon, micros).
pub fn landed(rack: i64, freight: i64, tax: i64) -> i64 {
    rack + freight + tax
}

/// Total cents for a per-gallon breakdown (sum of rounded components).
pub fn total_cents(rack: i64, freight: i64, tax: i64, gallons: i32) -> i64 {
    cents(rack, gallons) + cents(freight, gallons) + cents(tax, gallons)
}

/// Rank options: rankable (priced today and allocation remaining >= gallons) first by landed
/// cost ascending, tie-break allocation remaining descending, then terminal code; then the
/// unrankable ones with `rank = null`. Candidates with no price at all are dropped.
pub fn rank(cands: Vec<Candidate>, tax_micros: i64, gallons: i32) -> Vec<BuyOption> {
    let mut opts: Vec<BuyOption> = cands
        .into_iter()
        .filter_map(|c| {
            let price = c.price?;
            let remaining = i64::from(c.allocation_gal) - c.used_gal;
            let excluded = if !price.is_today {
                Some(ExcludedReason::NoPriceToday)
            } else if remaining < i64::from(gallons) {
                Some(ExcludedReason::AllocationExhausted)
            } else {
                None
            };
            Some(BuyOption {
                rank: None,
                terminal: c.terminal,
                supplier: c.supplier,
                contract_id: c.contract_id,
                rack_price_id: price.id,
                rack_micros: price.micros,
                freight_micros: c.freight_micros,
                tax_micros,
                landed_micros: landed(price.micros, c.freight_micros, tax_micros),
                total_cents: total_cents(price.micros, c.freight_micros, tax_micros, gallons),
                allocation_gal: c.allocation_gal,
                allocation_remaining_gal: remaining,
                rankable: excluded.is_none(),
                excluded_reason: excluded,
                why: c.freight,
            })
        })
        .collect();
    opts.sort_by(|a, b| {
        b.rankable
            .cmp(&a.rankable)
            .then(a.landed_micros.cmp(&b.landed_micros))
            .then(b.allocation_remaining_gal.cmp(&a.allocation_remaining_gal))
            .then(a.terminal.code.cmp(&b.terminal.code))
            .then(a.supplier.name.cmp(&b.supplier.name))
    });
    let mut n = 0;
    for o in opts.iter_mut().filter(|o| o.rankable) {
        n += 1;
        o.rank = Some(n);
    }
    opts
}

/// Best (lowest) landed cost among rankable options, if any.
pub fn best_landed(opts: &[BuyOption]) -> Option<i64> {
    opts.iter().filter(|o| o.rankable).map(|o| o.landed_micros).min()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(code: &str, contract: i64, price: Option<i64>, today: bool, alloc: i32, used: i64, freight: i64) -> Candidate {
        Candidate {
            terminal: TerminalRef { id: contract, code: code.into(), name: code.into(), city: "X".into() },
            supplier: SupplierRef { id: 1, name: "S".into() },
            contract_id: contract,
            price: price.map(|m| PriceInfo { id: contract * 10, micros: m, is_today: today }),
            allocation_gal: alloc,
            used_gal: used,
            freight: FreightWhy { straight_m: 0, road_factor_milli: 1250, road_m: 0, freight_rate_micros_per_gal_km: 729 },
            freight_micros: freight,
        }
    }

    #[test]
    fn ranks_by_landed_and_excludes_exhausted() {
        let opts = rank(
            vec![
                cand("AAA", 1, Some(2_400_000), true, 100_000, 0, 50_000),  // 2.634
                cand("BBB", 2, Some(2_300_000), true, 100_000, 95_000, 10_000), // cheapest but exhausted
                cand("CCC", 3, Some(2_350_000), true, 100_000, 0, 60_000),  // 2.594
                cand("DDD", 4, Some(2_000_000), false, 100_000, 0, 0),     // stale price
                cand("EEE", 5, None, true, 100_000, 0, 0),                  // no price at all
            ],
            184_000,
            9_000,
        );
        assert_eq!(opts.len(), 4);
        assert_eq!(opts[0].terminal.code, "CCC");
        assert_eq!(opts[0].rank, Some(1));
        assert_eq!(opts[0].landed_micros, 2_594_000);
        assert_eq!(opts[1].terminal.code, "AAA");
        assert_eq!(opts[1].rank, Some(2));
        assert_eq!(opts[2].rank, None);
        assert_eq!(opts[3].rank, None);
        let bbb = opts.iter().find(|o| o.terminal.code == "BBB").unwrap();
        assert_eq!(bbb.excluded_reason, Some(ExcludedReason::AllocationExhausted));
        assert_eq!(bbb.allocation_remaining_gal, 5_000);
        let ddd = opts.iter().find(|o| o.terminal.code == "DDD").unwrap();
        assert_eq!(ddd.excluded_reason, Some(ExcludedReason::NoPriceToday));
        assert_eq!(best_landed(&opts), Some(2_594_000));
        assert_eq!(opts[0].total_cents, total_cents(2_350_000, 60_000, 184_000, 9_000));
    }

    #[test]
    fn tie_breaks_by_remaining_then_code() {
        let opts = rank(
            vec![
                cand("BBB", 1, Some(2_000_000), true, 50_000, 0, 0),
                cand("AAA", 2, Some(2_000_000), true, 50_000, 0, 0),
                cand("CCC", 3, Some(2_000_000), true, 90_000, 0, 0),
            ],
            0,
            1_000,
        );
        let codes: Vec<_> = opts.iter().map(|o| o.terminal.code.as_str()).collect();
        assert_eq!(codes, ["CCC", "AAA", "BBB"]);
        assert!(best_landed(&[]).is_none());
    }
}
