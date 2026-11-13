//! Cap table view as of a date: OS vs FD, holders, groups, classes, pools and SAFE estimates
//! (domain-math §1).

use std::collections::BTreeMap;

use chrono::NaiveDate;
use num_traits::{One, Zero};

use crate::explain::{Input, Step, Unit};
use crate::ledger::{ClassDef, ClassKind, Id, State};
use crate::num::{floor_i64, fmt_ratio, human_shares, q, ratio, ratio_i, Q};

/// Holder grouping (contract `HolderGroup`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Founders,
    EmployeesAdvisors,
    Investors,
    Other,
    PoolAvailable,
}

impl Group {
    pub fn as_str(self) -> &'static str {
        match self {
            Group::Founders => "founders",
            Group::EmployeesAdvisors => "employees_advisors",
            Group::Investors => "investors",
            Group::Other => "other",
            Group::PoolAvailable => "pool_available",
        }
    }
    /// founder → founders; employee/advisor → employees_advisors; investor → investors; entity → other.
    pub fn for_kind(kind: &str) -> Group {
        match kind {
            "founder" => Group::Founders,
            "employee" | "advisor" => Group::EmployeesAdvisors,
            "investor" => Group::Investors,
            _ => Group::Other,
        }
    }
    pub fn parse(s: &str) -> Option<Group> {
        [Group::Founders, Group::EmployeesAdvisors, Group::Investors, Group::Other, Group::PoolAvailable]
            .into_iter()
            .find(|g| g.as_str() == s)
    }
}

/// A stakeholder's identity, as far as the engine needs it.
#[derive(Debug, Clone)]
pub struct Holder {
    pub id: Id,
    pub name: String,
    pub kind: String,
}

#[derive(Debug, Clone)]
pub struct HoldingRow {
    pub class: Id,
    pub shares: i64,
    pub as_converted: i64,
}

#[derive(Debug, Clone)]
pub struct HolderRow {
    pub id: Id,
    pub name: String,
    pub kind: String,
    pub group: Group,
    pub holdings: Vec<HoldingRow>,
    pub options_outstanding: i64,
    pub options_vested: i64,
    pub options_unvested: i64,
    pub os: i64,
    pub fd: i64,
    pub os_pct: Q,
    pub fd_pct: Q,
    pub safe_principal: Q,
    pub safe_estimate: i64,
}

#[derive(Debug, Clone)]
pub struct GroupRow {
    pub group: Group,
    pub os: i64,
    pub fd: i64,
    pub os_pct: Q,
    pub fd_pct: Q,
}

#[derive(Debug, Clone)]
pub struct ClassRow {
    pub id: Id,
    pub name: String,
    pub kind: ClassKind,
    pub seniority: Option<i32>,
    pub authorized: i64,
    pub issued: i64,
    pub as_converted: i64,
    pub options_outstanding: i64,
    pub pool_available: i64,
    pub fd: i64,
    pub fd_pct: Q,
    pub os_pct: Q,
    pub liquidation_preference: Q,
}

#[derive(Debug, Clone)]
pub struct PoolRow {
    pub id: Id,
    pub name: String,
    pub reserved: i64,
    pub granted: i64,
    pub exercised: i64,
    pub cancelled_returned: i64,
    pub outstanding: i64,
    pub available: i64,
    pub fd_pct: Q,
}

#[derive(Debug, Clone)]
pub struct SafeEstimate {
    pub id: Id,
    /// f_i = I_i / cap_i.
    pub ownership: Q,
    pub shares: i64,
}

/// The full projection.
#[derive(Debug, Clone)]
pub struct CapTable {
    pub as_of: NaiveDate,
    pub os: i64,
    pub options_outstanding: i64,
    pub pool_available: i64,
    pub fd: i64,
    pub safe_estimate_shares: i64,
    pub safe_principal: Q,
    pub liquidation_preference: Q,
    pub holders: Vec<HolderRow>,
    pub groups: Vec<GroupRow>,
    pub classes: Vec<ClassRow>,
    pub pools: Vec<PoolRow>,
    pub safe_estimates: BTreeMap<Id, SafeEstimate>,
    /// K = FD / (1 − F) used for the SAFE estimates (None if F ≥ 1 or no capped SAFE).
    pub safe_capitalization: Option<Q>,
}

/// Sort key for classes: common, preferred by seniority, then pools; name breaks ties.
pub fn class_order(c: &ClassDef) -> (u8, i32, String) {
    let k = match c.kind {
        ClassKind::Common => 0,
        ClassKind::Preferred => 1,
        ClassKind::OptionPool => 2,
    };
    (k, c.seniority.unwrap_or(i32::MAX), c.name.to_lowercase())
}

/// SAFE as-converted estimates: `K = FD/(1 − F)`, estimate_i = floor(f_i × K) for capped SAFEs.
pub fn safe_estimates(state: &State, fd: i64) -> (BTreeMap<Id, SafeEstimate>, Option<Q>) {
    let capped: Vec<(Id, Q)> = state
        .safe_order
        .iter()
        .filter_map(|id| state.safes.get(id))
        .filter(|s| s.conversion.is_none())
        .filter_map(|s| s.cap.as_ref().filter(|c| !c.is_zero()).map(|c| (s.id, &s.principal / c)))
        .collect();
    let f: Q = capped.iter().map(|(_, f)| f.clone()).sum();
    let mut out = BTreeMap::new();
    if capped.is_empty() || f >= Q::one() {
        return (out, None);
    }
    let k = q(fd) / (Q::one() - f);
    for (id, fi) in capped {
        let shares = floor_i64(&(&fi * &k));
        out.insert(id, SafeEstimate { id, ownership: fi, shares });
    }
    (out, Some(k))
}

/// Projects replayed state into the cap table view.
pub fn build(state: &State, classes: &[ClassDef], holders: &[Holder], as_of: NaiveDate) -> CapTable {
    let class_map: BTreeMap<Id, &ClassDef> = classes.iter().map(|c| (c.id, c)).collect();

    // Per-holder positions.
    #[derive(Default)]
    struct Acc {
        holdings: Vec<HoldingRow>,
        os: i64,
        opt_out: i64,
        opt_vested: i64,
        safe_principal: Q,
        safe_estimate: i64,
    }
    let mut acc: BTreeMap<Id, Acc> = BTreeMap::new();
    let mut class_as_converted: BTreeMap<Id, i64> = BTreeMap::new();
    for ((holder, class), shares) in &state.holdings {
        if *shares == 0 {
            continue;
        }
        let Some(c) = class_map.get(class) else { continue };
        let ac = c.as_converted(*shares);
        let a = acc.entry(*holder).or_default();
        a.holdings.push(HoldingRow { class: *class, shares: *shares, as_converted: ac });
        a.os += ac;
        *class_as_converted.entry(*class).or_default() += ac;
    }
    for gid in &state.grant_order {
        let Some(g) = state.grants.get(gid) else { continue };
        let out = g.outstanding();
        if out <= 0 {
            continue;
        }
        let a = acc.entry(g.holder).or_default();
        a.opt_out += out;
        a.opt_vested += g.vested_unexercised(as_of);
    }
    let os: i64 = acc.values().map(|a| a.os).sum();
    let options_outstanding: i64 = state.pools.values().map(|p| p.outstanding()).sum();
    let pool_available: i64 = state.pools.values().map(|p| p.available()).sum();
    let fd = os + options_outstanding + pool_available;

    let (estimates, k) = safe_estimates(state, fd);
    let mut safe_principal = Q::zero();
    for sid in &state.safe_order {
        let Some(s) = state.safes.get(sid) else { continue };
        if s.conversion.is_some() {
            continue;
        }
        safe_principal += &s.principal;
        let a = acc.entry(s.holder).or_default();
        a.safe_principal += &s.principal;
        a.safe_estimate += estimates.get(sid).map(|e| e.shares).unwrap_or(0);
    }
    let safe_estimate_shares = estimates.values().map(|e| e.shares).sum();

    let holder_info: BTreeMap<Id, &Holder> = holders.iter().map(|h| (h.id, h)).collect();
    let mut rows: Vec<HolderRow> = acc
        .into_iter()
        .filter(|(_, a)| a.os != 0 || a.opt_out != 0 || !a.safe_principal.is_zero())
        .map(|(id, mut a)| {
            let (name, kind) = holder_info
                .get(&id)
                .map(|h| (h.name.clone(), h.kind.clone()))
                .unwrap_or_else(|| ("Unknown".into(), "entity".into()));
            a.holdings.sort_by_key(|h| class_map.get(&h.class).map(|c| class_order(c)));
            let hfd = a.os + a.opt_out;
            HolderRow {
                id,
                group: Group::for_kind(&kind),
                name,
                kind,
                holdings: a.holdings,
                options_outstanding: a.opt_out,
                options_vested: a.opt_vested,
                options_unvested: a.opt_out - a.opt_vested,
                os: a.os,
                fd: hfd,
                os_pct: ratio_i(a.os, os),
                fd_pct: ratio_i(hfd, fd),
                safe_principal: a.safe_principal,
                safe_estimate: a.safe_estimate,
            }
        })
        .collect();
    rows.sort_by(|a, b| b.fd.cmp(&a.fd).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())).then(a.id.cmp(&b.id)));

    // Groups.
    let mut g: BTreeMap<Group, (i64, i64)> = BTreeMap::new();
    for r in &rows {
        let e = g.entry(r.group).or_default();
        e.0 += r.os;
        e.1 += r.fd;
    }
    let mut groups: Vec<GroupRow> = g
        .into_iter()
        .filter(|(_, (o, f))| *o != 0 || *f != 0)
        .map(|(group, (o, f))| GroupRow { group, os: o, fd: f, os_pct: ratio_i(o, os), fd_pct: ratio_i(f, fd) })
        .collect();
    groups.sort_by(|a, b| b.fd.cmp(&a.fd).then(a.group.cmp(&b.group)));
    if !state.pools.is_empty() || classes.iter().any(|c| c.kind == ClassKind::OptionPool) {
        groups.push(GroupRow {
            group: Group::PoolAvailable,
            os: 0,
            fd: pool_available,
            os_pct: Q::zero(),
            fd_pct: ratio_i(pool_available, fd),
        });
    }

    // Classes.
    let mut sorted: Vec<&ClassDef> = classes.iter().collect();
    sorted.sort_by_key(|c| class_order(c));
    let mut class_rows = Vec::new();
    let mut pools = Vec::new();
    let mut lp_total = Q::zero();
    for c in sorted {
        let issued = state.issued_in(c.id);
        let p = state.pool(c.id);
        let (authorized, ac, opt, avail) = match c.kind {
            ClassKind::OptionPool => (p.reserved, 0, p.outstanding(), p.available()),
            _ => (c.authorized.unwrap_or(0), class_as_converted.get(&c.id).copied().unwrap_or(0), 0, 0),
        };
        let class_fd = ac + opt + avail;
        let lp = c.liquidation_preference(issued);
        lp_total += &lp;
        class_rows.push(ClassRow {
            id: c.id,
            name: c.name.clone(),
            kind: c.kind,
            seniority: if c.kind == ClassKind::Preferred { c.seniority } else { None },
            authorized,
            issued: if c.kind == ClassKind::OptionPool { 0 } else { issued },
            as_converted: ac,
            options_outstanding: opt,
            pool_available: avail,
            fd: class_fd,
            fd_pct: ratio_i(class_fd, fd),
            os_pct: ratio_i(ac, os),
            liquidation_preference: lp,
        });
        if c.kind == ClassKind::OptionPool {
            pools.push(PoolRow {
                id: c.id,
                name: c.name.clone(),
                reserved: p.reserved,
                granted: p.granted,
                exercised: p.exercised,
                cancelled_returned: p.cancelled_returned,
                outstanding: p.outstanding(),
                available: p.available(),
                fd_pct: ratio_i(p.available(), fd),
            });
        }
    }

    CapTable {
        as_of,
        os,
        options_outstanding,
        pool_available,
        fd,
        safe_estimate_shares,
        safe_principal,
        liquidation_preference: lp_total,
        holders: rows,
        groups,
        classes: class_rows,
        pools,
        safe_estimates: estimates,
        safe_capitalization: k,
    }
}

/// Explain step for a holder's FD % (used by the explain endpoint).
pub fn holder_pct_step(name: &str, holder_shares: i64, total: i64, basis: &str) -> Step {
    let (label, total_name, total_ref) = if basis == "fd" {
        (format!("{name}'s share of FD"), "FD shares", "fd_total")
    } else {
        (format!("{name}'s share of outstanding"), "Outstanding shares", "os_total")
    };
    let v = ratio(&q(holder_shares), &q(total));
    Step::new(
        if basis == "fd" { "holder_fd_pct" } else { "holder_os_pct" },
        label,
        format!("holder {} shares ÷ {}", if basis == "fd" { "FD" } else { "outstanding" }, total_name),
        format!("{} ÷ {} = {}", human_shares(holder_shares), human_shares(total), fmt_ratio(&v)),
        vec![Input::new(format!("{name} shares"), holder_shares.to_string()), Input::step(total_name, total.to_string(), total_ref)],
        fmt_ratio(&v),
        Unit::Ratio,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::{replay, Op, Tx};
    use crate::num::{fmt_ratio, frac};
    use crate::vesting::Terms;
    use uuid::Uuid;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }
    fn id(n: u128) -> Id {
        Uuid::from_u128(n)
    }

    /// Fixture `captable_os_fd_01` (domain-math Example 1).
    #[test]
    fn captable_os_fd_01() {
        let common = ClassDef {
            id: id(1),
            name: "Common".into(),
            kind: ClassKind::Common,
            underlying: None,
            authorized: Some(20_000_000),
            oip: None,
            seniority: None,
            multiple: None,
            participation: None,
            cap_multiple: None,
            conversion_ratio: None,
        };
        let seed = ClassDef {
            id: id(2),
            name: "Series Seed".into(),
            kind: ClassKind::Preferred,
            authorized: Some(2_000_000),
            oip: Some(q(1)),
            seniority: Some(1),
            multiple: Some(q(1)),
            participation: Some(crate::ledger::Participation::None),
            conversion_ratio: Some(q(1)),
            ..common.clone()
        };
        let pool = ClassDef { id: id(3), name: "Pool".into(), kind: ClassKind::OptionPool, underlying: Some(id(1)), authorized: None, ..common.clone() };
        let terms = |qty, s: &str| Terms { quantity: qty, start: d(s), months: 48, cliff: 12, frequency: 1 };
        let mk = |seq: i64, date: &str, op: Op| Tx { id: id(1000 + seq as u128), seq, date: d(date), op };
        let txs = vec![
            mk(1, "2023-01-01", Op::IssueShares { holder: id(10), class: id(1), quantity: 4_000_000, price: None }),
            mk(2, "2023-01-01", Op::IssueShares { holder: id(11), class: id(1), quantity: 3_000_000, price: None }),
            mk(3, "2023-01-01", Op::AuthorizePool { pool: id(3), quantity: 1_500_000 }),
            mk(4, "2023-06-01", Op::IssueShares { holder: id(12), class: id(2), quantity: 1_000_000, price: Some(q(1)) }),
            mk(5, "2024-03-01", Op::Grant { holder: id(20), pool: id(3), quantity: 48_000, strike: frac(1, 10), terms: terms(48_000, "2024-03-01"), expiration: d("2034-03-01") }),
            mk(6, "2023-01-02", Op::Grant { holder: id(21), pool: id(3), quantity: 120_000, strike: frac(1, 10), terms: terms(120_000, "2023-01-02"), expiration: d("2033-01-01") }),
            mk(7, "2025-01-02", Op::Exercise { grant: id(1006), quantity: 20_000 }),
            mk(8, "2024-01-01", Op::Grant { holder: id(22), pool: id(3), quantity: 30_000, strike: frac(1, 10), terms: terms(30_000, "2024-01-01"), expiration: d("2034-01-01") }),
            mk(9, "2024-02-01", Op::CancelOptions { grant: id(1008), quantity: 30_000, return_to_pool: true }),
            mk(10, "2025-01-01", Op::IssueSafe { holder: id(30), principal: q(500_000), cap: Some(q(10_000_000)), discount: None }),
        ];
        let classes = vec![common, seed, pool];
        let holders: Vec<Holder> = [(10, "Founder A", "founder"), (11, "Founder B", "founder"), (12, "Seed Fund", "investor"), (20, "Emp 1", "employee"), (21, "Emp 2", "employee"), (22, "Emp 3", "employee"), (30, "SAFE Co", "investor")]
            .iter()
            .map(|(i, n, k)| Holder { id: id(*i), name: (*n).into(), kind: (*k).into() })
            .collect();
        let as_of = d("2025-06-30");
        let st = replay(&classes, &txs, Some(as_of)).unwrap();
        let ct = build(&st, &classes, &holders, as_of);
        assert_eq!(ct.os, 8_020_000);
        assert_eq!(ct.options_outstanding, 148_000);
        assert_eq!(ct.pool_available, 1_332_000);
        assert_eq!(ct.fd, 9_500_000);
        let row = |i: u128| ct.holders.iter().find(|h| h.id == id(i)).unwrap();
        assert_eq!(fmt_ratio(&row(10).os_pct), "0.4987531172");
        assert_eq!(fmt_ratio(&row(10).fd_pct), "0.4210526316");
        assert_eq!(fmt_ratio(&row(21).os_pct), "0.0024937656");
        assert_eq!(fmt_ratio(&row(21).fd_pct), "0.0126315789");
        assert_eq!(fmt_ratio(&row(12).fd_pct), "0.1052631579");
        assert_eq!(fmt_ratio(&ct.pools[0].fd_pct), "0.1402105263");
        let pool_class = ct.classes.iter().find(|c| c.id == id(3)).unwrap();
        assert_eq!(pool_class.fd, 148_000 + 1_332_000);
        assert_eq!(ct.safe_capitalization, Some(q(10_000_000)));
        assert_eq!(ct.safe_estimate_shares, 500_000);
        assert_eq!(row(30).safe_estimate, 500_000);
        assert_eq!(ct.liquidation_preference, q(1_000_000));
        assert!(ct.holders.iter().all(|h| h.id != id(22)));
        // Emp 1 at 2025-06-30: 15 of 48 months vested.
        assert_eq!(row(20).options_vested, 15_000);
    }
}
