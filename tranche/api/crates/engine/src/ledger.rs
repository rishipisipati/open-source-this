//! The ledger: typed transactions, full replay with invariant checks, and the as-of projection
//! (domain-math §1). Replay is the only way state is derived; nothing is materialised.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use num_traits::{One, Zero};
use uuid::Uuid;

use crate::num::{floor_i64, human_shares, q, Q};
use crate::vesting::Terms;

/// Identifier type (UUIDv7 in practice).
pub type Id = Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ClassKind {
    Common,
    Preferred,
    OptionPool,
}

impl ClassKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ClassKind::Common => "common",
            ClassKind::Preferred => "preferred",
            ClassKind::OptionPool => "option_pool",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "common" => Some(ClassKind::Common),
            "preferred" => Some(ClassKind::Preferred),
            "option_pool" => Some(ClassKind::OptionPool),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Participation {
    None,
    Full,
    Capped,
}

impl Participation {
    pub fn as_str(self) -> &'static str {
        match self {
            Participation::None => "none",
            Participation::Full => "full",
            Participation::Capped => "capped",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "none" => Some(Participation::None),
            "full" => Some(Participation::Full),
            "capped" => Some(Participation::Capped),
            _ => None,
        }
    }
}

/// A share class and its terms.
#[derive(Debug, Clone)]
pub struct ClassDef {
    pub id: Id,
    pub name: String,
    pub kind: ClassKind,
    pub underlying: Option<Id>,
    pub authorized: Option<i64>,
    pub oip: Option<Q>,
    pub seniority: Option<i32>,
    pub multiple: Option<Q>,
    pub participation: Option<Participation>,
    pub cap_multiple: Option<Q>,
    pub conversion_ratio: Option<Q>,
}

impl ClassDef {
    pub fn ratio(&self) -> Q {
        self.conversion_ratio.clone().unwrap_or_else(Q::one)
    }
    pub fn mult(&self) -> Q {
        self.multiple.clone().unwrap_or_else(Q::one)
    }
    /// LP_c = shares × OIP × m (preferred only).
    pub fn liquidation_preference(&self, shares: i64) -> Q {
        match (self.kind, &self.oip) {
            (ClassKind::Preferred, Some(oip)) => q(shares) * oip * self.mult(),
            _ => Q::zero(),
        }
    }
    /// floor(shares × conversion_ratio) for preferred, shares otherwise.
    pub fn as_converted(&self, shares: i64) -> i64 {
        if self.kind == ClassKind::Preferred {
            floor_i64(&(q(shares) * self.ratio()))
        } else {
            shares
        }
    }
}

/// A transaction as the engine sees it.
#[derive(Debug, Clone)]
pub struct Tx {
    pub id: Id,
    pub seq: i64,
    pub date: NaiveDate,
    pub op: Op,
}

#[derive(Debug, Clone)]
pub enum Op {
    IssueShares { holder: Id, class: Id, quantity: i64, price: Option<Q> },
    Grant { holder: Id, pool: Id, quantity: i64, strike: Q, terms: Terms, expiration: NaiveDate },
    Exercise { grant: Id, quantity: i64 },
    Transfer { from: Id, to: Id, class: Id, quantity: i64 },
    CancelOptions { grant: Id, quantity: i64, return_to_pool: bool },
    CancelShares { holder: Id, class: Id, quantity: i64 },
    IssueSafe { holder: Id, principal: Q, cap: Option<Q>, discount: Option<Q> },
    Convert { safe: Id, class: Id, shares: i64, price: Q },
    AuthorizePool { pool: Id, quantity: i64 },
}

impl Op {
    pub fn type_name(&self) -> &'static str {
        match self {
            Op::IssueShares { .. } => "issue_shares",
            Op::Grant { .. } => "grant_options",
            Op::Exercise { .. } => "exercise",
            Op::Transfer { .. } => "transfer",
            Op::CancelOptions { .. } | Op::CancelShares { .. } => "cancel",
            Op::IssueSafe { .. } => "issue_safe",
            Op::Convert { .. } => "convert",
            Op::AuthorizePool { .. } => "authorize_pool",
        }
    }
    /// The transaction this one depends on (grant for exercise/cancel, SAFE for convert).
    pub fn ref_tx(&self) -> Option<Id> {
        match self {
            Op::Exercise { grant, .. } | Op::CancelOptions { grant, .. } => Some(*grant),
            Op::Convert { safe, .. } => Some(*safe),
            _ => None,
        }
    }
}

/// A value in error params.
#[derive(Debug, Clone, PartialEq)]
pub enum Param {
    Int(i64),
    Str(String),
}

/// A replay invariant failure, attributed to the transaction where it happened.
#[derive(Debug, Clone, PartialEq)]
pub struct ReplayError {
    pub tx: Id,
    pub seq: i64,
    pub date: NaiveDate,
    pub pointer: &'static str,
    pub code: &'static str,
    pub message: String,
    pub params: Vec<(&'static str, Param)>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PoolState {
    pub reserved: i64,
    pub granted: i64,
    pub exercised: i64,
    pub cancelled_returned: i64,
    pub cancelled_total: i64,
}

impl PoolState {
    /// Options outstanding: GR − EX − CX.
    pub fn outstanding(&self) -> i64 {
        self.granted - self.exercised - self.cancelled_total
    }
    /// Unallocated pool: PA − GR + CX(returned).
    pub fn available(&self) -> i64 {
        self.reserved - self.granted + self.cancelled_returned
    }
    /// Claim of this pool on its underlying class's authorized shares.
    pub fn claim(&self) -> i64 {
        self.outstanding() + self.available()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExerciseRec {
    pub tx: Id,
    pub seq: i64,
    pub date: NaiveDate,
    pub quantity: i64,
}

#[derive(Debug, Clone)]
pub struct GrantState {
    pub id: Id,
    pub seq: i64,
    pub date: NaiveDate,
    pub holder: Id,
    pub pool: Id,
    pub quantity: i64,
    pub strike: Q,
    pub terms: Terms,
    pub expiration: NaiveDate,
    pub exercised: i64,
    pub cancelled: i64,
    pub exercises: Vec<ExerciseRec>,
}

impl GrantState {
    pub fn outstanding(&self) -> i64 {
        self.quantity - self.exercised - self.cancelled
    }
    /// Cumulative vested as of a date (includes exercised).
    pub fn vested(&self, as_of: NaiveDate) -> i64 {
        self.terms.vested(as_of, None)
    }
    /// Vested and unexercised, bounded by what is still outstanding.
    pub fn vested_unexercised(&self, as_of: NaiveDate) -> i64 {
        (self.vested(as_of) - self.exercised).clamp(0, self.outstanding().max(0))
    }
    /// What can be exercised on `as_of` (0 once expired).
    pub fn exercisable(&self, as_of: NaiveDate) -> i64 {
        if as_of > self.expiration {
            0
        } else {
            self.vested_unexercised(as_of)
        }
    }
    pub fn unvested(&self, as_of: NaiveDate) -> i64 {
        (self.outstanding() - self.vested_unexercised(as_of)).max(0)
    }
}

#[derive(Debug, Clone)]
pub struct ConversionRec {
    pub tx: Id,
    pub seq: i64,
    pub date: NaiveDate,
    pub class: Id,
    pub price: Q,
    pub shares: i64,
}

#[derive(Debug, Clone)]
pub struct SafeState {
    pub id: Id,
    pub seq: i64,
    pub date: NaiveDate,
    pub holder: Id,
    pub principal: Q,
    pub cap: Option<Q>,
    pub discount: Option<Q>,
    pub conversion: Option<ConversionRec>,
}

#[derive(Debug, Clone)]
pub struct PricedIssue {
    pub tx: Id,
    pub seq: i64,
    pub date: NaiveDate,
    pub class: Id,
    pub price: Q,
}

/// Replayed state of the ledger through some date.
#[derive(Debug, Clone, Default)]
pub struct State {
    pub holdings: BTreeMap<(Id, Id), i64>,
    pub issued: BTreeMap<Id, i64>,
    pub pools: BTreeMap<Id, PoolState>,
    pub grants: BTreeMap<Id, GrantState>,
    pub grant_order: Vec<Id>,
    pub safes: BTreeMap<Id, SafeState>,
    pub safe_order: Vec<Id>,
    pub last_priced: Option<PricedIssue>,
    pub applied: usize,
}

/// The classes of a company, indexed by id.
pub struct Classes<'a> {
    map: BTreeMap<Id, &'a ClassDef>,
}

impl<'a> Classes<'a> {
    pub fn new(classes: &'a [ClassDef]) -> Self {
        Classes { map: classes.iter().map(|c| (c.id, c)).collect() }
    }
    pub fn get(&self, id: &Id) -> Option<&'a ClassDef> {
        self.map.get(id).copied()
    }
}

impl State {
    pub fn holding(&self, holder: Id, class: Id) -> i64 {
        self.holdings.get(&(holder, class)).copied().unwrap_or(0)
    }
    pub fn issued_in(&self, class: Id) -> i64 {
        self.issued.get(&class).copied().unwrap_or(0)
    }
    /// Pool claims on a common class (outstanding options + unallocated reserve).
    pub fn pool_claims_on(&self, classes: &Classes, underlying: Id) -> i64 {
        self.pools
            .iter()
            .filter(|(id, _)| classes.get(id).and_then(|c| c.underlying) == Some(underlying))
            .map(|(_, p)| p.claim())
            .sum()
    }
    /// Authorized minus issued minus pool claims (common/preferred classes).
    pub fn authorized_remaining(&self, classes: &Classes, class: Id) -> Option<i64> {
        let c = classes.get(&class)?;
        let auth = c.authorized?;
        Some(auth - self.issued_in(class) - self.pool_claims_on(classes, class))
    }
    pub fn pool(&self, id: Id) -> PoolState {
        self.pools.get(&id).cloned().unwrap_or_default()
    }
}

fn err(tx: &Tx, pointer: &'static str, code: &'static str, message: String, params: Vec<(&'static str, Param)>) -> ReplayError {
    ReplayError { tx: tx.id, seq: tx.seq, date: tx.date, pointer, code, message, params }
}

fn avail(n: i64, d: NaiveDate) -> Vec<(&'static str, Param)> {
    vec![("available", Param::Int(n.max(0))), ("date", Param::Str(d.to_string()))]
}

/// Applies one transaction to the state, checking every invariant (ADR D3).
pub fn apply(state: &mut State, classes: &Classes, tx: &Tx) -> Result<(), ReplayError> {
    let d = tx.date;
    match &tx.op {
        Op::IssueShares { holder, class, quantity, price } => {
            let c = classes.get(class).ok_or_else(|| {
                err(tx, "/shareClassId", "unknown_share_class", "Choose a share class.".into(), vec![])
            })?;
            if c.kind == ClassKind::OptionPool {
                return Err(err(tx, "/shareClassId", "class_kind_mismatch", "Shares can't be issued from an option pool. Choose a common or preferred class.".into(), vec![]));
            }
            let remaining = state.authorized_remaining(classes, *class).unwrap_or(i64::MAX);
            if *quantity > remaining {
                let mut p = avail(remaining, d);
                p.push(("class", Param::Str(c.name.clone())));
                return Err(err(tx, "/quantity", "exceeds_authorized", format!("Only {} {} shares are still authorized on {}. Reduce the quantity or raise the class's authorized shares.", human_shares(remaining.max(0)), c.name, d), p));
            }
            *state.holdings.entry((*holder, *class)).or_default() += quantity;
            *state.issued.entry(*class).or_default() += quantity;
            if c.kind == ClassKind::Preferred {
                if let Some(p) = price {
                    let newer = state.last_priced.as_ref().map(|lp| (d, tx.seq) >= (lp.date, lp.seq)).unwrap_or(true);
                    if newer {
                        state.last_priced = Some(PricedIssue { tx: tx.id, seq: tx.seq, date: d, class: *class, price: p.clone() });
                    }
                }
            }
        }
        Op::Grant { holder, pool, quantity, strike, terms, expiration } => {
            let c = classes.get(pool).ok_or_else(|| {
                err(tx, "/poolClassId", "unknown_share_class", "Choose the option pool this grant comes from.".into(), vec![])
            })?;
            if c.kind != ClassKind::OptionPool {
                return Err(err(tx, "/poolClassId", "class_kind_mismatch", "Choose an option pool class.".into(), vec![]));
            }
            let p = state.pools.entry(*pool).or_default();
            if *quantity > p.available() {
                return Err(err(tx, "/quantity", "exceeds_pool_available", format!("The pool has only {} options available on {}. Reduce the grant or top up the pool.", human_shares(p.available().max(0)), d), avail(p.available(), d)));
            }
            p.granted += quantity;
            state.grants.insert(
                tx.id,
                GrantState {
                    id: tx.id,
                    seq: tx.seq,
                    date: d,
                    holder: *holder,
                    pool: *pool,
                    quantity: *quantity,
                    strike: strike.clone(),
                    terms: *terms,
                    expiration: *expiration,
                    exercised: 0,
                    cancelled: 0,
                    exercises: vec![],
                },
            );
            state.grant_order.push(tx.id);
        }
        Op::Exercise { grant, quantity } => {
            let g = state.grants.get(grant).ok_or_else(|| {
                err(tx, "/grantId", "unknown_ref", "Choose the grant being exercised.".into(), vec![])
            })?;
            if d < g.date {
                return Err(err(tx, "/effectiveDate", "before_grant", format!("The exercise date can't be before the grant date ({}).", g.date), vec![("date", Param::Str(g.date.to_string()))]));
            }
            if d > g.expiration {
                return Err(err(tx, "/effectiveDate", "grant_expired", format!("This grant expired on {}. Expired options can't be exercised.", g.expiration), vec![("date", Param::Str(g.expiration.to_string()))]));
            }
            let avail_n = g.vested_unexercised(d);
            if *quantity > avail_n {
                return Err(err(tx, "/quantity", "exceeds_vested", format!("Only {} options are vested and unexercised on {}. Reduce the quantity.", human_shares(avail_n), d), avail(avail_n, d)));
            }
            let pool_id = g.pool;
            let holder = g.holder;
            let underlying = classes.get(&pool_id).and_then(|c| c.underlying).ok_or_else(|| {
                err(tx, "/grantId", "missing_prerequisite", "The grant's option pool has no underlying class.".into(), vec![])
            })?;
            if let Some(g) = state.grants.get_mut(grant) {
                g.exercised += quantity;
                g.exercises.push(ExerciseRec { tx: tx.id, seq: tx.seq, date: d, quantity: *quantity });
            }
            state.pools.entry(pool_id).or_default().exercised += quantity;
            *state.holdings.entry((holder, underlying)).or_default() += quantity;
            *state.issued.entry(underlying).or_default() += quantity;
        }
        Op::Transfer { from, to, class, quantity } => {
            let c = classes.get(class).ok_or_else(|| {
                err(tx, "/shareClassId", "unknown_share_class", "Choose the class being transferred.".into(), vec![])
            })?;
            let have = state.holding(*from, *class);
            if *quantity > have {
                let mut p = avail(have, d);
                p.push(("class", Param::Str(c.name.clone())));
                return Err(err(tx, "/quantity", "exceeds_holdings", format!("The holder holds only {} {} shares on {}. Reduce the quantity.", human_shares(have), c.name, d), p));
            }
            *state.holdings.entry((*from, *class)).or_default() -= quantity;
            *state.holdings.entry((*to, *class)).or_default() += quantity;
        }
        Op::CancelOptions { grant, quantity, return_to_pool } => {
            let g = state.grants.get_mut(grant).ok_or_else(|| {
                err(tx, "/grantId", "unknown_ref", "Choose the grant to cancel.".into(), vec![])
            })?;
            if d < g.date {
                return Err(err(tx, "/effectiveDate", "before_grant", format!("The cancellation date can't be before the grant date ({}).", g.date), vec![("date", Param::Str(g.date.to_string()))]));
            }
            let out = g.outstanding();
            if *quantity > out {
                return Err(err(tx, "/quantity", "exceeds_outstanding", format!("Only {} options are still outstanding on this grant. Reduce the quantity.", human_shares(out)), avail(out, d)));
            }
            g.cancelled += quantity;
            let pool_id = g.pool;
            let p = state.pools.entry(pool_id).or_default();
            p.cancelled_total += quantity;
            if *return_to_pool {
                p.cancelled_returned += quantity;
            }
        }
        Op::CancelShares { holder, class, quantity } => {
            let c = classes.get(class).ok_or_else(|| {
                err(tx, "/shareClassId", "unknown_share_class", "Choose the holding to cancel.".into(), vec![])
            })?;
            let have = state.holding(*holder, *class);
            if *quantity > have {
                let mut p = avail(have, d);
                p.push(("class", Param::Str(c.name.clone())));
                return Err(err(tx, "/quantity", "exceeds_holdings", format!("The holder holds only {} {} shares on {}.", human_shares(have), c.name, d), p));
            }
            *state.holdings.entry((*holder, *class)).or_default() -= quantity;
            *state.issued.entry(*class).or_default() -= quantity;
        }
        Op::IssueSafe { holder, principal, cap, discount } => {
            state.safes.insert(
                tx.id,
                SafeState {
                    id: tx.id,
                    seq: tx.seq,
                    date: d,
                    holder: *holder,
                    principal: principal.clone(),
                    cap: cap.clone(),
                    discount: discount.clone(),
                    conversion: None,
                },
            );
            state.safe_order.push(tx.id);
        }
        Op::Convert { safe, class, shares, price } => {
            let c = classes.get(class).ok_or_else(|| {
                err(tx, "/shareClassId", "unknown_share_class", "Choose the class the SAFE converts into.".into(), vec![])
            })?;
            if c.kind == ClassKind::OptionPool {
                return Err(err(tx, "/shareClassId", "class_kind_mismatch", "A SAFE converts into a common or preferred class.".into(), vec![]));
            }
            let s = state.safes.get(safe).ok_or_else(|| {
                err(tx, "/safeId", "unknown_ref", "Choose the SAFE to convert.".into(), vec![])
            })?;
            if let Some(conv) = &s.conversion {
                return Err(err(tx, "/safeId", "safe_already_converted", format!("This SAFE was already converted in transaction #{}.", conv.seq), vec![("seq", Param::Int(conv.seq))]));
            }
            if d < s.date {
                return Err(err(tx, "/effectiveDate", "out_of_range", format!("The conversion date can't be before the SAFE was issued ({}).", s.date), vec![("date", Param::Str(s.date.to_string()))]));
            }
            let holder = s.holder;
            let remaining = state.authorized_remaining(classes, *class).unwrap_or(i64::MAX);
            if *shares > remaining {
                let mut p = avail(remaining, d);
                p.push(("class", Param::Str(c.name.clone())));
                return Err(err(tx, "/shareClassId", "exceeds_authorized", format!("Only {} {} shares are still authorized on {}.", human_shares(remaining.max(0)), c.name, d), p));
            }
            if let Some(s) = state.safes.get_mut(safe) {
                s.conversion = Some(ConversionRec { tx: tx.id, seq: tx.seq, date: d, class: *class, price: price.clone(), shares: *shares });
            }
            *state.holdings.entry((holder, *class)).or_default() += shares;
            *state.issued.entry(*class).or_default() += shares;
        }
        Op::AuthorizePool { pool, quantity } => {
            let c = classes.get(pool).ok_or_else(|| {
                err(tx, "/poolClassId", "unknown_share_class", "Choose the option pool.".into(), vec![])
            })?;
            if c.kind != ClassKind::OptionPool {
                return Err(err(tx, "/poolClassId", "class_kind_mismatch", "Choose an option pool class.".into(), vec![]));
            }
            if let Some(under) = c.underlying {
                if let Some(rem) = state.authorized_remaining(classes, under) {
                    if *quantity > rem {
                        let n = classes.get(&under).and_then(|u| u.authorized).unwrap_or(0);
                        let mut p = avail(rem, d);
                        p.push(("n", Param::Int(n)));
                        return Err(err(tx, "/quantity", "pool_exceeds_authorized", format!("The pool can't reserve more than the {} authorized common shares ({} still unreserved on {}).", human_shares(n), human_shares(rem.max(0)), d), p));
                    }
                }
            }
            state.pools.entry(*pool).or_default().reserved += quantity;
        }
    }
    state.applied += 1;
    Ok(())
}

/// Sorts transactions into replay order: (effective date, seq).
pub fn sort(txs: &mut [Tx]) {
    txs.sort_by_key(|t| (t.date, t.seq));
}

/// Replays `txs` (any order) through `as_of` (inclusive; `None` = all), checking every invariant.
pub fn replay(classes: &[ClassDef], txs: &[Tx], as_of: Option<NaiveDate>) -> Result<State, ReplayError> {
    let idx = Classes::new(classes);
    let mut order: Vec<&Tx> = txs.iter().filter(|t| as_of.map(|a| t.date <= a).unwrap_or(true)).collect();
    order.sort_by_key(|t| (t.date, t.seq));
    let mut st = State::default();
    for tx in order {
        apply(&mut st, &idx, tx)?;
    }
    Ok(st)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::num::frac;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }
    fn id(n: u128) -> Id {
        Uuid::from_u128(n)
    }

    pub(crate) fn common(auth: i64) -> ClassDef {
        ClassDef {
            id: id(1),
            name: "Common".into(),
            kind: ClassKind::Common,
            underlying: None,
            authorized: Some(auth),
            oip: None,
            seniority: None,
            multiple: None,
            participation: None,
            cap_multiple: None,
            conversion_ratio: None,
        }
    }
    pub(crate) fn pool() -> ClassDef {
        ClassDef { id: id(3), name: "Pool".into(), kind: ClassKind::OptionPool, underlying: Some(id(1)), authorized: None, ..common(0) }
    }

    fn tx(seq: i64, date: &str, op: Op) -> Tx {
        Tx { id: id(1000 + seq as u128), seq, date: d(date), op }
    }

    fn grant(holder: u128, qty: i64, start: &str) -> Op {
        Op::Grant {
            holder: id(holder),
            pool: id(3),
            quantity: qty,
            strike: frac(1, 10),
            terms: Terms { quantity: qty, start: d(start), months: 48, cliff: 12, frequency: 1 },
            expiration: d("2034-01-01"),
        }
    }

    #[test]
    fn pool_and_exercise_invariants() {
        let classes = vec![common(10_000_000), pool()];
        let txs = vec![
            tx(1, "2024-01-01", Op::AuthorizePool { pool: id(3), quantity: 100_000 }),
            tx(2, "2024-01-01", grant(50, 60_000, "2024-01-01")),
            tx(3, "2024-02-01", grant(51, 50_000, "2024-02-01")),
        ];
        let e = replay(&classes, &txs, None).unwrap_err();
        assert_eq!((e.seq, e.code), (3, "exceeds_pool_available"));
        assert_eq!(e.params[0], ("available", Param::Int(40_000)));

        let txs = vec![
            tx(1, "2024-01-01", Op::AuthorizePool { pool: id(3), quantity: 100_000 }),
            tx(2, "2024-01-01", grant(50, 48_000, "2024-01-01")),
            tx(3, "2025-01-01", Op::Exercise { grant: id(1002), quantity: 13_000 }),
        ];
        let e = replay(&classes, &txs, None).unwrap_err();
        assert_eq!((e.code, e.params[0].clone()), ("exceeds_vested", ("available", Param::Int(12_000))));
        let txs = vec![
            tx(1, "2024-01-01", Op::AuthorizePool { pool: id(3), quantity: 100_000 }),
            tx(2, "2024-01-01", grant(50, 48_000, "2024-01-01")),
            tx(3, "2025-01-01", Op::Exercise { grant: id(1002), quantity: 12_000 }),
            tx(4, "2025-02-01", Op::CancelOptions { grant: id(1002), quantity: 36_000, return_to_pool: true }),
        ];
        let st = replay(&classes, &txs, None).unwrap();
        let p = st.pool(id(3));
        assert_eq!((p.outstanding(), p.available(), p.exercised), (0, 88_000, 12_000));
        assert_eq!(st.holding(id(50), id(1)), 12_000);
        // As-of before the exercise.
        let st = replay(&classes, &txs, Some(d("2024-12-31"))).unwrap();
        assert_eq!(st.holding(id(50), id(1)), 0);
    }

    #[test]
    fn holdings_and_authorized() {
        let classes = vec![common(1_000), pool()];
        let txs = vec![
            tx(1, "2024-01-01", Op::IssueShares { holder: id(50), class: id(1), quantity: 900, price: None }),
            tx(2, "2024-01-02", Op::AuthorizePool { pool: id(3), quantity: 200 }),
        ];
        assert_eq!(replay(&classes, &txs, None).unwrap_err().code, "pool_exceeds_authorized");
        let txs = vec![
            tx(1, "2024-01-01", Op::IssueShares { holder: id(50), class: id(1), quantity: 900, price: None }),
            tx(2, "2024-01-02", Op::IssueShares { holder: id(51), class: id(1), quantity: 101, price: None }),
        ];
        assert_eq!(replay(&classes, &txs, None).unwrap_err().code, "exceeds_authorized");
        let txs = vec![
            tx(1, "2024-01-01", Op::IssueShares { holder: id(50), class: id(1), quantity: 900, price: None }),
            tx(2, "2024-01-02", Op::Transfer { from: id(50), to: id(51), class: id(1), quantity: 901 }),
        ];
        assert_eq!(replay(&classes, &txs, None).unwrap_err().code, "exceeds_holdings");
        let txs = vec![
            tx(1, "2024-01-01", Op::IssueSafe { holder: id(60), principal: q(100), cap: Some(q(1000)), discount: None }),
            tx(2, "2024-01-02", Op::Convert { safe: id(1001), class: id(1), shares: 10, price: q(10) }),
            tx(3, "2024-01-03", Op::Convert { safe: id(1001), class: id(1), shares: 10, price: q(10) }),
        ];
        let e = replay(&classes, &txs, None).unwrap_err();
        assert_eq!((e.seq, e.code), (3, "safe_already_converted"));
    }
}
