//! Priced round with post-money SAFE conversion and option-pool top-up (domain-math §3).

use std::collections::{BTreeMap, BTreeSet};

use num_traits::{One, Signed, Zero};

use crate::captable::Group;
use crate::explain::{Input, Source, Step, Unit};
use crate::ledger::Id;
use crate::num::{
    ceil, floor_i64, fmt_money, fmt_price, fmt_ratio, fmt_short, human_money, human_price, human_shares, q, ratio,
    round_half_up, big_to_i64, Q, PRICE_SCALE,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoolMode {
    Pre,
    Post,
    None,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Sizing {
    /// Post-round unallocated pool fraction `t`.
    Target(Q),
    /// Exact top-up shares `T_fix`.
    Exact(i64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Term {
    Cap,
    Discount,
    RoundPrice,
}

impl Term {
    pub fn as_str(self) -> &'static str {
        match self {
            Term::Cap => "cap",
            Term::Discount => "discount",
            Term::RoundPrice => "round_price",
        }
    }
}

/// A holder line of the base cap table (FD shares: as-converted + options outstanding).
#[derive(Debug, Clone)]
pub struct BaseRow {
    pub key: String,
    pub label: String,
    pub group: Group,
    pub stakeholder: Option<Id>,
    pub shares: i64,
}

/// An unallocated pool of the base cap table.
#[derive(Debug, Clone)]
pub struct PoolIn {
    pub key: String,
    pub label: String,
    pub available: i64,
}

#[derive(Debug, Clone)]
pub struct SafeIn {
    pub key: String,
    pub label: String,
    pub holder_key: String,
    pub holder_label: String,
    pub holder_group: Group,
    pub holder_id: Option<Id>,
    pub principal: Q,
    pub cap: Option<Q>,
    pub discount: Option<Q>,
}

#[derive(Debug, Clone)]
pub struct InvestorIn {
    pub row_id: String,
    pub label: String,
    pub holder_key: String,
    pub holder_group: Group,
    pub holder_id: Option<Id>,
    pub amount: Q,
}

#[derive(Debug, Clone)]
pub struct RoundIn {
    pub os: i64,
    pub options: i64,
    pub holders: Vec<BaseRow>,
    pub pools: Vec<PoolIn>,
    /// Key of the pool that receives the top-up (defaults to the first pool, or `pool:new`).
    pub topup_pool: Option<String>,
    pub pre_money: Q,
    pub investors: Vec<InvestorIn>,
    pub safes: Vec<SafeIn>,
    pub mode: PoolMode,
    pub sizing: Sizing,
}

#[derive(Debug, Clone)]
pub struct SafeOut {
    pub key: String,
    pub label: String,
    pub holder_id: Option<Id>,
    pub principal: Q,
    pub cap_price: Option<Q>,
    pub discount_price: Option<Q>,
    pub price: Q,
    pub term: Term,
    pub shares: i64,
}

#[derive(Debug, Clone)]
pub struct InvestorOut {
    pub row_id: String,
    pub label: String,
    pub holder_id: Option<Id>,
    pub amount: Q,
    pub shares: i64,
}

#[derive(Debug, Clone)]
pub struct RowOut {
    pub key: String,
    pub label: String,
    pub group: Group,
    pub stakeholder: Option<Id>,
    pub is_new: bool,
    pub before: i64,
    pub before_pct: Q,
    pub new_shares: i64,
    pub after: i64,
    pub after_pct: Q,
    pub delta: Q,
}

#[derive(Debug, Clone)]
pub struct GroupOut {
    pub group: Group,
    pub before_pct: Q,
    pub after_pct: Q,
    pub delta: Q,
}

#[derive(Debug, Clone)]
pub struct Iteration {
    pub discount_set: Vec<String>,
    pub pps: Q,
    pub k: Q,
}

#[derive(Debug, Clone)]
pub struct RoundOut {
    pub c0: i64,
    pub p0: i64,
    pub pps: Q,
    pub pps_exact: Q,
    pub k: Q,
    pub pre_money: Q,
    pub post_money: Q,
    pub raise: Q,
    pub fd_pre: i64,
    pub fd_post: i64,
    pub topup: i64,
    pub post_pool_pct: Q,
    pub investors: Vec<InvestorOut>,
    pub safes: Vec<SafeOut>,
    pub rows: Vec<RowOut>,
    pub groups: Vec<GroupOut>,
    pub iterations: Vec<Iteration>,
    pub trace: Vec<Step>,
}

/// `422 engine_infeasible` detail.
#[derive(Debug, Clone, PartialEq)]
pub struct RoundError {
    pub code: &'static str,
    pub pointer: String,
    pub message: String,
}

fn infeasible(code: &'static str, pointer: &str, message: &str) -> RoundError {
    RoundError { code, pointer: pointer.into(), message: message.into() }
}

struct Solve {
    u: Q,
    t_exact: Option<Q>,
}

#[allow(clippy::too_many_arguments)]
fn solve_u(c0: &Q, p0: &Q, v_pre: &Q, v_post: &Q, fc: &Q, a: &Q, mode: PoolMode, sizing: &Sizing) -> Result<Solve, RoundError> {
    let one_fc = Q::one() - fc;
    if !one_fc.is_positive() {
        return Err(infeasible("safe_ownership_infeasible", "/safes", "The SAFEs converting at their caps would own 100% or more of the company. Exclude a SAFE or check the caps."));
    }
    let a_term = a / &one_fc;
    let none_den = v_pre - &a_term;
    let none = || -> Result<Q, RoundError> {
        if !none_den.is_positive() {
            return Err(infeasible("safe_ownership_infeasible", "/preMoney", "The pre-money valuation is too low for the converting SAFEs. Raise the pre-money or exclude a SAFE."));
        }
        Ok((c0 / &one_fc) / &none_den)
    };
    let s = match (mode, sizing) {
        (PoolMode::Pre, Sizing::Target(t)) => {
            if (t * v_post) >= *v_pre {
                return Err(infeasible("pool_target_infeasible", "/pool/targetAvailable", "The pool target is too large for this pre-money valuation. Lower the target or raise the pre-money."));
            }
            let den = v_pre - t * v_post - &a_term;
            if !den.is_positive() {
                return Err(infeasible("pool_target_infeasible", "/pool/targetAvailable", "The pool target and SAFE conversions don't fit in this pre-money valuation. Lower the target or raise the pre-money."));
            }
            let u = (c0 / &one_fc - p0) / den;
            let t_ex = t * v_post * &u - p0;
            if t_ex.is_negative() {
                Solve { u: none()?, t_exact: Some(Q::zero()) }
            } else {
                Solve { u, t_exact: Some(t_ex) }
            }
        }
        (PoolMode::Pre, Sizing::Exact(tf)) => {
            if !none_den.is_positive() {
                return Err(infeasible("safe_ownership_infeasible", "/preMoney", "The pre-money valuation is too low for the converting SAFEs. Raise the pre-money or exclude a SAFE."));
            }
            Solve { u: (c0 / &one_fc + q(*tf)) / &none_den, t_exact: Some(q(*tf)) }
        }
        _ => Solve { u: none()?, t_exact: None },
    };
    if !s.u.is_positive() {
        return Err(infeasible("out_of_range", "", "The base cap table has no shares to price. Record share issuances first."));
    }
    Ok(s)
}

fn pct_step(id: String, label: String, num_label: &str, num: i64, den_label: &str, den: i64, den_ref: &str) -> Step {
    let v = ratio(&q(num), &q(den));
    Step::new(
        id,
        label,
        format!("{num_label} ÷ {den_label}"),
        format!("{} ÷ {} = {}", human_shares(num), human_shares(den), fmt_ratio(&v)),
        vec![Input::new(num_label, num.to_string()), Input::step(den_label, den.to_string(), den_ref)],
        fmt_ratio(&v),
        Unit::Ratio,
    )
}

/// Solves the round exactly, integerizes in the normative order (§3.4) and builds rows and trace.
pub fn model_round(inp: &RoundIn) -> Result<RoundOut, RoundError> {
    let pool_available: i64 = inp.pools.iter().map(|p| p.available).sum();
    let c0_i = inp.os + inp.options + pool_available;
    let c0 = q(c0_i);
    let p0 = q(pool_available);
    let v_pre = inp.pre_money.clone();
    if !v_pre.is_positive() {
        return Err(infeasible("out_of_range", "/preMoney", "Enter a pre-money valuation greater than 0."));
    }
    let raise: Q = inp.investors.iter().map(|i| i.amount.clone()).sum();
    let v_post = &v_pre + &raise;
    if let Sizing::Target(t) = &inp.sizing {
        if t.is_negative() || *t >= Q::one() {
            return Err(infeasible("pool_target_infeasible", "/pool/targetAvailable", "The pool target must be below 100%."));
        }
    }
    let mut trace = Vec::new();
    trace.push(Step::new("base_os", "Outstanding shares (as-converted)", "O = Σ issued shares, preferred as-converted", human_shares(inp.os), vec![], inp.os.to_string(), Unit::Shares));
    trace.push(Step::new("base_options", "Options outstanding", "G = granted − exercised − cancelled", human_shares(inp.options), vec![], inp.options.to_string(), Unit::Shares));
    trace.push(Step::new("base_pool", "Unallocated pool", "P₀ = authorized pool − granted + returned", human_shares(pool_available), vec![], pool_available.to_string(), Unit::Shares));
    trace.push(Step::new(
        "c0",
        "Base fully diluted shares",
        "C₀ = O + G + P₀",
        format!("{} + {} + {} = {}", human_shares(inp.os), human_shares(inp.options), human_shares(pool_available), human_shares(c0_i)),
        vec![Input::step("O", inp.os.to_string(), "base_os"), Input::step("G", inp.options.to_string(), "base_options"), Input::step("P₀", pool_available.to_string(), "base_pool")],
        c0_i.to_string(),
        Unit::Shares,
    ));

    // Phase A: discount-set iteration.
    let has_cap = |s: &SafeIn| s.cap.as_ref().map(|c| c.is_positive()).unwrap_or(false);
    let mut d: BTreeSet<String> = inp.safes.iter().filter(|s| !has_cap(s)).map(|s| s.key.clone()).collect();
    let max_iter = 2 * inp.safes.len() + 2;
    let mut iterations = Vec::new();
    let mut solved: Option<(Q, Option<Q>, Q)> = None;
    for n in 0..max_iter {
        let mut fc = Q::zero();
        let mut a = Q::zero();
        for s in &inp.safes {
            if d.contains(&s.key) {
                let disc = s.discount.clone().unwrap_or_else(Q::zero);
                a += &s.principal / (Q::one() - disc);
            } else if let Some(cap) = &s.cap {
                fc += &s.principal / cap;
            }
        }
        let sol = solve_u(&c0, &p0, &v_pre, &v_post, &fc, &a, inp.mode, &inp.sizing)?;
        let p = Q::one() / &sol.u;
        let k = (&c0 + &a * &sol.u) / (Q::one() - &fc);
        let mut new_d = BTreeSet::new();
        let mut cmp_text = Vec::new();
        for s in &inp.safes {
            let cap_p = s.cap.as_ref().filter(|c| c.is_positive()).map(|c| c / &k);
            let disc_p = s.discount.as_ref().map(|dd| &p * (Q::one() - dd));
            let to_disc = match (&cap_p, &disc_p) {
                (None, _) => true,
                (Some(_), None) => false,
                (Some(cp), Some(dp)) => dp < cp,
            };
            if to_disc {
                new_d.insert(s.key.clone());
            }
            cmp_text.push(format!(
                "{}: cap price {} vs discount price {} → {}",
                s.label,
                cap_p.as_ref().map(human_price).unwrap_or_else(|| "—".into()),
                disc_p.as_ref().map(human_price).unwrap_or_else(|| "—".into()),
                if to_disc { if s.discount.is_some() { "discount" } else { "round price" } } else { "cap" }
            ));
        }
        trace.push(Step::new(
            format!("safe_iter_{n}"),
            format!("SAFE conversion, iteration {}", n + 1),
            "Fc = Σ cap SAFEs Iᵢ/capᵢ; A = Σ discount SAFEs Iᵢ/(1−dᵢ); u = 1/PPS solves the round; K = (C₀ + A·u)/(1 − Fc)",
            if cmp_text.is_empty() { format!("no SAFEs; PPS = {}", human_price(&p)) } else { cmp_text.join("; ") },
            vec![Input::new("Fc", fmt_ratio(&fc)), Input::new("A", fmt_short(&a, 6)), Input::new("u", fmt_short(&sol.u, 10)), Input::new("K", fmt_short(&k, 6))],
            fmt_price(&p),
            Unit::Price,
        ));
        iterations.push(Iteration { discount_set: d.iter().cloned().collect(), pps: p.clone(), k: k.clone() });
        if new_d == d {
            solved = Some((sol.u, sol.t_exact, k));
            break;
        }
        d = new_d;
    }
    let Some((u, t_exact, k)) = solved else {
        return Err(infeasible("safe_conversion_unstable", "/safes", "The SAFE conversion terms don't settle on a single price. Exclude a SAFE or adjust its terms."));
    };
    let p_exact = Q::one() / &u;
    trace.push(Step::new(
        "k_capitalization",
        "Company capitalization (post-money SAFE)",
        "K = C₀ + Σ Sᵢ (includes the existing pool and the SAFE shares; excludes the top-up and new money)",
        format!("K = {}", fmt_short(&k, 6)),
        vec![Input::step("C₀", c0_i.to_string(), "c0")],
        fmt_short(&k, 6),
        Unit::Shares,
    ));

    // Phase B: integerize.
    let mut safes_out = Vec::new();
    for s in &inp.safes {
        let cap_p = s.cap.as_ref().filter(|c| c.is_positive()).map(|c| c / &k);
        let disc_p = s.discount.as_ref().map(|dd| &p_exact * (Q::one() - dd));
        let (price, term) = if d.contains(&s.key) {
            let disc = s.discount.clone().unwrap_or_else(Q::zero);
            (&p_exact * (Q::one() - disc), if s.discount.is_some() { Term::Discount } else { Term::RoundPrice })
        } else {
            (cap_p.clone().unwrap_or_else(|| p_exact.clone()), Term::Cap)
        };
        let shares = floor_i64(&(&s.principal / &price));
        trace.push(Step::new(
            format!("safe_{}_price", s.key),
            format!("{} conversion price", s.label),
            "qᵢ = min(capᵢ ÷ K, PPS × (1 − dᵢ)); a tie uses the cap",
            format!(
                "cap price {} vs discount price {} → {} ({})",
                cap_p.as_ref().map(human_price).unwrap_or_else(|| "—".into()),
                disc_p.as_ref().map(human_price).unwrap_or_else(|| "—".into()),
                human_price(&price),
                term.as_str()
            ),
            vec![Input::step("K", fmt_short(&k, 6), "k_capitalization")],
            fmt_price(&price),
            Unit::Price,
        ));
        trace.push(Step::new(
            format!("safe_{}_shares", s.key),
            format!("{} conversion shares", s.label),
            "Sᵢ = floor(Iᵢ ÷ qᵢ), computed from the exact price",
            format!("floor({} ÷ {}) = {}", human_money(&s.principal), human_price(&price), human_shares(shares)),
            vec![Input::new("Principal", fmt_money(&s.principal)), Input::step("Conversion price", fmt_price(&price), format!("safe_{}_price", s.key))],
            shares.to_string(),
            Unit::Shares,
        ));
        safes_out.push(SafeOut {
            key: s.key.clone(),
            label: s.label.clone(),
            holder_id: s.holder_id,
            principal: s.principal.clone(),
            cap_price: cap_p,
            discount_price: disc_p,
            price,
            term,
            shares,
        });
    }
    let sum_s: i64 = safes_out.iter().map(|s| s.shares).sum();
    let mut topup: i64 = match (inp.mode, &inp.sizing) {
        (PoolMode::Pre, Sizing::Exact(tf)) => *tf,
        (PoolMode::Pre, Sizing::Target(_)) => t_exact.as_ref().map(|t| big_to_i64(&ceil(t)).max(0)).unwrap_or(0),
        _ => 0,
    };
    let fd_pre = c0_i + sum_s + if inp.mode == PoolMode::Pre { topup } else { 0 };
    let pps = round_half_up(&(&v_pre / q(fd_pre)), PRICE_SCALE);
    if !pps.is_positive() {
        return Err(infeasible("out_of_range", "/preMoney", "The price per share rounds to zero. Raise the pre-money valuation."));
    }
    let investors_out: Vec<InvestorOut> = inp
        .investors
        .iter()
        .map(|i| InvestorOut { row_id: i.row_id.clone(), label: i.label.clone(), holder_id: i.holder_id, amount: i.amount.clone(), shares: floor_i64(&(&i.amount / &pps)) })
        .collect();
    let sum_new: i64 = investors_out.iter().map(|i| i.shares).sum();
    match (inp.mode, &inp.sizing) {
        (PoolMode::Post, Sizing::Target(t)) => {
            let tx = (t * q(fd_pre + sum_new) - &p0) / (Q::one() - t);
            topup = big_to_i64(&ceil(&tx)).max(0);
        }
        (PoolMode::Post, Sizing::Exact(tf)) => topup = *tf,
        _ => {}
    }
    let fd_post = fd_pre + sum_new + if inp.mode == PoolMode::Post { topup } else { 0 };
    let post_pool_pct = ratio(&q(pool_available + topup), &q(fd_post));

    trace.push(Step::new(
        "pool_topup",
        "Option pool top-up",
        match (inp.mode, &inp.sizing) {
            (PoolMode::Pre, Sizing::Target(_)) => "T = ceil(t × V_post × u − P₀), never negative (pre-money shuffle)",
            (PoolMode::Post, Sizing::Target(_)) => "T = ceil((t × (F_pre + Σ new) − P₀) ÷ (1 − t)), never negative (post-money)",
            (_, Sizing::Exact(_)) if inp.mode != PoolMode::None => "T = exact top-up shares",
            _ => "No pool top-up",
        },
        format!("T = {}", human_shares(topup)),
        match &inp.sizing {
            Sizing::Target(t) => vec![Input::src("t", fmt_short(t, 10), Source::scenario_input("/pool/targetAvailable", "Pool target")), Input::step("P₀", pool_available.to_string(), "base_pool")],
            Sizing::Exact(tf) => vec![Input::src("T", tf.to_string(), Source::scenario_input("/pool/exactShares", "Exact top-up shares"))],
        },
        topup.to_string(),
        Unit::Shares,
    ));
    trace.push(Step::new(
        "fd_pre",
        "Pre-money fully diluted shares",
        if inp.mode == PoolMode::Pre { "F_pre = C₀ + Σ Sᵢ + T" } else { "F_pre = C₀ + Σ Sᵢ" },
        format!("{} + {}{} = {}", human_shares(c0_i), human_shares(sum_s), if inp.mode == PoolMode::Pre { format!(" + {}", human_shares(topup)) } else { String::new() }, human_shares(fd_pre)),
        vec![Input::step("C₀", c0_i.to_string(), "c0"), Input::new("Σ Sᵢ", sum_s.to_string()), Input::step("T", topup.to_string(), "pool_topup")],
        fd_pre.to_string(),
        Unit::Shares,
    ));
    trace.push(Step::new(
        "pps",
        "Price per share",
        "PPS = pre-money ÷ pre-money FD shares",
        format!("{} ÷ {} = {}", human_money(&v_pre), human_shares(fd_pre), human_price(&pps)),
        vec![
            Input::src("Pre-money", fmt_money(&v_pre), Source::scenario_input("/preMoney", "Pre-money valuation")),
            Input::step("Pre-money FD shares", fd_pre.to_string(), "fd_pre"),
        ],
        fmt_price(&pps),
        Unit::Price,
    ));
    for (idx, i) in investors_out.iter().enumerate() {
        trace.push(Step::new(
            format!("new_shares_{}", i.row_id),
            format!("{} new shares", i.label),
            "new_j = floor(A_j ÷ PPS)",
            format!("floor({} ÷ {}) = {}", human_money(&i.amount), human_price(&pps), human_shares(i.shares)),
            vec![
                Input::src("Amount", fmt_money(&i.amount), Source::scenario_input(&format!("/investors/{idx}/amount"), "Investment amount")),
                Input::step("PPS", fmt_price(&pps), "pps"),
            ],
            i.shares.to_string(),
            Unit::Shares,
        ));
    }
    trace.push(Step::new(
        "fd_post",
        "Post-money fully diluted shares",
        if inp.mode == PoolMode::Post { "F_post = F_pre + Σ new + T" } else { "F_post = F_pre + Σ new" },
        format!("{} + {}{} = {}", human_shares(fd_pre), human_shares(sum_new), if inp.mode == PoolMode::Post { format!(" + {}", human_shares(topup)) } else { String::new() }, human_shares(fd_post)),
        vec![Input::step("F_pre", fd_pre.to_string(), "fd_pre"), Input::new("Σ new", sum_new.to_string())],
        fd_post.to_string(),
        Unit::Shares,
    ));
    trace.push(pct_step("post_pool_pct".into(), "Post-money unallocated pool".into(), "P₀ + T", pool_available + topup, "F_post", fd_post, "fd_post"));

    // Rows.
    let mut rows: Vec<RowOut> = Vec::new();
    let mut index: BTreeMap<String, usize> = BTreeMap::new();
    for h in &inp.holders {
        index.insert(h.key.clone(), rows.len());
        rows.push(RowOut {
            key: h.key.clone(),
            label: h.label.clone(),
            group: h.group,
            stakeholder: h.stakeholder,
            is_new: false,
            before: h.shares,
            before_pct: Q::zero(),
            new_shares: 0,
            after: 0,
            after_pct: Q::zero(),
            delta: Q::zero(),
        });
    }
    let mut add = |key: &str, label: &str, group: Group, sid: Option<Id>, n: i64, rows: &mut Vec<RowOut>| {
        let i = *index.entry(key.to_string()).or_insert_with(|| {
            rows.push(RowOut {
                key: key.to_string(),
                label: label.to_string(),
                group,
                stakeholder: sid,
                is_new: true,
                before: 0,
                before_pct: Q::zero(),
                new_shares: 0,
                after: 0,
                after_pct: Q::zero(),
                delta: Q::zero(),
            });
            rows.len() - 1
        });
        rows[i].new_shares += n;
    };
    for (s, out) in inp.safes.iter().zip(&safes_out) {
        add(&s.holder_key, &s.holder_label, s.holder_group, s.holder_id, out.shares, &mut rows);
    }
    for (i, out) in inp.investors.iter().zip(&investors_out) {
        add(&i.holder_key, &i.label, i.holder_group, i.holder_id, out.shares, &mut rows);
    }
    let topup_key = inp.topup_pool.clone().or_else(|| inp.pools.first().map(|p| p.key.clone())).unwrap_or_else(|| "pool:new".into());
    for p in &inp.pools {
        rows.push(RowOut {
            key: p.key.clone(),
            label: p.label.clone(),
            group: Group::PoolAvailable,
            stakeholder: None,
            is_new: false,
            before: p.available,
            before_pct: Q::zero(),
            new_shares: if p.key == topup_key { topup } else { 0 },
            after: 0,
            after_pct: Q::zero(),
            delta: Q::zero(),
        });
    }
    if topup > 0 && !inp.pools.iter().any(|p| p.key == topup_key) {
        rows.push(RowOut {
            key: topup_key.clone(),
            label: "Option pool".into(),
            group: Group::PoolAvailable,
            stakeholder: None,
            is_new: true,
            before: 0,
            before_pct: Q::zero(),
            new_shares: topup,
            after: 0,
            after_pct: Q::zero(),
            delta: Q::zero(),
        });
    }
    for r in rows.iter_mut() {
        r.after = r.before + r.new_shares;
        r.before_pct = ratio(&q(r.before), &c0);
        r.after_pct = ratio(&q(r.after), &q(fd_post));
        r.delta = &r.after_pct - &r.before_pct;
    }
    for r in &rows {
        if r.group == Group::PoolAvailable {
            continue;
        }
        let sid = r.stakeholder.map(|s| s.to_string()).unwrap_or_else(|| r.key.clone());
        trace.push(pct_step(format!("holder_{sid}_after_pct"), format!("{} after the round", r.label), "shares after", r.after, "F_post", fd_post, "fd_post"));
    }
    let mut gsum: BTreeMap<Group, (i64, i64)> = BTreeMap::new();
    for r in &rows {
        let e = gsum.entry(r.group).or_default();
        e.0 += r.before;
        e.1 += r.after;
    }
    let groups = gsum
        .into_iter()
        .map(|(g, (b, a))| {
            let bp = ratio(&q(b), &c0);
            let ap = ratio(&q(a), &q(fd_post));
            GroupOut { group: g, delta: &ap - &bp, before_pct: bp, after_pct: ap }
        })
        .collect();

    Ok(RoundOut {
        c0: c0_i,
        p0: pool_available,
        pps,
        pps_exact: p_exact,
        k,
        pre_money: v_pre,
        post_money: v_post,
        raise,
        fd_pre,
        fd_post,
        topup,
        post_pool_pct,
        investors: investors_out,
        safes: safes_out,
        rows,
        groups,
        iterations,
        trace,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::num::{fmt_price, fmt_ratio, frac};

    fn safe(key: &str, inv: i64, cap: Option<i64>, disc: Option<Q>) -> SafeIn {
        SafeIn {
            key: key.into(),
            label: key.into(),
            holder_key: key.into(),
            holder_label: key.into(),
            holder_group: Group::Investors,
            holder_id: None,
            principal: q(inv),
            cap: cap.map(q),
            discount: disc,
        }
    }
    fn inv(key: &str, amt: i64) -> InvestorIn {
        InvestorIn { row_id: key.into(), label: key.into(), holder_key: key.into(), holder_group: Group::Investors, holder_id: None, amount: q(amt) }
    }
    fn base(safes: Vec<SafeIn>, investors: Vec<InvestorIn>, v_pre: i64, mode: PoolMode, sizing: Sizing) -> RoundIn {
        RoundIn {
            os: 7_000_000,
            options: 500_000,
            holders: vec![
                BaseRow { key: "Founders".into(), label: "Founders".into(), group: Group::Founders, stakeholder: None, shares: 7_000_000 },
                BaseRow { key: "Options".into(), label: "Options".into(), group: Group::EmployeesAdvisors, stakeholder: None, shares: 500_000 },
            ],
            pools: vec![PoolIn { key: "pool".into(), label: "Pool".into(), available: 500_000 }],
            topup_pool: None,
            pre_money: q(v_pre),
            investors,
            safes,
            mode,
            sizing,
        }
    }
    fn row<'a>(r: &'a RoundOut, k: &str) -> &'a RowOut {
        r.rows.iter().find(|x| x.key == k).unwrap()
    }

    /// Fixture `round_pre_caps_01` (Example 2).
    #[test]
    fn round_pre_caps_01() {
        let r = model_round(&base(
            vec![safe("SAFE A", 1_000_000, Some(8_000_000), None), safe("SAFE B", 750_000, Some(10_000_000), Some(frac(1, 5)))],
            vec![inv("Lead", 6_000_000), inv("Second", 2_000_000)],
            22_000_000,
            PoolMode::Pre,
            Sizing::Target(frac(1, 10)),
        ))
        .unwrap();
        assert_eq!(r.iterations.len(), 1);
        assert_eq!(r.pps_exact, q(2));
        assert_eq!(r.k, q(10_000_000));
        assert_eq!(r.safes[0].shares, 1_250_000);
        assert_eq!(r.safes[1].shares, 750_000);
        assert_eq!(r.safes[1].term, Term::Cap);
        assert_eq!(fmt_price(r.safes[1].cap_price.as_ref().unwrap()), "1.000000");
        assert_eq!(fmt_price(r.safes[1].discount_price.as_ref().unwrap()), "1.600000");
        assert_eq!(r.topup, 1_000_000);
        assert_eq!(r.fd_pre, 11_000_000);
        assert_eq!(fmt_price(&r.pps), "2.000000");
        assert_eq!(r.investors[0].shares, 3_000_000);
        assert_eq!(r.investors[1].shares, 1_000_000);
        assert_eq!(r.fd_post, 15_000_000);
        assert_eq!(fmt_ratio(&r.post_pool_pct), "0.1000000000");
        assert_eq!(fmt_ratio(&row(&r, "Founders").after_pct), "0.4666666667");
        assert_eq!(fmt_ratio(&row(&r, "Founders").before_pct), "0.8750000000");
        assert_eq!(fmt_ratio(&row(&r, "Founders").delta), "-0.4083333333");
        assert_eq!(fmt_ratio(&row(&r, "Options").after_pct), "0.0333333333");
        assert_eq!(fmt_ratio(&row(&r, "pool").after_pct), "0.1000000000");
        assert_eq!(fmt_ratio(&row(&r, "SAFE A").after_pct), "0.0833333333");
        assert_eq!(fmt_ratio(&row(&r, "SAFE B").after_pct), "0.0500000000");
        assert_eq!(fmt_ratio(&row(&r, "Lead").after_pct), "0.2000000000");
        assert_eq!(fmt_ratio(&row(&r, "Second").after_pct), "0.0666666667");
        let total: i64 = r.rows.iter().map(|x| x.after).sum();
        assert_eq!(total, r.fd_post);
        let ids: Vec<&str> = r.trace.iter().map(|s| s.id.as_str()).collect();
        for want in ["base_os", "base_options", "base_pool", "c0", "safe_iter_0", "k_capitalization", "safe_SAFE A_price", "safe_SAFE A_shares", "pool_topup", "fd_pre", "pps", "new_shares_Lead", "fd_post", "post_pool_pct"] {
            assert!(ids.contains(&want), "missing step {want}");
        }
    }

    /// Fixture `round_pre_discount_iter_01` (Example 3).
    #[test]
    fn round_pre_discount_iter_01() {
        let r = model_round(&base(
            vec![safe("SAFE A", 2_000_000, Some(10_000_000), None), safe("SAFE B", 800_000, Some(20_000_000), Some(frac(1, 5)))],
            vec![inv("Lead", 4_500_000)],
            23_000_000,
            PoolMode::Pre,
            Sizing::Target(frac(1, 10)),
        ))
        .unwrap();
        assert_eq!(r.iterations.len(), 2);
        assert!(r.iterations[0].discount_set.is_empty());
        assert_eq!(r.iterations[0].pps, frac(513, 254));
        assert_eq!(r.iterations[0].k, frac(8_000_000 * 100, 76));
        assert_eq!(r.iterations[1].discount_set, vec!["SAFE B".to_string()]);
        assert_eq!(r.pps_exact, q(2));
        assert_eq!(r.k, q(10_625_000));
        assert_eq!(fmt_price(r.safes[1].cap_price.as_ref().unwrap()), "1.882353");
        assert_eq!(r.safes[0].price, frac(16, 17));
        assert_eq!(fmt_price(&r.safes[0].price), "0.941176");
        assert_eq!(r.safes[0].shares, 2_125_000);
        assert_eq!(fmt_price(&r.safes[1].price), "1.600000");
        assert_eq!(r.safes[1].term, Term::Discount);
        assert_eq!(r.safes[1].shares, 500_000);
        assert_eq!(r.topup, 875_000);
        assert_eq!(r.fd_pre, 11_500_000);
        assert_eq!(fmt_price(&r.pps), "2.000000");
        assert_eq!(r.investors[0].shares, 2_250_000);
        assert_eq!(r.fd_post, 13_750_000);
        assert_eq!(fmt_ratio(&r.post_pool_pct), "0.1000000000");
        assert_eq!(fmt_ratio(&row(&r, "Founders").after_pct), "0.5090909091");
        assert_eq!(fmt_ratio(&row(&r, "SAFE A").after_pct), "0.1545454545");
        assert_eq!(fmt_ratio(&row(&r, "SAFE B").after_pct), "0.0363636364");
        assert_eq!(fmt_ratio(&row(&r, "Lead").after_pct), "0.1636363636");
        assert_eq!(fmt_ratio(&row(&r, "Options").after_pct), "0.0363636364");
        assert_eq!(fmt_ratio(&row(&r, "pool").after_pct), "0.1000000000");
    }

    /// Fixture `round_decimal_trap_01`.
    #[test]
    fn round_decimal_trap_01() {
        let mut inp = base(vec![safe("S", 250_000, Some(4_000_000), None)], vec![], 10_000_000, PoolMode::None, Sizing::Target(Q::zero()));
        inp.os = 3_450_000;
        inp.options = 0;
        inp.holders = vec![BaseRow { key: "F".into(), label: "F".into(), group: Group::Founders, stakeholder: None, shares: 3_450_000 }];
        inp.pools = vec![];
        let r = model_round(&inp).unwrap();
        assert_eq!(r.k, q(3_680_000));
        assert_eq!(r.safes[0].shares, 230_000);
    }

    /// Fixture `round_post_pool_01` (Example 4).
    #[test]
    fn round_post_pool_01() {
        let r = model_round(&base(
            vec![safe("SAFE A", 1_000_000, Some(8_000_000), None), safe("SAFE B", 750_000, Some(10_000_000), Some(frac(1, 5)))],
            vec![inv("Lead", 6_000_000), inv("Second", 2_000_000)],
            22_000_000,
            PoolMode::Post,
            Sizing::Target(frac(1, 10)),
        ))
        .unwrap();
        assert_eq!(fmt_price(&r.pps), "2.200000");
        assert_eq!(r.k, q(10_000_000));
        assert_eq!((r.safes[0].shares, r.safes[1].shares), (1_250_000, 750_000));
        assert_eq!(r.fd_pre, 10_000_000);
        assert_eq!((r.investors[0].shares, r.investors[1].shares), (2_727_272, 909_090));
        assert_eq!(r.topup, 959_596);
        assert_eq!(r.fd_post, 14_595_958);
        assert_eq!(fmt_ratio(&r.post_pool_pct), "0.1000000137");
        assert_eq!(fmt_ratio(&row(&r, "Founders").after_pct), "0.4795848275");
        assert_eq!(fmt_ratio(&row(&r, "Lead").after_pct), "0.1868511817");
        assert_eq!(fmt_ratio(&row(&r, "Second").after_pct), "0.0622836816");
        assert_eq!(fmt_ratio(&row(&r, "SAFE A").after_pct), "0.0856401478");
        assert_eq!(fmt_ratio(&row(&r, "SAFE B").after_pct), "0.0513840887");
        assert_eq!(fmt_ratio(&row(&r, "Options").after_pct), "0.0342560591");
        let total: i64 = r.rows.iter().map(|x| x.after).sum();
        assert_eq!(total, r.fd_post);
    }

    #[test]
    fn infeasible_inputs() {
        let e = model_round(&base(vec![], vec![inv("L", 1_000_000)], 1_000_000, PoolMode::Pre, Sizing::Target(frac(1, 2)))).unwrap_err();
        assert_eq!(e.code, "pool_target_infeasible");
        let e = model_round(&base(vec![safe("A", 10, Some(10), None)], vec![inv("L", 1)], 1_000_000, PoolMode::None, Sizing::Target(Q::zero()))).unwrap_err();
        assert_eq!(e.code, "safe_ownership_infeasible");
        let r = model_round(&base(vec![], vec![inv("L", 1_000_000)], 8_000_000, PoolMode::Pre, Sizing::Exact(250_000))).unwrap();
        assert_eq!(r.topup, 250_000);
        assert_eq!(r.fd_pre, 8_250_000);
    }

    /// Property `prop_round_invariants`: Σ after = F_post; post pool ≥ t − 1/F_post; cap SAFEs own ≈ f of K.
    #[test]
    fn prop_round_invariants() {
        let mut seed: u64 = 0x5eed;
        let mut next = |m: u64| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) % m
        };
        for _ in 0..200 {
            let n_safes = next(3) as usize;
            let safes: Vec<SafeIn> = (0..n_safes)
                .map(|i| {
                    let inv = 50_000 * (1 + next(10) as i64);
                    let cap = if next(4) == 0 { None } else { Some(inv * (10 + next(30) as i64)) };
                    let disc = if cap.is_none() || next(2) == 0 { Some(frac(next(30) as i64, 100)) } else { None };
                    safe(&format!("S{i}"), inv, cap, disc)
                })
                .collect();
            let t = frac(next(20) as i64, 100);
            let mode = [PoolMode::Pre, PoolMode::Post, PoolMode::None][next(3) as usize];
            let v_pre = 5_000_000 + 1_000_000 * next(40) as i64;
            let inp = base(safes, vec![inv("L", 1_000_000 + 250_000 * next(20) as i64)], v_pre, mode, Sizing::Target(t.clone()));
            let Ok(r) = model_round(&inp) else { continue };
            let total: i64 = r.rows.iter().map(|x| x.after).sum();
            assert_eq!(total, r.fd_post);
            if mode != PoolMode::None && t.is_positive() {
                assert!(r.post_pool_pct >= &t - frac(1, r.fd_post), "pool below target");
            }
            for (s, o) in inp.safes.iter().zip(&r.safes) {
                if o.term == Term::Cap {
                    let f = &s.principal / s.cap.as_ref().unwrap();
                    let own = q(o.shares) / &r.k;
                    assert!((own - f).abs() <= Q::one() / &r.k);
                }
            }
        }
    }
}
