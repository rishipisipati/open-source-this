//! Draft checking for ledger writes: field validation, cross-checks, full replay, derived values
//! and the impact preview. Shared by create, validate, correction and CSV import.

use std::collections::HashMap;

use chrono::{Months, NaiveDate};
use num_traits::{One, Signed, Zero};
use serde_json::{json, Map, Value};
use tranche_engine::captable::{self, Holder};
use tranche_engine::ledger::{self, ClassDef, ClassKind, Op, Param, ReplayError, State, Tx};
use tranche_engine::num::{floor_i64, fmt_money, fmt_price, fmt_ratio, human_shares, q, ratio, Q};
use tranche_engine::vesting::{frequency_months, Terms};
use uuid::Uuid;

use crate::db::{op_from_payload, Ledger};
use crate::dto::{Available, FieldError, Impact, TxDerived, ValidateDerived, VestingPoint, VestingPreview};
use crate::http::{is_money, is_price, is_ratio, Fields, MAX_SAFE_INT};

/// Everything a draft is checked against.
#[derive(Clone)]
pub struct Ctx {
    pub incorporation: Option<NaiveDate>,
    pub today: NaiveDate,
    pub classes: Vec<ClassDef>,
    pub holders: HashMap<Uuid, (String, String)>,
    pub txs: Vec<Tx>,
    /// Active certificate ids → seq.
    pub certificates: HashMap<String, i64>,
}

impl Ctx {
    /// Builds the context from a ledger, leaving out `exclude` (the row being corrected/voided).
    pub fn from_ledger(l: &Ledger, exclude: &[Uuid], today: NaiveDate) -> Ctx {
        let mut certificates = HashMap::new();
        let mut txs = Vec::new();
        for r in l.active().filter(|r| !exclude.contains(&r.id)) {
            if let Some(c) = &r.certificate_id {
                certificates.insert(c.clone(), r.seq);
            }
            if let Some(op) = op_from_payload(&r.tx_type, &r.payload, &r.derived) {
                txs.push(Tx { id: r.id, seq: r.seq, date: r.effective_date, op });
            }
        }
        Ctx {
            incorporation: l.company.incorporation_date,
            today,
            classes: l.defs.clone(),
            holders: l.holders.iter().map(|h| (h.id, (h.name.clone(), h.kind.clone()))).collect(),
            txs,
            certificates,
        }
    }
    fn class(&self, id: Uuid) -> Option<&ClassDef> {
        self.classes.iter().find(|c| c.id == id)
    }
    fn engine_holders(&self) -> Vec<Holder> {
        self.holders.iter().map(|(id, (n, k))| Holder { id: *id, name: n.clone(), kind: k.clone() }).collect()
    }
    fn replay(&self, extra: Option<&Tx>, as_of: Option<NaiveDate>) -> Result<State, ReplayError> {
        let mut all = self.txs.clone();
        if let Some(t) = extra {
            all.push(t.clone());
        }
        ledger::replay(&self.classes, &all, as_of)
    }
}

/// A fully checked, writable draft.
#[derive(Debug, Clone)]
pub struct Draft {
    pub tx_type: String,
    pub date: NaiveDate,
    pub payload: Value,
    pub tx: Tx,
    pub stakeholder_id: Option<Uuid>,
    pub counterparty_id: Option<Uuid>,
    pub share_class_id: Option<Uuid>,
    pub ref_tx_id: Option<Uuid>,
    pub certificate_id: Option<String>,
    pub note: Option<String>,
    pub derived: TxDerived,
}

#[derive(Debug, Default)]
pub struct Checked {
    /// Errors and warnings on the submitted row.
    pub errors: Vec<FieldError>,
    /// Errors on other (later) rows that the draft would break (→ 409 ledger_invariant).
    pub invariant: Vec<FieldError>,
    pub draft: Option<Draft>,
    pub derived: ValidateDerived,
    pub impact: Option<Impact>,
}

impl Checked {
    pub fn has_errors(&self) -> bool {
        self.errors.iter().any(|e| !e.is_warning())
    }
}

fn params_json(params: &[(&'static str, Param)]) -> Value {
    let mut m = Map::new();
    for (k, v) in params {
        m.insert(
            (*k).to_string(),
            match v {
                Param::Int(n) => json!(n),
                Param::Str(s) => json!(s),
            },
        );
    }
    Value::Object(m)
}

/// A replay error as a field error (pointer prefixed).
pub fn replay_field_error(e: &ReplayError, prefix: &str) -> FieldError {
    FieldError::new(&format!("{prefix}{}", e.pointer), e.code, e.message.clone(), params_json(&e.params))
}

const TYPES: [&str; 8] = ["issue_shares", "grant_options", "exercise", "transfer", "cancel", "issue_safe", "convert", "authorize_pool"];

fn put(m: &mut Map<String, Value>, k: &str, v: Value) {
    m.insert(k.to_string(), v);
}
fn opt_str(v: &Option<String>) -> Value {
    v.as_ref().map(|s| json!(s)).unwrap_or(Value::Null)
}

/// Checks a (possibly partial) transaction draft. `prefix` is prepended to pointers.
pub fn check(ctx: &Ctx, input: &Value, prefix: &str, new_id: Uuid, new_seq: i64) -> Checked {
    let mut out = Checked::default();
    if !input.is_object() {
        out.errors.push(FieldError::new(prefix, "invalid_format", "Send the transaction as a JSON object.", json!({})));
        return out;
    }
    let mut f = Fields::new(input, prefix);
    let Some(tx_type) = f.enum_req("type", &TYPES, "Choose a transaction type.") else {
        out.errors = f.errs;
        return out;
    };
    let date = f.date_req("effectiveDate", "Enter a date, like 2026-11-12.", "Enter a date, like 2026-11-12.");
    let note = f.str_opt("note", 1000, "Keep the note under 1,000 characters ({n} now).");
    let doc = f.str_opt("documentRef", 200, "Keep the reference under 200 characters.");
    if let Some(d) = date {
        if d > ctx.today {
            f.push("effectiveDate", "future_date", "The date can't be in the future. Ledger entries record what already happened — use the round modeler for what-ifs.", json!({"today": ctx.today.to_string()}));
        } else if let Some(inc) = ctx.incorporation {
            if d < inc {
                f.push("effectiveDate", "before_incorporation", format!("The date can't be before the incorporation date ({inc})."), json!({"date": inc.to_string()}));
            }
        }
    }
    let base = ctx.replay(None, None).ok();
    let mut p = Map::new();
    put(&mut p, "type", json!(tx_type));
    put(&mut p, "effectiveDate", date.map(|d| json!(d.to_string())).unwrap_or(Value::Null));
    put(&mut p, "note", opt_str(&note));
    put(&mut p, "documentRef", opt_str(&doc));
    let qty_msg_sh = "Enter a whole number of shares, like 10,000.";

    let stakeholder = |f: &mut Fields, k: &str, msg: &str| -> Option<Uuid> {
        let id = f.uuid_req(k, msg)?;
        if !ctx.holders.contains_key(&id) {
            f.push(k, "unknown_stakeholder", "That stakeholder doesn't exist in this company.", json!({}));
            return None;
        }
        Some(id)
    };
    let class = |f: &mut Fields, k: &str, msg: &str, want: &[ClassKind], kind_msg: &str| -> Option<Uuid> {
        let id = f.uuid_req(k, msg)?;
        match ctx.class(id) {
            None => {
                f.push(k, "unknown_share_class", "That share class doesn't exist in this company.", json!({}));
                None
            }
            Some(c) if !want.contains(&c.kind) => {
                f.push(k, "class_kind_mismatch", kind_msg, json!({"kind": c.kind.as_str()}));
                None
            }
            Some(_) => Some(id),
        }
    };

    let mut sid = None;
    let mut cid = None;
    let mut cpid = None;
    let mut rid = None;
    let mut cert = None;
    let mut op: Option<Op> = None;
    let mut derived = TxDerived { quantity_delta: 0, amount: None, conversion_price: None, conversion_term: None, computed_shares: None, shares_issued: None };
    let mut vd = ValidateDerived::default();

    match tx_type.as_str() {
        "issue_shares" => {
            let h = stakeholder(&mut f, "stakeholderId", "Choose who receives the shares.");
            let c = class(&mut f, "shareClassId", "Choose a share class.", &[ClassKind::Common, ClassKind::Preferred], "Shares can't be issued from an option pool. Choose a common or preferred class.");
            let qty = f.int_req("quantity", 1, MAX_SAFE_INT, qty_msg_sh);
            let price = f.decimal_opt("pricePerShare", is_price, "Enter the price paid per share, like 1.2345.");
            if price.is_none() && !f.has_error("pricePerShare") && c.and_then(|c| ctx.class(c)).map(|c| c.kind == ClassKind::Preferred).unwrap_or(false) {
                f.required("pricePerShare", "Enter the price paid per share, like 1.2345.");
            }
            cert = f.str_opt("certificateId", 64, "Keep the certificate ID under 64 characters.");
            if let Some(cid_) = &cert {
                if let Some(seq) = ctx.certificates.get(cid_) {
                    f.push("certificateId", "certificate_taken", format!("Certificate {cid_} is already used by transaction #{seq}. Use a different ID."), json!({"id": cid_, "seq": seq}));
                }
            }
            put(&mut p, "stakeholderId", json!(h));
            put(&mut p, "shareClassId", json!(c));
            put(&mut p, "quantity", json!(qty));
            put(&mut p, "pricePerShare", price.as_ref().map(|x| json!(x.1)).unwrap_or(Value::Null));
            put(&mut p, "certificateId", opt_str(&cert));
            if let (Some(qty), Some((pr, _))) = (qty, &price) {
                derived.amount = Some(fmt_money(&(q(qty) * pr)));
            }
            if let (Some(h), Some(c), Some(qty)) = (h, c, qty) {
                op = Some(Op::IssueShares { holder: h, class: c, quantity: qty, price: price.map(|x| x.0) });
                derived.quantity_delta = qty;
            }
            sid = h;
            cid = c;
        }
        "grant_options" => {
            let h = stakeholder(&mut f, "stakeholderId", "Choose who receives the grant.");
            let pool = class(&mut f, "poolClassId", "Choose the option pool this grant comes from.", &[ClassKind::OptionPool], "Choose an option pool class.");
            let qty = f.int_req("quantity", 1, MAX_SAFE_INT, "Enter a whole number of options, like 25,000.");
            let opt_type = f.enum_opt("optionType", &["iso", "nso"], "Choose ISO or NSO.").unwrap_or_else(|| "iso".into());
            let strike = f.decimal_req("strikePrice", is_price, "Enter the strike price per share, like 0.42.", "Enter the strike price per share, like 0.42.");
            if let Some((s, _)) = &strike {
                if !s.is_positive() {
                    f.push("strikePrice", "out_of_range", "Enter the strike price per share, like 0.42.", json!({}));
                }
            }
            let start = f.date_req("vestingStartDate", "Enter the vesting start date.", "Enter the vesting start date.");
            let months = f.int_req("vestingMonths", 1, 120, "Enter the total vesting period in months, between 1 and 120.");
            let cliff = f.int_req("cliffMonths", 0, 120, "Enter the cliff in months, between 0 and 120.");
            let freq = f.enum_req("vestingFrequency", &["monthly", "quarterly", "annually"], "Choose a vesting frequency.");
            let exp = f.date_opt("expirationDate", "Enter a date, like 2036-11-12.");
            if let (Some(m), Some(c)) = (months, cliff) {
                if c > m {
                    f.push("cliffMonths", "cliff_exceeds_period", format!("The cliff can't be longer than the vesting period ({m} months)."), json!({"period": m}));
                }
            }
            if let (Some(m), Some(fr)) = (months, &freq) {
                let k = frequency_months(fr).unwrap_or(1) as i64;
                if m % k != 0 {
                    let installments = if fr == "quarterly" { "quarterly" } else { "annual" };
                    f.push("vestingFrequency", "vesting_frequency_mismatch", format!("A {m}-month period doesn't divide evenly into {installments} installments. Use a period that's a multiple of {k} months."), json!({"period": m, "frequency": fr, "k": k}));
                }
            }
            if let (Some(d), Some(s)) = (date, start) {
                if s < d.checked_sub_months(Months::new(12)).unwrap_or(d) {
                    f.push("vestingStartDate", "vesting_start_too_early", "Vesting start can be at most 1 year before the grant date.", json!({"min": d.checked_sub_months(Months::new(12)).map(|x| x.to_string())}));
                }
            }
            let expiration = exp.or_else(|| date.and_then(|d| d.checked_add_months(Months::new(120))));
            if let (Some(d), Some(e)) = (date, expiration) {
                if e <= d {
                    f.push("expirationDate", "expiration_before_grant", "Expiration must be after the grant date.", json!({}));
                }
            }
            put(&mut p, "stakeholderId", json!(h));
            put(&mut p, "poolClassId", json!(pool));
            put(&mut p, "quantity", json!(qty));
            put(&mut p, "optionType", json!(opt_type));
            put(&mut p, "strikePrice", strike.as_ref().map(|x| json!(x.1)).unwrap_or(Value::Null));
            put(&mut p, "vestingStartDate", json!(start.map(|d| d.to_string())));
            put(&mut p, "vestingMonths", json!(months));
            put(&mut p, "cliffMonths", json!(cliff));
            put(&mut p, "vestingFrequency", json!(freq));
            put(&mut p, "expirationDate", json!(expiration.map(|d| d.to_string())));
            if let (Some(qty), Some(s), Some(m), Some(c), Some(fr)) = (qty, start, months, cliff, &freq) {
                if c <= m {
                    let terms = Terms { quantity: qty, start: s, months: m as u32, cliff: c as u32, frequency: frequency_months(fr).unwrap_or(1) };
                    let cliff_date = terms.cliff_date();
                    vd.vesting_preview = Some(VestingPreview {
                        cliff_date,
                        cliff_shares: cliff_date.map(|cd| terms.vested(cd, None)).unwrap_or(0),
                        per_period_shares: terms.per_period(),
                        end_date: terms.end_date(),
                        schedule: terms.schedule().into_iter().map(|(date, vested)| VestingPoint { date, vested }).collect(),
                    });
                    if let (Some(h), Some(pool), Some((strike, _)), Some(e)) = (h, pool, &strike, expiration) {
                        op = Some(Op::Grant { holder: h, pool, quantity: qty, strike: strike.clone(), terms, expiration: e });
                        derived.quantity_delta = qty;
                    }
                }
            }
            sid = h;
            cid = pool;
        }
        "exercise" => {
            let g = f.uuid_req("grantId", "Choose the grant being exercised.");
            let qty = f.int_req("quantity", 1, MAX_SAFE_INT, "Enter a whole number of options to exercise.");
            let grant = g.and_then(|g| base.as_ref().and_then(|b| b.grants.get(&g)));
            if g.is_some() && grant.is_none() && !f.has_error("grantId") {
                f.push("grantId", "unknown_ref", "Choose the grant being exercised.", json!({}));
            }
            put(&mut p, "grantId", json!(g));
            put(&mut p, "quantity", json!(qty));
            if let Some(gs) = grant {
                sid = Some(gs.holder);
                cid = ctx.class(gs.pool).and_then(|c| c.underlying);
                rid = g;
                if let Some(qty) = qty {
                    derived.amount = Some(fmt_money(&(q(qty) * &gs.strike)));
                    derived.quantity_delta = qty;
                    op = Some(Op::Exercise { grant: gs.id, quantity: qty });
                }
            }
        }
        "transfer" => {
            let from = stakeholder(&mut f, "fromStakeholderId", "Choose who is transferring shares.");
            let to = stakeholder(&mut f, "toStakeholderId", "Choose who receives the shares.");
            let c = class(&mut f, "shareClassId", "Choose the class being transferred.", &[ClassKind::Common, ClassKind::Preferred], "Choose a common or preferred class.");
            let qty = f.int_req("quantity", 1, MAX_SAFE_INT, qty_msg_sh);
            let price = f.decimal_opt("pricePerShare", is_price, "Enter a price like 2.50, or leave it blank.");
            if from.is_some() && from == to {
                f.push("toStakeholderId", "same_stakeholder", "A transfer needs two different stakeholders.", json!({}));
            }
            put(&mut p, "fromStakeholderId", json!(from));
            put(&mut p, "toStakeholderId", json!(to));
            put(&mut p, "shareClassId", json!(c));
            put(&mut p, "quantity", json!(qty));
            put(&mut p, "pricePerShare", price.as_ref().map(|x| json!(x.1)).unwrap_or(Value::Null));
            if let (Some(qty), Some((pr, _))) = (qty, &price) {
                derived.amount = Some(fmt_money(&(q(qty) * pr)));
            }
            if let (Some(a), Some(b), Some(c), Some(qty)) = (from, to, c, qty) {
                op = Some(Op::Transfer { from: a, to: b, class: c, quantity: qty });
                derived.quantity_delta = -qty;
            }
            sid = from;
            cpid = to;
            cid = c;
        }
        "cancel" => {
            let target = f.enum_req("target", &["options", "shares"], "Choose what to cancel.");
            let qty = f.int_req("quantity", 1, MAX_SAFE_INT, "Enter a whole number to cancel.");
            let reason = f.enum_req("reason", &["termination", "repurchase", "forfeiture", "correction", "other"], "Choose a reason.");
            let rprice = f.decimal_opt("repurchasePricePerShare", is_price, "Enter the repurchase price, like 0.0001.");
            put(&mut p, "target", json!(target));
            put(&mut p, "quantity", json!(qty));
            put(&mut p, "reason", json!(reason));
            put(&mut p, "repurchasePricePerShare", rprice.as_ref().map(|x| json!(x.1)).unwrap_or(Value::Null));
            if let (Some(qty), Some((pr, _))) = (qty, &rprice) {
                derived.amount = Some(fmt_money(&(q(qty) * pr)));
            }
            match target.as_deref() {
                Some("options") => {
                    let g = f.uuid_req("grantId", "Choose the grant to cancel.");
                    let ret = f.bool_opt("returnToPool").unwrap_or(true);
                    let grant = g.and_then(|g| base.as_ref().and_then(|b| b.grants.get(&g)));
                    if g.is_some() && grant.is_none() && !f.has_error("grantId") {
                        f.push("grantId", "unknown_ref", "Choose the grant to cancel.", json!({}));
                    }
                    put(&mut p, "grantId", json!(g));
                    put(&mut p, "returnToPool", json!(ret));
                    if let Some(gs) = grant {
                        sid = Some(gs.holder);
                        cid = Some(gs.pool);
                        rid = g;
                        if let Some(qty) = qty {
                            op = Some(Op::CancelOptions { grant: gs.id, quantity: qty, return_to_pool: ret });
                            derived.quantity_delta = -qty;
                        }
                    }
                }
                Some(_) => {
                    let h = stakeholder(&mut f, "stakeholderId", "Choose the holding to cancel.");
                    let c = class(&mut f, "shareClassId", "Choose the holding to cancel.", &[ClassKind::Common, ClassKind::Preferred], "Choose a common or preferred class.");
                    put(&mut p, "stakeholderId", json!(h));
                    put(&mut p, "shareClassId", json!(c));
                    if let (Some(h), Some(c), Some(qty)) = (h, c, qty) {
                        op = Some(Op::CancelShares { holder: h, class: c, quantity: qty });
                        derived.quantity_delta = -qty;
                    }
                    sid = h;
                    cid = c;
                }
                None => {}
            }
        }
        "issue_safe" => {
            let h = stakeholder(&mut f, "stakeholderId", "Choose the investor.");
            let principal = f.decimal_req("principal", is_money, "Enter the investment amount, like 500,000.", "Enter the investment amount, like 500,000.");
            if let Some((pv, _)) = &principal {
                if !pv.is_positive() {
                    f.push("principal", "out_of_range", "Enter the investment amount, like 500,000.", json!({}));
                }
            }
            f.enum_opt("safeType", &["post_money"], "Only post-money SAFEs are supported.");
            let cap = f.decimal_opt("valuationCap", is_money, "Enter the post-money valuation cap, like 10m, or leave it blank.");
            if let Some((c, _)) = &cap {
                if !c.is_positive() {
                    f.push("valuationCap", "out_of_range", "Enter the post-money valuation cap, like 10m, or leave it blank.", json!({}));
                }
            }
            let disc = f.decimal_opt("discount", is_ratio, "Enter a discount between 0 and 100%, like 20, or leave it blank.");
            if let Some((d, _)) = &disc {
                if *d >= Q::one() {
                    f.push("discount", "out_of_range", "Enter a discount between 0 and 100%, like 20, or leave it blank.", json!({"min": "0", "max": "1"}));
                }
            }
            if cap.is_none() && disc.is_none() && !f.has_error("valuationCap") && !f.has_error("discount") {
                f.push("valuationCap", "safe_terms_missing", "Add a valuation cap, a discount, or both. An uncapped SAFE with no discount converts at the round price — if that's intended, set Discount to 0.", json!({}));
            }
            if let (Some((c, cs)), Some((pv, ps))) = (&cap, &principal) {
                if c < pv {
                    f.push("valuationCap", "cap_below_principal", format!("The valuation cap ({cs}) is lower than the investment ({ps}). Check both amounts."), json!({"cap": cs, "principal": ps}));
                }
            }
            put(&mut p, "stakeholderId", json!(h));
            put(&mut p, "principal", principal.as_ref().map(|x| json!(x.1)).unwrap_or(Value::Null));
            put(&mut p, "safeType", json!("post_money"));
            put(&mut p, "valuationCap", cap.as_ref().map(|x| json!(x.1)).unwrap_or(Value::Null));
            put(&mut p, "discount", disc.as_ref().map(|x| json!(x.1)).unwrap_or(Value::Null));
            if let Some((pv, _)) = &principal {
                derived.amount = Some(fmt_money(pv));
            }
            if let (Some(h), Some((pv, _))) = (h, principal) {
                op = Some(Op::IssueSafe { holder: h, principal: pv, cap: cap.map(|x| x.0), discount: disc.map(|x| x.0) });
            }
            sid = h;
        }
        "convert" => {
            let safe_id = f.uuid_req("safeId", "Choose the SAFE to convert.");
            let c = class(&mut f, "shareClassId", "Choose the class the SAFE converts into.", &[ClassKind::Preferred], "Choose a preferred class for the conversion.");
            let price = f.decimal_req("roundPricePerShare", is_price, "Enter the round's price per share, like 1.8456.", "Enter the round's price per share, like 1.8456.");
            if let Some((pv, _)) = &price {
                if !pv.is_positive() {
                    f.push("roundPricePerShare", "out_of_range", "Enter the round's price per share, like 1.8456.", json!({}));
                }
            }
            let k = f.int_opt("companyCapitalization", 1, MAX_SAFE_INT, "Enter the company capitalization in shares.");
            let over = f.int_opt("sharesOverride", 1, MAX_SAFE_INT, qty_msg_sh);
            let safe = safe_id.and_then(|s| base.as_ref().and_then(|b| b.safes.get(&s)));
            if safe_id.is_some() && safe.is_none() && !f.has_error("safeId") {
                f.push("safeId", "unknown_ref", "Choose the SAFE to convert.", json!({}));
            }
            if let Some(s) = safe {
                if let Some(conv) = &s.conversion {
                    f.push("safeId", "safe_already_converted", format!("This SAFE was already converted in transaction #{}.", conv.seq), json!({"seq": conv.seq}));
                }
                if s.cap.is_some() && k.is_none() && !f.has_error("companyCapitalization") {
                    f.required("companyCapitalization", "Enter the company capitalization in shares.");
                }
                // Prefill: FD as of the date plus SAFE as-converted estimates (post-money "Company Capitalization").
                if let Some(d) = date {
                    if let Ok(st) = ctx.replay(None, Some(d)) {
                        let ct = captable::build(&st, &ctx.classes, &ctx.engine_holders(), d);
                        let kk = ct.safe_capitalization.map(|x| floor_i64(&x)).unwrap_or(ct.fd);
                        vd.default_company_capitalization = Some(kk);
                    }
                }
                derived.amount = Some(fmt_money(&s.principal));
                sid = Some(s.holder);
                rid = safe_id;
                if let Some((pv, _)) = &price {
                    if pv.is_positive() {
                        let cap_p = match (&s.cap, k) {
                            (Some(cap), Some(k)) => Some(cap / q(k)),
                            _ => None,
                        };
                        let disc_p = s.discount.as_ref().map(|d| pv * (Q::one() - d));
                        let (conv_price, term) = match (&cap_p, &disc_p) {
                            (Some(cp), Some(dp)) if dp < cp => (dp.clone(), "discount"),
                            (Some(cp), _) => (cp.clone(), "cap"),
                            (None, Some(dp)) if s.discount.as_ref().map(|d| d.is_zero()).unwrap_or(true) => (dp.clone(), "round_price"),
                            (None, Some(dp)) => (dp.clone(), "discount"),
                            (None, None) => (pv.clone(), "round_price"),
                        };
                        if conv_price.is_positive() && (s.cap.is_none() || k.is_some()) {
                            let computed = floor_i64(&(&s.principal / &conv_price));
                            let issued = over.unwrap_or(computed);
                            if let Some(o) = over {
                                let dev = ratio(&(q(o) - q(computed)).abs(), &q(computed.max(1)));
                                if dev > Q::new(5.into(), 1000.into()) {
                                    let mut w = FieldError::new(&f.ptr("sharesOverride"), "conversion_override_deviation", format!("This differs from the computed {} shares by {}%. Double-check the conversion terms.", human_shares(computed), tranche_engine::num::fmt_fixed(&(dev.clone() * q(100)), 2)), json!({"computed": computed, "pct": fmt_ratio(&dev)}));
                                    w.severity = Some("warning".into());
                                    f.errs.push(w);
                                }
                            }
                            derived.conversion_price = Some(fmt_price(&conv_price));
                            derived.conversion_term = Some(term.into());
                            derived.computed_shares = Some(computed);
                            derived.shares_issued = Some(issued);
                            derived.quantity_delta = issued;
                            vd.conversion_price = derived.conversion_price.clone();
                            vd.conversion_term = derived.conversion_term.clone();
                            vd.computed_shares = Some(computed);
                            if let Some(c) = c {
                                op = Some(Op::Convert { safe: s.id, class: c, shares: issued, price: conv_price });
                            }
                        }
                    }
                }
            }
            put(&mut p, "safeId", json!(safe_id));
            put(&mut p, "shareClassId", json!(c));
            put(&mut p, "roundPricePerShare", price.as_ref().map(|x| json!(x.1)).unwrap_or(Value::Null));
            put(&mut p, "companyCapitalization", json!(k));
            put(&mut p, "sharesOverride", json!(over));
            cid = c;
        }
        "authorize_pool" => {
            let pool = class(&mut f, "poolClassId", "Choose the option pool.", &[ClassKind::OptionPool], "Choose an option pool class.");
            let qty = f.int_req("quantity", 1, MAX_SAFE_INT, "Enter a whole number of shares, like 500,000.");
            put(&mut p, "poolClassId", json!(pool));
            put(&mut p, "quantity", json!(qty));
            if let (Some(pool), Some(qty)) = (pool, qty) {
                op = Some(Op::AuthorizePool { pool, quantity: qty });
                derived.quantity_delta = qty;
            }
            cid = pool;
        }
        _ => {}
    }

    vd.amount = derived.amount.clone();
    // The applicable limit at the draft's date.
    if let Some(d) = date {
        if let Ok(st) = ctx.replay(None, Some(d)) {
            let idx = ledger::Classes::new(&ctx.classes);
            vd.available = match (tx_type.as_str(), &op) {
                ("issue_shares", _) => cid.and_then(|c| st.authorized_remaining(&idx, c)).map(|n| ("authorized_remaining", n, None)),
                ("grant_options", _) => cid.map(|c| ("pool_available", st.pool(c).available(), None)),
                ("exercise", _) => rid.and_then(|g| st.grants.get(&g)).map(|g| ("exercisable", g.exercisable(d), Some(format!("grant:{}:{}:exercisable", g.id, d)))),
                ("transfer", _) | ("cancel", Some(Op::CancelShares { .. })) => match (sid, cid) {
                    (Some(h), Some(c)) => Some(("holdings", st.holding(h, c), None)),
                    _ => None,
                },
                ("cancel", _) => rid.and_then(|g| st.grants.get(&g)).map(|g| ("grant_outstanding", g.outstanding(), None)),
                _ => None,
            }
            .map(|(kind, n, explain_id)| Available { kind: kind.into(), quantity: n.max(0), as_of: d, explain_id });
        }
    }

    out.errors = f.errs;
    if out.has_errors() {
        out.derived = vd;
        return out;
    }
    let (Some(op), Some(d)) = (op, date) else {
        out.derived = vd;
        return out;
    };
    let tx = Tx { id: new_id, seq: new_seq, date: d, op };
    match ctx.replay(Some(&tx), None) {
        Err(e) if e.tx == new_id => out.errors.push(replay_field_error(&e, prefix)),
        Err(e) => {
            let mut fe = replay_field_error(&e, "");
            fe.seq = Some(e.seq);
            fe.transaction_id = Some(e.tx);
            out.invariant.push(fe);
        }
        Ok(_) => {}
    }
    out.derived = vd;
    if !out.has_errors() && out.invariant.is_empty() {
        out.impact = impact(ctx, &tx, sid, cid, cpid);
    }
    out.draft = Some(Draft {
        tx_type,
        date: d,
        payload: Value::Object(p),
        tx,
        stakeholder_id: sid,
        counterparty_id: cpid,
        share_class_id: cid,
        ref_tx_id: rid,
        certificate_id: cert,
        note,
        derived,
    });
    out
}

fn impact(ctx: &Ctx, tx: &Tx, sid: Option<Uuid>, cid: Option<Uuid>, cpid: Option<Uuid>) -> Option<Impact> {
    let (holder, class) = match &tx.op {
        Op::Transfer { .. } => (cpid?, cid?),
        Op::IssueSafe { .. } | Op::AuthorizePool { .. } => return None,
        _ => (sid?, cid?),
    };
    let before = ctx.replay(None, Some(tx.date)).ok()?;
    let after = ctx.replay(Some(tx), Some(tx.date)).ok()?;
    let holders = ctx.engine_holders();
    let cb = captable::build(&before, &ctx.classes, &holders, tx.date);
    let ca = captable::build(&after, &ctx.classes, &holders, tx.date);
    let pct = |ct: &captable::CapTable| ct.holders.iter().find(|h| h.id == holder).map(|h| h.fd_pct.clone()).unwrap_or_else(Q::zero);
    let is_pool = ctx.class(class).map(|c| c.kind == ClassKind::OptionPool).unwrap_or(false);
    let shares_after = if is_pool {
        after.grants.values().filter(|g| g.holder == holder && g.pool == class).map(|g| g.outstanding()).sum()
    } else {
        after.holding(holder, class)
    };
    let pool_related = matches!(tx.op, Op::Grant { .. } | Op::Exercise { .. } | Op::CancelOptions { .. });
    let (b, a) = (pct(&cb), pct(&ca));
    Some(Impact {
        stakeholder_id: holder,
        share_class_id: class,
        shares_after,
        fd_pct_before: fmt_ratio(&b),
        fd_pct_after: fmt_ratio(&a),
        delta_pp: fmt_ratio(&(&a - &b)),
        pool_available_after: pool_related.then_some(ca.pool_available),
    })
}

/// Field names whose values differ between two payloads (for correction history).
pub fn changed_fields(prev: &Value, next: &Value) -> Vec<crate::dto::ChangedField> {
    let empty = Map::new();
    let a = prev.as_object().unwrap_or(&empty);
    let b = next.as_object().unwrap_or(&empty);
    let mut keys: Vec<&String> = a.keys().chain(b.keys()).collect();
    keys.sort();
    keys.dedup();
    keys.into_iter()
        .filter(|k| a.get(*k).unwrap_or(&Value::Null) != b.get(*k).unwrap_or(&Value::Null))
        .map(|k| crate::dto::ChangedField { field: k.clone(), from: a.get(k).cloned().unwrap_or(Value::Null), to: b.get(k).cloned().unwrap_or(Value::Null) })
        .collect()
}
