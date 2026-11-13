//! Exit waterfall (closed form, domain-math §5.3), cents allocation (§5.6) and exact breakpoints (§6).

use std::collections::{BTreeMap, BTreeSet};

use num_bigint::BigInt;
use num_traits::{One, Signed, ToPrimitive, Zero};

use crate::explain::{Input, Step, Unit};
use crate::num::{fmt_money, fmt_price, fmt_short, floor_i64, human_money, human_price, human_shares, q, ratio, round_half_up, Q};

/// Participation of a preferred (or synthetic SAFE) class.
#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    None,
    Full,
    /// Total return cap `CAP_c` (including the LP).
    Capped(Q),
}

/// A class with a liquidation preference.
#[derive(Debug, Clone)]
pub struct PrefClass {
    pub key: String,
    pub name: String,
    /// `preferred` or `safe`.
    pub kind: &'static str,
    pub rank: i32,
    /// Seniority shown to users (`None` for synthetic SAFE classes).
    pub seniority: Option<i32>,
    /// As-converted shares `n_c`.
    pub n: i64,
    pub lp: Q,
    pub part: Part,
    /// (holder key, shares held in the class) — payouts are pro-rata by these.
    pub holders: Vec<(String, i64)>,
}

/// A common class (no preference).
#[derive(Debug, Clone)]
pub struct CommonClass {
    pub key: String,
    pub name: String,
    pub holders: Vec<(String, i64)>,
}

/// Outstanding options of one holder at one strike, in one pool.
#[derive(Debug, Clone)]
pub struct OptionLot {
    pub class_key: String,
    pub class_name: String,
    pub holder_key: String,
    pub n: i64,
    pub strike: Q,
}

#[derive(Debug, Clone, Default)]
pub struct WInput {
    pub prefs: Vec<PrefClass>,
    pub commons: Vec<CommonClass>,
    pub options: Vec<OptionLot>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Takes {
    Preference,
    Converts,
    Participates,
    Capped,
    Common,
    Options,
    Nothing,
}

impl Takes {
    pub fn as_str(self) -> &'static str {
        match self {
            Takes::Preference => "preference",
            Takes::Converts => "converts",
            Takes::Participates => "participates",
            Takes::Capped => "capped",
            Takes::Common => "common",
            Takes::Options => "options",
            Takes::Nothing => "nothing",
        }
    }
}

/// One holder's take from one class.
#[derive(Debug, Clone)]
pub struct Line {
    pub holder_key: String,
    pub class_key: String,
    pub class_name: String,
    pub as_converted: i64,
    pub exact: Q,
    pub preference: Q,
    pub takes: Takes,
    /// Cents after largest-remainder allocation.
    pub cents: i64,
}

#[derive(Debug, Clone)]
pub struct ClassOut {
    pub key: String,
    pub name: String,
    pub kind: &'static str,
    pub seniority: Option<i32>,
    pub as_converted: i64,
    pub lp: Q,
    pub exact: Q,
    pub cents: i64,
    pub takes: Takes,
    pub converted: bool,
    pub threshold: Option<Q>,
}

#[derive(Debug, Clone)]
pub struct WOut {
    pub e: Q,
    pub v: Q,
    pub total_pref: Q,
    pub lines: Vec<Line>,
    pub classes: Vec<ClassOut>,
    /// Holder key → cents (Σ = E × 100 when E has ≤ 2 dp).
    pub holder_cents: BTreeMap<String, i64>,
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone)]
pub struct Breakpoint {
    pub index: usize,
    pub e: Q,
    pub v: Q,
    pub labels: Vec<String>,
    pub class_keys: Vec<String>,
    /// Holder key → exact payout.
    pub payouts: BTreeMap<String, Q>,
    /// Class key → exact payout.
    pub per_class: BTreeMap<String, Q>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WaterfallError {
    pub code: &'static str,
    pub message: String,
}

fn pref_pay(c: &PrefClass, v: &Q) -> Q {
    let nv = q(c.n) * v;
    match &c.part {
        Part::None => {
            if nv > c.lp {
                nv
            } else {
                c.lp.clone()
            }
        }
        Part::Full => &c.lp + nv,
        Part::Capped(cap) => {
            let lpn = &c.lp + &nv;
            let capped = if lpn < *cap { lpn } else { cap.clone() };
            if nv > capped {
                nv
            } else {
                capped
            }
        }
    }
}

fn option_pay(o: &OptionLot, v: &Q) -> Q {
    if *v > o.strike {
        q(o.n) * (v - &o.strike)
    } else {
        Q::zero()
    }
}

fn common_shares(inp: &WInput) -> i64 {
    inp.commons.iter().flat_map(|c| c.holders.iter().map(|h| h.1)).sum()
}

/// E(v): total distributed when the common value per share is `v` (v > 0 branch).
pub fn total_at(inp: &WInput, v: &Q) -> Q {
    let mut t: Q = inp.prefs.iter().map(|c| pref_pay(c, v)).sum();
    t += q(common_shares(inp)) * v;
    for o in &inp.options {
        t += option_pay(o, v);
    }
    t
}

/// Total liquidation preference L = E(0).
pub fn total_preference(inp: &WInput) -> Q {
    inp.prefs.iter().map(|c| c.lp.clone()).sum()
}

fn conversion_threshold(c: &PrefClass) -> Option<Q> {
    if c.n <= 0 {
        return None;
    }
    match &c.part {
        Part::None => Some(&c.lp / q(c.n)),
        Part::Capped(cap) => Some(cap / q(c.n)),
        Part::Full => None,
    }
}

/// Kink set κ with labels: (v, label, class key).
fn kinks(inp: &WInput) -> Vec<(Q, String, Option<String>)> {
    let mut out = Vec::new();
    for c in &inp.prefs {
        if c.n <= 0 {
            continue;
        }
        let n = q(c.n);
        match &c.part {
            Part::None => out.push((&c.lp / &n, format!("{} converts to common", c.name), Some(c.key.clone()))),
            Part::Capped(cap) => {
                out.push(((cap - &c.lp) / &n, format!("{} reaches participation cap", c.name), Some(c.key.clone())));
                out.push((cap / &n, format!("{} converts to common", c.name), Some(c.key.clone())));
            }
            Part::Full => {}
        }
    }
    let mut strikes: BTreeSet<Q> = BTreeSet::new();
    for o in &inp.options {
        if o.n > 0 {
            strikes.insert(o.strike.clone());
        }
    }
    for k in strikes {
        let label = format!("Options at {} enter the money", strike_label(&k));
        out.push((k, label, None));
    }
    out.retain(|(k, _, _)| k.is_positive());
    out
}

fn strike_label(k: &Q) -> String {
    let cents = k * q(100);
    if cents.is_integer() {
        format!("${}", crate::num::fmt_fixed(k, 2))
    } else {
        format!("${}", fmt_short(k, 6))
    }
}

/// Finds v for E > L by walking the kinks (exact on each linear segment).
fn solve_v(inp: &WInput, e: &Q) -> Result<(Q, Q, Q), WaterfallError> {
    let mut ks: Vec<Q> = kinks(inp).into_iter().map(|k| k.0).collect();
    ks.sort();
    ks.dedup();
    let slope_tail: i64 = inp.prefs.iter().map(|c| c.n).sum::<i64>() + common_shares(inp) + inp.options.iter().map(|o| o.n).sum::<i64>();
    let mut lo = Q::zero();
    let mut e_lo = total_at(inp, &lo);
    for k in ks {
        let e_k = total_at(inp, &k);
        if e_k >= *e {
            let v = &lo + (e - &e_lo) * (&k - &lo) / (&e_k - &e_lo);
            return Ok((v, lo, k));
        }
        lo = k;
        e_lo = e_k;
    }
    if slope_tail <= 0 {
        return Err(WaterfallError { code: "out_of_range", message: "No holder can receive proceeds above the total preference.".into() });
    }
    let mut hi = (&lo + Q::one()) * q(2);
    while total_at(inp, &hi) < *e {
        hi = &hi * q(2);
    }
    let e_hi = total_at(inp, &hi);
    let v = &lo + (e - &e_lo) * (&hi - &lo) / (&e_hi - &e_lo);
    Ok((v, lo, hi))
}

/// Exact per-class payouts and option payouts at net proceeds `e`.
/// (v, per-class payouts, per-option payouts, bracketing kinks when v > 0).
type Distribution = (Q, Vec<Q>, Vec<Q>, Option<(Q, Q)>);

fn distribute(inp: &WInput, e: &Q) -> Result<Distribution, WaterfallError> {
    let l = total_preference(inp);
    if *e <= l {
        let mut pays = vec![Q::zero(); inp.prefs.len()];
        let ranks: BTreeSet<i32> = inp.prefs.iter().map(|c| c.rank).collect();
        let mut rem = e.clone();
        for r in ranks {
            let idx: Vec<usize> = (0..inp.prefs.len()).filter(|i| inp.prefs[*i].rank == r).collect();
            let lr: Q = idx.iter().map(|i| inp.prefs[*i].lp.clone()).sum();
            if lr.is_zero() {
                continue;
            }
            let pay = if rem < lr { rem.clone() } else { lr.clone() };
            for i in &idx {
                pays[*i] = &pay * &inp.prefs[*i].lp / &lr;
            }
            rem -= pay;
        }
        return Ok((Q::zero(), pays, vec![Q::zero(); inp.options.len()], None));
    }
    let (v, lo, hi) = solve_v(inp, e)?;
    let pays = inp.prefs.iter().map(|c| pref_pay(c, &v)).collect();
    let opts = inp.options.iter().map(|o| option_pay(o, &v)).collect();
    Ok((v, pays, opts, Some((lo, hi))))
}

fn pref_takes(c: &PrefClass, v: &Q, pay: &Q, converted: bool) -> Takes {
    if pay.is_zero() {
        return Takes::Nothing;
    }
    if converted {
        return Takes::Converts;
    }
    if !v.is_positive() {
        return Takes::Preference;
    }
    match &c.part {
        Part::None => Takes::Preference,
        Part::Full => Takes::Participates,
        Part::Capped(cap) => {
            if &c.lp + q(c.n) * v >= *cap {
                Takes::Capped
            } else {
                Takes::Participates
            }
        }
    }
}

/// Pro-rata split of `total` over `holders` by shares.
fn split(total: &Q, holders: &[(String, i64)]) -> Vec<Q> {
    let sum: i64 = holders.iter().map(|h| h.1).sum();
    holders.iter().map(|h| ratio(&(total * q(h.1)), &q(sum))).collect()
}

/// Largest-remainder allocation of `target` cents across exact amounts (ties by key ascending).
pub fn largest_remainder(amounts: &[(String, Q)], target: i64) -> Vec<i64> {
    let hundred = Q::from_integer(BigInt::from(100));
    let mut fl: Vec<i64> = amounts.iter().map(|(_, a)| floor_i64(&(a * &hundred))).collect();
    let rem = target - fl.iter().sum::<i64>();
    if rem > 0 {
        let mut order: Vec<usize> = (0..amounts.len()).collect();
        let frac_of = |i: usize| &amounts[i].1 * &hundred - q(fl[i]);
        order.sort_by(|a, b| frac_of(*b).cmp(&frac_of(*a)).then_with(|| amounts[*a].0.cmp(&amounts[*b].0)));
        for i in order.into_iter().take(rem as usize) {
            fl[i] += 1;
        }
    }
    fl
}

/// Runs the waterfall at net proceeds `e` (≥ 0).
pub fn waterfall(inp: &WInput, e: &Q) -> Result<WOut, WaterfallError> {
    let l = total_preference(inp);
    let (v, pays, opt_pays, bracket) = distribute(inp, e)?;
    let mut lines = Vec::new();
    let mut classes = Vec::new();
    let mut steps = Vec::new();

    // Preference stack steps.
    if *e <= l {
        let ranks: BTreeSet<i32> = inp.prefs.iter().map(|c| c.rank).collect();
        let mut rem = e.clone();
        for r in ranks {
            let lr: Q = inp.prefs.iter().filter(|c| c.rank == r).map(|c| c.lp.clone()).sum();
            let pay = if rem < lr { rem.clone() } else { lr.clone() };
            steps.push(Step::new(
                format!("pref_rank_{r}"),
                format!("Rank {r} preferences"),
                "paid = min(remaining, Σ LP in rank), split pro-rata by LP",
                format!("min({}, {}) = {}", human_money(&rem), human_money(&lr), human_money(&pay)),
                vec![Input::new("Remaining", fmt_money(&rem)), Input::new("Σ LP", fmt_money(&lr))],
                fmt_money(&pay),
                Unit::Money,
            ));
            rem -= pay;
        }
    } else {
        let ranks: BTreeSet<i32> = inp.prefs.iter().map(|c| c.rank).collect();
        for r in ranks {
            let lr: Q = inp.prefs.iter().filter(|c| c.rank == r).map(|c| c.lp.clone()).sum();
            steps.push(Step::new(
                format!("pref_rank_{r}"),
                format!("Rank {r} preferences"),
                "Common is junior to every preference, so when common receives value every unconverted LP is paid in full",
                format!("Σ LP = {}", human_money(&lr)),
                vec![],
                fmt_money(&lr),
                Unit::Money,
            ));
        }
    }

    for (i, c) in inp.prefs.iter().enumerate() {
        let th = conversion_threshold(c);
        let converted = th.as_ref().map(|t| v > *t).unwrap_or(false);
        let takes = pref_takes(c, &v, &pays[i], converted);
        let parts = split(&pays[i], &c.holders);
        let lp_parts = split(&c.lp, &c.holders);
        let sum_sh: i64 = c.holders.iter().map(|h| h.1).sum();
        for (j, (h, sh)) in c.holders.iter().enumerate() {
            let pref = if converted {
                Q::zero()
            } else if v.is_positive() {
                if parts[j] < lp_parts[j] { parts[j].clone() } else { lp_parts[j].clone() }
            } else {
                parts[j].clone()
            };
            let ac = if sum_sh == 0 { 0 } else { floor_i64(&(q(c.n) * q(*sh) / q(sum_sh))) };
            lines.push(Line { holder_key: h.clone(), class_key: c.key.clone(), class_name: c.name.clone(), as_converted: ac, exact: parts[j].clone(), preference: pref, takes, cents: 0 });
        }
        let nv = q(c.n) * &v;
        steps.push(Step::new(
            format!("class_{}_decision", c.key),
            format!("{} decision", c.name),
            match c.part {
                Part::None => "pay = max(LP, n × v); converts when v > LP ÷ n",
                Part::Full => "pay = LP + n × v (full participation never converts)",
                Part::Capped(_) => "pay = max(min(LP + n × v, CAP), n × v); converts when v > CAP ÷ n",
            },
            format!(
                "LP {} vs as-converted {} × {} = {} → {}",
                human_money(&c.lp),
                human_shares(c.n),
                human_price(&v),
                human_money(&nv),
                if converted { "converts" } else { takes.as_str() }
            ),
            vec![Input::new("LP", fmt_money(&c.lp)), Input::new("n", c.n.to_string()), Input::step("v", fmt_price(&v), "common_value_per_share")],
            fmt_money(&pays[i]),
            Unit::Money,
        ));
        classes.push(ClassOut {
            key: c.key.clone(),
            name: c.name.clone(),
            kind: c.kind,
            seniority: c.seniority,
            as_converted: c.n,
            lp: c.lp.clone(),
            exact: pays[i].clone(),
            cents: 0,
            takes,
            converted,
            threshold: th,
        });
    }
    for c in &inp.commons {
        let n: i64 = c.holders.iter().map(|h| h.1).sum();
        let total = q(n) * &v;
        let takes = if total.is_positive() { Takes::Common } else { Takes::Nothing };
        for (h, sh) in &c.holders {
            lines.push(Line { holder_key: h.clone(), class_key: c.key.clone(), class_name: c.name.clone(), as_converted: *sh, exact: q(*sh) * &v, preference: Q::zero(), takes, cents: 0 });
        }
        classes.push(ClassOut { key: c.key.clone(), name: c.name.clone(), kind: "common", seniority: None, as_converted: n, lp: Q::zero(), exact: total, cents: 0, takes, converted: false, threshold: None });
    }
    let mut pool_totals: BTreeMap<String, (String, i64, Q)> = BTreeMap::new();
    for (i, o) in inp.options.iter().enumerate() {
        let takes = if opt_pays[i].is_positive() { Takes::Options } else { Takes::Nothing };
        // Merge lots of the same holder and pool into one line.
        if let Some(l) = lines.iter_mut().find(|l| l.holder_key == o.holder_key && l.class_key == o.class_key) {
            l.exact += &opt_pays[i];
            l.as_converted += o.n;
            if takes == Takes::Options {
                l.takes = Takes::Options;
            }
        } else {
            lines.push(Line { holder_key: o.holder_key.clone(), class_key: o.class_key.clone(), class_name: o.class_name.clone(), as_converted: o.n, exact: opt_pays[i].clone(), preference: Q::zero(), takes, cents: 0 });
        }
        let e2 = pool_totals.entry(o.class_key.clone()).or_insert((o.class_name.clone(), 0, Q::zero()));
        e2.1 += o.n;
        e2.2 += &opt_pays[i];
    }
    for (key, (name, n, total)) in pool_totals {
        let takes = if total.is_positive() { Takes::Options } else { Takes::Nothing };
        classes.push(ClassOut { key, name, kind: "option_pool", seniority: None, as_converted: n, lp: Q::zero(), exact: total, cents: 0, takes, converted: false, threshold: None });
    }

    // Common value per share step.
    let (lo, hi) = bracket.clone().unwrap_or((Q::zero(), Q::zero()));
    steps.push(Step::new(
        "common_value_per_share",
        "Common value per share",
        if bracket.is_some() { "v solves E(v) = net proceeds; E is linear between kinks, so v = κa + (E − E(κa)) × (κb − κa) ÷ (E(κb) − E(κa))" } else { "Net proceeds ≤ total preference, so common receives nothing (v = 0)" },
        if bracket.is_some() {
            format!("between kinks {} and {}: v = {}", human_price(&lo), human_price(&hi), human_price(&v))
        } else {
            format!("{} ≤ {} → v = $0", human_money(e), human_money(&l))
        },
        vec![Input::new("Net proceeds", fmt_money(e)), Input::new("Total preference", fmt_money(&l))],
        fmt_price(&v),
        Unit::Price,
    ));

    // Cents: per holder by largest remainder, then each holder's cents across its lines.
    let mut holder_exact: BTreeMap<String, Q> = BTreeMap::new();
    for l in &lines {
        *holder_exact.entry(l.holder_key.clone()).or_insert_with(Q::zero) += &l.exact;
    }
    let cents_total = e * q(100);
    let holder_cents: BTreeMap<String, i64> = if cents_total.is_integer() {
        let amounts: Vec<(String, Q)> = holder_exact.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        let target = cents_total.to_integer().to_i64().unwrap_or(0);
        let alloc = largest_remainder(&amounts, target);
        amounts.into_iter().map(|a| a.0).zip(alloc).collect()
    } else {
        holder_exact.iter().map(|(k, v)| (k.clone(), floor_i64(&round_half_up(&(v * q(100)), 0)))).collect()
    };
    for (h, cents) in &holder_cents {
        let idx: Vec<usize> = (0..lines.len()).filter(|i| &lines[*i].holder_key == h).collect();
        let amounts: Vec<(String, Q)> = idx.iter().map(|i| (lines[*i].class_key.clone(), lines[*i].exact.clone())).collect();
        let alloc = largest_remainder(&amounts, *cents);
        for (k, i) in idx.into_iter().enumerate() {
            lines[i].cents = alloc[k];
        }
    }
    for c in classes.iter_mut() {
        c.cents = lines.iter().filter(|l| l.class_key == c.key).map(|l| l.cents).sum();
    }
    for (h, ex) in &holder_exact {
        let ls: Vec<&Line> = lines.iter().filter(|l| &l.holder_key == h).collect();
        steps.push(Step::new(
            format!("holder_{h}_payout"),
            "Holder payout",
            "Σ over the holder's classes: class payout × holder shares ÷ class shares (options: n × max(0, v − strike))",
            ls.iter().map(|l| format!("{} {}", l.class_name, human_money(&l.exact))).collect::<Vec<_>>().join(" + "),
            ls.iter().map(|l| Input::new(l.class_name.clone(), fmt_money(&l.exact))).collect(),
            fmt_money(&(q(holder_cents.get(h).copied().unwrap_or(0)) / q(100))),
            Unit::Money,
        ));
        let _ = ex;
    }

    Ok(WOut { e: e.clone(), v, total_pref: l, lines, classes, holder_cents, steps })
}

/// Exact breakpoints (§6): preference-stack points, kink points, deduplicated, with E = 0 prepended.
pub fn breakpoints(inp: &WInput) -> Result<Vec<Breakpoint>, WaterfallError> {
    let mut pts: Vec<(Q, Q, String, Option<String>)> = Vec::new();
    let ranks: BTreeSet<i32> = inp.prefs.iter().map(|c| c.rank).collect();
    let mut acc = Q::zero();
    for r in ranks {
        let cs: Vec<&PrefClass> = inp.prefs.iter().filter(|c| c.rank == r).collect();
        let lr: Q = cs.iter().map(|c| c.lp.clone()).sum();
        if lr.is_zero() {
            continue;
        }
        acc += lr;
        let names: Vec<&str> = cs.iter().map(|c| c.name.as_str()).collect();
        for (i, c) in cs.iter().enumerate() {
            let label = if i == 0 { Some(format!("Rank {r} preference fully paid ({})", names.join(", "))) } else { None };
            pts.push((acc.clone(), Q::zero(), label.unwrap_or_default(), Some(c.key.clone())));
        }
    }
    for (k, label, key) in kinks(inp) {
        pts.push((total_at(inp, &k), k, label, key));
    }
    let mut merged: BTreeMap<Q, (Q, Vec<String>, Vec<String>)> = BTreeMap::new();
    merged.insert(Q::zero(), (Q::zero(), vec!["start".into()], vec![]));
    for (e, v, label, key) in pts {
        let ent = merged.entry(e).or_insert((v.clone(), vec![], vec![]));
        if v > ent.0 {
            ent.0 = v;
        }
        if !label.is_empty() && !ent.1.contains(&label) {
            ent.1.push(label);
        }
        if let Some(k) = key {
            if !ent.2.contains(&k) {
                ent.2.push(k);
            }
        }
    }
    let mut out = Vec::new();
    for (index, (e, (v, labels, class_keys))) in merged.into_iter().enumerate() {
        let w = waterfall(inp, &e)?;
        let mut payouts: BTreeMap<String, Q> = BTreeMap::new();
        for l in &w.lines {
            *payouts.entry(l.holder_key.clone()).or_insert_with(Q::zero) += &l.exact;
        }
        let per_class = w.classes.iter().map(|c| (c.key.clone(), c.exact.clone())).collect();
        out.push(Breakpoint { index, e, v, labels, class_keys, payouts, per_class });
    }
    Ok(out)
}

/// §5.5: as-converted shares of unconverted SAFEs at exit on the liquidity capitalization
/// `K_liq = (OS + G_participating) / (1 − Σ capped f)`. Uncapped SAFEs get 0 (cash-out only).
pub fn safe_exit_shares(os: i64, g_participating: i64, safes: &[(Q, Option<Q>)]) -> (Vec<i64>, Option<Q>) {
    let f: Vec<Option<Q>> = safes.iter().map(|(p, cap)| cap.as_ref().filter(|c| c.is_positive()).map(|c| p / c)).collect();
    let sum_f: Q = f.iter().flatten().cloned().sum();
    if sum_f >= Q::one() {
        return (vec![0; safes.len()], None);
    }
    let k = q(os + g_participating) / (Q::one() - sum_f);
    let n = f.iter().map(|fi| fi.as_ref().map(|x| floor_i64(&(x * &k))).unwrap_or(0)).collect();
    (n, Some(k))
}

/// Cents as a money string.
pub fn cents_str(c: i64) -> String {
    crate::num::fmt_scaled(&BigInt::from(c), 2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::num::frac;

    fn ex5() -> WInput {
        WInput {
            prefs: vec![
                PrefClass { key: "A".into(), name: "Series A".into(), kind: "preferred", rank: 1, seniority: Some(1), n: 2_000_000, lp: q(5_000_000), part: Part::None, holders: vec![("hA".into(), 2_000_000)] },
                PrefClass { key: "S".into(), name: "Seed".into(), kind: "preferred", rank: 2, seniority: Some(2), n: 1_000_000, lp: q(1_000_000), part: Part::Capped(q(3_000_000)), holders: vec![("hS".into(), 1_000_000)] },
            ],
            commons: vec![CommonClass { key: "C".into(), name: "Common".into(), holders: vec![("hC".into(), 6_000_000)] }],
            options: vec![
                OptionLot { class_key: "P".into(), class_name: "Pool".into(), holder_key: "hO1".into(), n: 500_000, strike: frac(1, 2) },
                OptionLot { class_key: "P".into(), class_name: "Pool".into(), holder_key: "hO2".into(), n: 500_000, strike: frac(3, 2) },
            ],
        }
    }

    fn payout(w: &WOut, h: &str) -> Q {
        w.lines.iter().filter(|l| l.holder_key == h).map(|l| l.exact.clone()).sum()
    }

    /// Fixtures `waterfall_mixed_01..07` (Example 5).
    #[test]
    fn waterfall_mixed() {
        let inp = ex5();
        let rows: [(i64, Q, [Q; 5]); 7] = [
            (3_000_000, q(0), [q(3_000_000), q(0), q(0), q(0), q(0)]),
            (5_500_000, q(0), [q(5_000_000), q(500_000), q(0), q(0), q(0)]),
            (10_000_000, frac(17, 30), [q(5_000_000), frac(4_700_000, 3), q(3_400_000), frac(100_000, 3), q(0)]),
            (13_250_000, q(1), [q(5_000_000), q(2_000_000), q(6_000_000), q(250_000), q(0)]),
            (24_500_000, frac(5, 2), [q(5_000_000), q(3_000_000), q(15_000_000), q(1_000_000), q(500_000)]),
            (26_750_000, frac(11, 4), [q(5_500_000), q(3_000_000), q(16_500_000), q(1_125_000), q(625_000)]),
            (50_000_000, frac(51, 10), [q(10_200_000), q(5_100_000), q(30_600_000), q(2_300_000), q(1_800_000)]),
        ];
        for (e, v, pays) in rows {
            let w = waterfall(&inp, &q(e)).unwrap();
            assert_eq!(w.v, v, "v at {e}");
            for (h, want) in ["hA", "hS", "hC", "hO1", "hO2"].iter().zip(pays.iter()) {
                assert_eq!(payout(&w, h), *want, "{h} at {e}");
            }
            let total: i64 = w.holder_cents.values().sum();
            assert_eq!(total, e * 100);
            let a = &w.classes[0];
            let s = &w.classes[1];
            match e {
                24_500_000 => {
                    assert!(!a.converted);
                    assert_eq!(s.takes, Takes::Capped);
                }
                26_750_000 => {
                    assert!(a.converted);
                    assert!(!s.converted);
                    assert_eq!(s.takes, Takes::Capped);
                }
                50_000_000 => assert!(a.converted && s.converted),
                _ => {}
            }
        }
        // Cents test at 10M.
        let w = waterfall(&inp, &q(10_000_000)).unwrap();
        let c = |h: &str| w.holder_cents[h];
        assert_eq!((c("hA"), c("hS"), c("hC"), c("hO1"), c("hO2")), (500_000_000, 156_666_667, 340_000_000, 3_333_333, 0));
        assert_eq!(cents_str(c("hS")), "1566666.67");
    }

    /// Fixture `breakpoints_mixed_01`.
    #[test]
    fn breakpoints_mixed_01() {
        let bps = breakpoints(&ex5()).unwrap();
        let es: Vec<Q> = bps.iter().map(|b| b.e.clone()).collect();
        let want = [0, 5_000_000, 6_000_000, 9_500_000, 17_000_000, 21_000_000, 24_500_000, 29_000_000];
        assert_eq!(es, want.iter().map(|x| q(*x)).collect::<Vec<_>>());
        assert_eq!(bps[1].labels, vec!["Rank 1 preference fully paid (Series A)".to_string()]);
        assert_eq!(bps[3].labels, vec!["Options at $0.50 enter the money".to_string()]);
        assert_eq!(bps[3].v, frac(1, 2));
        assert_eq!(bps[5].labels, vec!["Seed reaches participation cap".to_string()]);
        assert_eq!(bps[6].labels, vec!["Series A converts to common".to_string()]);
        assert_eq!(bps[7].labels, vec!["Seed converts to common".to_string()]);
        assert_eq!(bps[7].v, q(3));
        // Tail slopes above 29M: A 0.2, Seed 0.1, Common 0.6, each option tranche 0.05.
        let w1 = waterfall(&ex5(), &q(40_000_000)).unwrap();
        let w2 = waterfall(&ex5(), &q(50_000_000)).unwrap();
        let slope = |h: &str| (payout(&w2, h) - payout(&w1, h)) / q(10_000_000);
        assert_eq!((slope("hA"), slope("hS"), slope("hC"), slope("hO1"), slope("hO2")), (frac(1, 5), frac(1, 10), frac(3, 5), frac(1, 20), frac(1, 20)));
    }

    /// Fixtures `waterfall_safe_exit_01..03` (Example 6).
    #[test]
    fn waterfall_safe_exit() {
        let (n, k) = safe_exit_shares(9_000_000, 0, &[(q(1_000_000), Some(q(10_000_000)))]);
        assert_eq!((n[0], k), (1_000_000, Some(q(10_000_000))));
        let inp = WInput {
            prefs: vec![PrefClass { key: "safe:x".into(), name: "SAFE".into(), kind: "safe", rank: 1, seniority: None, n: n[0], lp: q(1_000_000), part: Part::None, holders: vec![("hX".into(), 1)] }],
            commons: vec![CommonClass { key: "C".into(), name: "Common".into(), holders: vec![("hC".into(), 9_000_000)] }],
            options: vec![],
        };
        for (e, v, safe, common, conv) in [(5_000_000, frac(4, 9), 1_000_000, 4_000_000, false), (10_000_000, q(1), 1_000_000, 9_000_000, false), (20_000_000, q(2), 2_000_000, 18_000_000, true)] {
            let w = waterfall(&inp, &q(e)).unwrap();
            assert_eq!(w.v, v);
            assert_eq!(payout(&w, "hX"), q(safe));
            assert_eq!(payout(&w, "hC"), q(common));
            assert_eq!(w.classes[0].converted, conv);
        }
        assert_eq!(fmt_price(&frac(4, 9)), "0.444444");
        let bps = breakpoints(&inp).unwrap();
        assert_eq!(bps.iter().map(|b| b.e.clone()).collect::<Vec<_>>(), vec![q(0), q(1_000_000), q(10_000_000)]);
    }

    // ---- §5.2 iterative reference definition (test-only oracle) ----
    fn distribute_fixed(inp: &WInput, e: &Q, conv: &BTreeSet<usize>) -> BTreeMap<String, Q> {
        let mut out: BTreeMap<String, Q> = BTreeMap::new();
        let mut rem = e.clone();
        let ranks: BTreeSet<i32> = inp.prefs.iter().map(|c| c.rank).collect();
        for r in ranks {
            let idx: Vec<usize> = (0..inp.prefs.len()).filter(|i| inp.prefs[*i].rank == r && !conv.contains(i)).collect();
            let lr: Q = idx.iter().map(|i| inp.prefs[*i].lp.clone()).sum();
            if idx.is_empty() || lr.is_zero() {
                continue;
            }
            let pay = if rem < lr { rem.clone() } else { lr.clone() };
            for i in &idx {
                out.insert(inp.prefs[*i].key.clone(), &pay * &inp.prefs[*i].lp / &lr);
            }
            rem -= pay;
        }
        let pool = |v: &Q| -> BTreeMap<String, Q> {
            let mut o = BTreeMap::new();
            for (i, c) in inp.prefs.iter().enumerate() {
                let nv = q(c.n) * v;
                let x = if conv.contains(&i) {
                    nv
                } else {
                    match &c.part {
                        Part::None => Q::zero(),
                        Part::Full => nv,
                        Part::Capped(cap) => {
                            let room = cap - &c.lp;
                            if nv < room { nv } else { room }
                        }
                    }
                };
                o.insert(c.key.clone(), x);
            }
            for c in &inp.commons {
                o.insert(c.key.clone(), q(c.holders.iter().map(|h| h.1).sum::<i64>()) * v);
            }
            for (i, op) in inp.options.iter().enumerate() {
                o.insert(format!("opt{i}"), option_pay(op, v));
            }
            o
        };
        let mut ks: BTreeSet<Q> = inp.options.iter().map(|o| o.strike.clone()).collect();
        for (i, c) in inp.prefs.iter().enumerate() {
            if let (Part::Capped(cap), false) = (&c.part, conv.contains(&i)) {
                ks.insert((cap - &c.lp) / q(c.n));
            }
        }
        let mut v = Q::zero();
        if rem.is_positive() {
            let mut lo = Q::zero();
            let sum = |m: &BTreeMap<String, Q>| m.values().cloned().sum::<Q>();
            let mut hit = false;
            for k in ks.iter().cloned().chain(std::iter::once(q(1_000_000_000))) {
                if sum(&pool(&k)) >= rem {
                    let (e0, e1) = (sum(&pool(&lo)), sum(&pool(&k)));
                    v = &lo + (&rem - &e0) * (&k - &lo) / (e1 - e0);
                    hit = true;
                    break;
                }
                lo = k;
            }
            assert!(hit);
        }
        for (k, x) in pool(&v) {
            *out.entry(k).or_insert_with(Q::zero) += x;
        }
        out
    }

    fn iterative(inp: &WInput, e: &Q) -> BTreeMap<String, Q> {
        let cands: Vec<usize> = (0..inp.prefs.len()).filter(|i| inp.prefs[*i].part != Part::Full).collect();
        let mut conv: BTreeSet<usize> = BTreeSet::new();
        for _ in 0..(4 * cands.len() + 4) {
            let base = distribute_fixed(inp, e, &conv);
            let get = |m: &BTreeMap<String, Q>, i: usize| m.get(&inp.prefs[i].key).cloned().unwrap_or_else(Q::zero);
            let mut changed = false;
            for &c in &cands {
                if conv.contains(&c) {
                    let mut alt_set = conv.clone();
                    alt_set.remove(&c);
                    if get(&distribute_fixed(inp, e, &alt_set), c) > get(&base, c) {
                        conv = alt_set;
                        changed = true;
                        break;
                    }
                }
            }
            if changed {
                continue;
            }
            let mut gains: Vec<(Q, String, usize)> = Vec::new();
            for &c in &cands {
                if !conv.contains(&c) {
                    let mut alt_set = conv.clone();
                    alt_set.insert(c);
                    if get(&distribute_fixed(inp, e, &alt_set), c) > get(&base, c) {
                        gains.push((&inp.prefs[c].lp / q(inp.prefs[c].n), inp.prefs[c].key.clone(), c));
                    }
                }
            }
            if gains.is_empty() {
                return base;
            }
            gains.sort();
            conv.insert(gains[0].2);
        }
        panic!("waterfall_not_converged");
    }

    /// Property `prop_waterfall_closed_vs_iterative`.
    #[test]
    fn prop_waterfall_closed_vs_iterative() {
        let mut seed: u64 = 7;
        let mut next = |m: u64| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) % m
        };
        let mut tables = vec![ex5()];
        for _ in 0..12 {
            let n_cls = 1 + next(4) as usize;
            let prefs = (0..n_cls)
                .map(|i| {
                    let n = 500_000 * (1 + next(6) as i64);
                    let oip = frac(1 + next(12) as i64, 4);
                    let lp = q(n) * &oip * frac(1 + next(2) as i64, 1);
                    let part = match next(3) {
                        0 => Part::None,
                        1 => Part::Full,
                        _ => Part::Capped(q(n) * &oip * q(3)),
                    };
                    PrefClass { key: format!("P{i}"), name: format!("P{i}"), kind: "preferred", rank: 1 + next(3) as i32, seniority: None, n, lp, part, holders: vec![(format!("h{i}"), n)] }
                })
                .collect();
            let options = (0..next(4) as usize).map(|i| OptionLot { class_key: "pool".into(), class_name: "pool".into(), holder_key: format!("o{i}"), n: 100_000 * (1 + next(5) as i64), strike: frac(1 + next(20) as i64, 4) }).collect();
            tables.push(WInput { prefs, commons: vec![CommonClass { key: "C".into(), name: "C".into(), holders: vec![("hc".into(), 1_000_000 * (1 + next(8) as i64))] }], options });
        }
        let mut checked = 0;
        for t in &tables {
            for _ in 0..25 {
                let e = q(next(80_000_000) as i64);
                let w = waterfall(t, &e).unwrap();
                let it = iterative(t, &e);
                for c in &w.classes {
                    if c.kind == "option_pool" {
                        continue;
                    }
                    assert_eq!(c.exact, it.get(&c.key).cloned().unwrap_or_else(Q::zero), "class {} at {}", c.key, e);
                }
                for (i, o) in t.options.iter().enumerate() {
                    assert_eq!(option_pay(o, &w.v), it[&format!("opt{i}")]);
                }
                checked += 1;
            }
        }
        assert!(checked >= 300);
    }
}
