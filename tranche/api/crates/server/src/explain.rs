//! `GET /explain?id=` — recompute a server number and return its derivation (F13). Nothing is
//! stored; the id grammar is in the contract.

use axum::extract::{Path, Query, State};
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::Value;
use tranche_engine::captable::{holder_pct_step, CapTable};
use tranche_engine::explain::{Input, Source, Step, Unit, CONV_CENTS, CONV_FD, CONV_PRICE, CONV_RATIO, CONV_SHARES};
use tranche_engine::num::{fmt_money, fmt_price, fmt_ratio, fmt_short, human_money, human_price, human_shares, parse_decimal, q, ratio_i};
use tranche_engine::vesting::months_elapsed;
use uuid::Uuid;

use crate::auth::CurrentUser;
use crate::db::Ledger;
use crate::dto::{ExplainResult, ExplainStep, ExplainTrace, Problem};
use crate::error::{ApiError, ApiResult};
use crate::modeling::{load_scenario, parse_treatment, run};
use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct ExplainQuery {
    pub id: Option<String>,
}

fn unit_str(u: Unit) -> &'static str {
    match u {
        Unit::Shares => "shares",
        Unit::Money => "money",
        Unit::Price => "price",
        Unit::Ratio => "ratio",
    }
}

struct Trace {
    title: String,
    context: String,
    formula: String,
    steps: Vec<Step>,
    conventions: Vec<&'static str>,
    sources: Vec<Source>,
    stale: bool,
}

impl Trace {
    fn into_dto(self, id: &str) -> ApiResult<ExplainTrace> {
        let last = self.steps.last().ok_or_else(ApiError::not_found)?;
        Ok(ExplainTrace {
            explain_id: id.to_string(),
            title: self.title,
            context: self.context,
            result: ExplainResult { value: last.value.clone(), unit: unit_str(last.unit).into() },
            formula: self.formula,
            inputs: vec![],
            steps: self.steps.into_iter().map(ExplainStep::from).collect(),
            conventions: self.conventions.into_iter().map(str::to_string).collect(),
            sources: self.sources.into_iter().map(Into::into).collect(),
            stale: self.stale,
        })
    }
}

fn date(s: &str) -> ApiResult<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").map_err(|_| ApiError::not_found())
}
fn uuid(s: &str) -> ApiResult<Uuid> {
    Uuid::parse_str(s).map_err(|_| ApiError::not_found())
}
fn ctx_line(d: NaiveDate, basis: &str) -> String {
    format!("As of {} · {basis}", d.format("%-d %b %Y"))
}
fn ct_source(l: &Ledger, d: NaiveDate) -> Source {
    Source::captable(format!("Cap table as of {d} (ledger v{})", l.company.ledger_version))
}

fn total_steps(ct: &CapTable) -> Vec<Step> {
    let os_inputs = ct.classes.iter().filter(|c| c.as_converted > 0).map(|c| Input::src(format!("{} (as-converted)", c.name), c.as_converted.to_string(), Source::share_class(c.id.to_string(), c.name.clone()))).collect();
    vec![
        Step::new("os_total", "Outstanding shares", "OS = Σ issued shares, preferred as-converted", human_shares(ct.os), os_inputs, ct.os.to_string(), Unit::Shares),
        Step::new("options_total", "Options outstanding", "G = granted − exercised − cancelled", human_shares(ct.options_outstanding), vec![], ct.options_outstanding.to_string(), Unit::Shares),
        Step::new("pool_total", "Unallocated pool", "P = authorized pool − granted + returned", human_shares(ct.pool_available), vec![], ct.pool_available.to_string(), Unit::Shares),
        Step::new(
            "fd_total",
            "Fully diluted shares",
            "FD = OS + G + P",
            format!("{} + {} + {} = {}", human_shares(ct.os), human_shares(ct.options_outstanding), human_shares(ct.pool_available), human_shares(ct.fd)),
            vec![Input::step("OS", ct.os.to_string(), "os_total"), Input::step("G", ct.options_outstanding.to_string(), "options_total"), Input::step("P", ct.pool_available.to_string(), "pool_total")],
            ct.fd.to_string(),
            Unit::Shares,
        ),
    ]
}

fn captable_trace(l: &Ledger, parts: &[&str]) -> ApiResult<Trace> {
    let d = date(parts.get(1).ok_or_else(ApiError::not_found)?)?;
    let (st, ct) = l.project(d)?;
    let mut steps = total_steps(&ct);
    let conv = vec![CONV_RATIO, CONV_FD];
    let src = vec![ct_source(l, d)];
    let t = |title: String, basis: &str, formula: &str, steps: Vec<Step>| Trace { title, context: ctx_line(d, basis), formula: formula.into(), steps, conventions: conv.clone(), sources: src.clone(), stale: false };
    match parts.get(2).copied() {
        Some("total") => {
            let metric = *parts.get(3).ok_or_else(ApiError::not_found)?;
            let (keep, title) = match metric {
                "fdShares" => ("fd_total", "Fully diluted shares"),
                "osShares" => ("os_total", "Outstanding shares"),
                "poolAvailable" => ("pool_total", "Option pool available"),
                "optionsOutstanding" => ("options_total", "Options outstanding"),
                _ => return Err(ApiError::not_found()),
            };
            if keep != "fd_total" {
                steps.retain(|s| s.id == keep);
            }
            let formula = steps.last().map(|s| s.formula.clone()).unwrap_or_default();
            Ok(t(title.into(), "Fully diluted", &formula, steps))
        }
        Some("holder") => {
            let hid = uuid(parts.get(3).ok_or_else(ApiError::not_found)?)?;
            let metric = *parts.get(4).ok_or_else(ApiError::not_found)?;
            let h = ct.holders.iter().find(|h| h.id == hid).ok_or_else(ApiError::not_found)?;
            let lot_inputs: Vec<Input> = l
                .active()
                .filter(|r| r.effective_date <= d && (r.stakeholder_id == Some(hid) || r.counterparty_id == Some(hid)))
                .map(|r| Input::src(format!("#{} {}", r.seq, r.tx_type), r.derived.get("quantityDelta").and_then(Value::as_i64).unwrap_or(0).to_string(), Source::transaction(r.id.to_string(), r.seq, format!("#{} {} · {}", r.seq, r.tx_type, r.effective_date))))
                .collect();
            let shares_step = Step::new(
                "holder_fd_shares",
                format!("{} FD shares", h.name),
                "holder FD = holder shares (as-converted) + holder options outstanding",
                format!("{} + {} = {}", human_shares(h.os), human_shares(h.options_outstanding), human_shares(h.fd)),
                lot_inputs.clone(),
                h.fd.to_string(),
                Unit::Shares,
            );
            match metric {
                "fdShares" => Ok(t(format!("Fully diluted shares — {}", h.name), "Fully diluted", "holder FD = shares + options outstanding", vec![shares_step])),
                "osShares" => Ok(t(format!("Outstanding shares — {}", h.name), "Outstanding", "holder OS = Σ shares, preferred as-converted", vec![Step::new("holder_os_shares", format!("{} outstanding shares", h.name), "Σ holdings as-converted", human_shares(h.os), lot_inputs, h.os.to_string(), Unit::Shares)])),
                "fdPct" => {
                    let mut s = steps;
                    let mut step = holder_pct_step(&h.name, h.fd, ct.fd, "fd");
                    step.inputs[0].step_ref = Some("holder_fd_shares".into());
                    s.push(shares_step);
                    s.push(step);
                    Ok(t(format!("Fully diluted ownership — {}", h.name), "Fully diluted", "FD % = (holder shares + holder options outstanding) ÷ FD shares", s))
                }
                "osPct" => {
                    let mut s: Vec<Step> = steps.into_iter().filter(|x| x.id == "os_total").collect();
                    s.push(holder_pct_step(&h.name, h.os, ct.os, "os"));
                    Ok(t(format!("Outstanding ownership — {}", h.name), "Outstanding", "OS % = holder outstanding shares ÷ outstanding shares", s))
                }
                "safeEstimate" => {
                    let k = ct.safe_capitalization.clone().ok_or_else(ApiError::not_found)?;
                    let step = Step::new(
                        "holder_safe_estimate",
                        format!("{} SAFE as-converted estimate", h.name),
                        "estimate = Σ floor(fᵢ × K), K = FD ÷ (1 − Σ f) over capped SAFEs; never in FD",
                        format!("principal {} → {} shares (K = {})", human_money(&h.safe_principal), human_shares(h.safe_estimate), fmt_short(&k, 6)),
                        vec![Input::step("FD shares", ct.fd.to_string(), "fd_total"), Input::new("K", fmt_short(&k, 6))],
                        h.safe_estimate.to_string(),
                        Unit::Shares,
                    );
                    let mut s: Vec<Step> = steps;
                    s.push(step);
                    Ok(t(format!("SAFE estimate — {}", h.name), "SAFE as-converted estimate", "floor(fᵢ × FD ÷ (1 − Σ f))", s))
                }
                _ => Err(ApiError::not_found()),
            }
        }
        Some("class") => {
            let cid = uuid(parts.get(3).ok_or_else(ApiError::not_found)?)?;
            let metric = *parts.get(4).ok_or_else(ApiError::not_found)?;
            let c = ct.classes.iter().find(|c| c.id == cid).ok_or_else(ApiError::not_found)?;
            let fd_step = Step::new(
                "class_fd_shares",
                format!("{} FD shares", c.name),
                "class FD = as-converted issued + options outstanding + pool available",
                format!("{} + {} + {} = {}", human_shares(c.as_converted), human_shares(c.options_outstanding), human_shares(c.pool_available), human_shares(c.fd)),
                vec![],
                c.fd.to_string(),
                Unit::Shares,
            );
            match metric {
                "fdShares" => Ok(t(format!("Fully diluted shares — {}", c.name), "Fully diluted", "class FD shares", vec![fd_step])),
                "fdPct" => {
                    let v = ratio_i(c.fd, ct.fd);
                    let mut s = steps;
                    s.push(fd_step);
                    s.push(Step::new("class_fd_pct", format!("{} share of FD", c.name), "class FD shares ÷ FD shares", format!("{} ÷ {} = {}", human_shares(c.fd), human_shares(ct.fd), fmt_ratio(&v)), vec![Input::step("Class FD", c.fd.to_string(), "class_fd_shares"), Input::step("FD shares", ct.fd.to_string(), "fd_total")], fmt_ratio(&v), Unit::Ratio));
                    Ok(t(format!("Fully diluted ownership — {}", c.name), "Fully diluted", "class FD ÷ FD", s))
                }
                "osPct" => {
                    let v = ratio_i(c.as_converted, ct.os);
                    let s = vec![
                        steps.remove(0),
                        Step::new("class_os_pct", format!("{} share of outstanding", c.name), "class as-converted ÷ OS", format!("{} ÷ {} = {}", human_shares(c.as_converted), human_shares(ct.os), fmt_ratio(&v)), vec![Input::step("OS", ct.os.to_string(), "os_total")], fmt_ratio(&v), Unit::Ratio),
                    ];
                    Ok(t(format!("Outstanding ownership — {}", c.name), "Outstanding", "class as-converted ÷ OS", s))
                }
                "liquidationPreference" => {
                    let def = l.defs.iter().find(|x| x.id == cid).ok_or_else(ApiError::not_found)?;
                    let oip = def.oip.clone().unwrap_or_default();
                    let s = Step::new(
                        "class_lp",
                        format!("{} liquidation preference", c.name),
                        "LP = shares × original issue price × multiple",
                        format!("{} × {} × {} = {}", human_shares(c.issued), human_price(&oip), fmt_short(&def.mult(), 6), human_money(&c.liquidation_preference)),
                        vec![Input::new("Shares", c.issued.to_string()), Input::src("OIP", fmt_price(&oip), Source::share_class(cid.to_string(), c.name.clone())), Input::new("Multiple", fmt_short(&def.mult(), 6))],
                        fmt_money(&c.liquidation_preference),
                        Unit::Money,
                    );
                    Ok(Trace { title: format!("Liquidation preference — {}", c.name), context: ctx_line(d, "Preference"), formula: "LP = shares × OIP × multiple".into(), steps: vec![s], conventions: vec![CONV_RATIO], sources: src.clone(), stale: false })
                }
                _ => Err(ApiError::not_found()),
            }
        }
        Some("group") => {
            let key = *parts.get(3).ok_or_else(ApiError::not_found)?;
            let metric = *parts.get(4).ok_or_else(ApiError::not_found)?;
            let g = ct.groups.iter().find(|g| g.group.as_str() == key).ok_or_else(ApiError::not_found)?;
            let (n, total, label, basis) = match metric {
                "fdPct" => (g.fd, ct.fd, "FD shares", "Fully diluted"),
                "osPct" => (g.os, ct.os, "Outstanding shares", "Outstanding"),
                _ => return Err(ApiError::not_found()),
            };
            let v = ratio_i(n, total);
            let mut s = steps;
            s.push(Step::new("group_pct", format!("{key} share"), format!("group shares ÷ {label}"), format!("{} ÷ {} = {}", human_shares(n), human_shares(total), fmt_ratio(&v)), vec![Input::new("Group shares", n.to_string()), Input::new(label, total.to_string())], fmt_ratio(&v), Unit::Ratio));
            Ok(t(format!("Group ownership — {key}"), basis, "group shares ÷ total", s))
        }
        Some("lastPricePerShare") => {
            let p = st.last_priced.as_ref().ok_or_else(ApiError::not_found)?;
            let row = l.row(p.tx);
            let s = Step::new(
                "last_pps",
                "Last price per share",
                "Price of the latest priced preferred issuance on or before the as-of date",
                format!("{} on {} = {}", l.class_name(p.class), p.date, human_price(&p.price)),
                vec![Input::src("Price per share", fmt_price(&p.price), Source::transaction(p.tx.to_string(), p.seq, format!("#{} Issue shares · {}", row.map(|r| r.seq).unwrap_or(p.seq), p.date)))],
                fmt_price(&p.price),
                Unit::Price,
            );
            Ok(Trace { title: "Last price per share".into(), context: ctx_line(d, "Priced rounds"), formula: "latest preferred issuance price".into(), steps: vec![s], conventions: vec![CONV_PRICE], sources: src.clone(), stale: false })
        }
        _ => Err(ApiError::not_found()),
    }
}

async fn trace_for(st: &AppState, cid: Uuid, id: &str) -> ApiResult<Trace> {
    let parts: Vec<&str> = id.split(':').collect();
    let mut conn = st.pool.acquire().await?;
    let l = Ledger::load_id(&mut conn, cid).await?;
    match parts.first().copied() {
        Some("captable") => captable_trace(&l, &parts),
        Some("stakeholder") if parts.len() == 4 && parts[3] == "illustrativeValue" => {
            let hid = uuid(parts[1])?;
            let d = date(parts[2])?;
            let (st_, ct) = l.project(d)?;
            let h = ct.holders.iter().find(|h| h.id == hid).ok_or_else(ApiError::not_found)?;
            let p = st_.last_priced.as_ref().ok_or_else(ApiError::not_found)?;
            let v = q(h.fd) * &p.price;
            let s = Step::new(
                "illustrative_value",
                format!("{} illustrative value", h.name),
                "FD shares × last price per share (illustrative, not a valuation)",
                format!("{} × {} = {}", human_shares(h.fd), human_price(&p.price), human_money(&v)),
                vec![Input::new("FD shares", h.fd.to_string()), Input::src("Last PPS", fmt_price(&p.price), Source::transaction(p.tx.to_string(), p.seq, format!("#{} · {}", p.seq, p.date)))],
                fmt_money(&v),
                Unit::Money,
            );
            Ok(Trace { title: format!("Illustrative value — {}", h.name), context: ctx_line(d, "Illustrative"), formula: "FD shares × last PPS".into(), steps: vec![s], conventions: vec![CONV_PRICE], sources: vec![ct_source(&l, d)], stale: false })
        }
        Some("grant") if parts.len() == 4 => {
            let gid = uuid(parts[1])?;
            let d = date(parts[2])?;
            let stt = l.state(d)?;
            let g = stt.grants.get(&gid).ok_or_else(ApiError::not_found)?;
            let m = months_elapsed(g.terms.start, d);
            let vested = g.vested(d);
            let vest = Step::new(
                "vested",
                "Vested (cumulative)",
                "m = whole months since vesting start; 0 before the cliff; else floor(Q × floor(min(m, M) ÷ f) × f ÷ M)",
                format!("m = {m}, cliff {}, M = {}, f = {} → floor({} × {} ÷ {}) = {}", g.terms.cliff, g.terms.months, g.terms.frequency, human_shares(g.quantity), (m.clamp(0, g.terms.months as i64) / g.terms.frequency.max(1) as i64) * g.terms.frequency.max(1) as i64, g.terms.months, human_shares(vested)),
                vec![Input::src("Quantity", g.quantity.to_string(), Source::transaction(g.id.to_string(), g.seq, format!("#{} Grant options · {}", g.seq, g.date))), Input::new("Months elapsed", m.to_string())],
                vested.to_string(),
                Unit::Shares,
            );
            let mut steps = vec![vest];
            let title = match parts[3] {
                "vested" => "Vested options",
                "exercisable" => {
                    let ex = g.exercisable(d);
                    steps.push(Step::new(
                        "exercisable",
                        "Exercisable",
                        "vested − exercised (bounded by outstanding; 0 after expiration)",
                        format!("{} − {} = {}", human_shares(vested), human_shares(g.exercised), human_shares(ex)),
                        vec![Input::step("Vested", vested.to_string(), "vested"), Input::new("Exercised", g.exercised.to_string())],
                        ex.to_string(),
                        Unit::Shares,
                    ));
                    "Exercisable options"
                }
                _ => return Err(ApiError::not_found()),
            };
            Ok(Trace { title: format!("{title} — {}", l.holder_name(g.holder)), context: ctx_line(d, "Vesting"), formula: "cliff + periodic vesting".into(), steps, conventions: vec!["Vesting uses the floor of the cumulative amount; the last period absorbs the remainder."], sources: vec![ct_source(&l, d)], stale: false })
        }
        Some("safe") if parts.len() == 4 && parts[3] == "estimate" => {
            let sid = uuid(parts[1])?;
            let d = date(parts[2])?;
            let (_, ct) = l.project(d)?;
            let e = ct.safe_estimates.get(&sid).ok_or_else(ApiError::not_found)?;
            let k = ct.safe_capitalization.clone().ok_or_else(ApiError::not_found)?;
            let mut steps = total_steps(&ct);
            steps.push(Step::new("safe_estimate", "SAFE as-converted estimate", "fᵢ = principal ÷ cap; K = FD ÷ (1 − Σ f); estimate = floor(fᵢ × K)", format!("f = {}, K = {} → {}", fmt_ratio(&e.ownership), fmt_short(&k, 6), human_shares(e.shares)), vec![Input::step("FD shares", ct.fd.to_string(), "fd_total"), Input::new("f", fmt_ratio(&e.ownership))], e.shares.to_string(), Unit::Shares));
            Ok(Trace { title: "SAFE as-converted estimate".into(), context: ctx_line(d, "Estimate, not in FD"), formula: "floor(f × FD ÷ (1 − Σ f))".into(), steps, conventions: vec![CONV_FD, CONV_SHARES], sources: vec![ct_source(&l, d)], stale: false })
        }
        Some("tx") if parts.len() == 3 => {
            let tid = uuid(parts[1])?;
            let r = l.row(tid).ok_or_else(ApiError::not_found)?;
            let p = &r.payload;
            let g = |k: &str| r.derived.get(k).cloned().unwrap_or(Value::Null);
            let src = Source::transaction(r.id.to_string(), r.seq, format!("#{} {} · {}", r.seq, r.tx_type, r.effective_date));
            let step = match parts[2] {
                "conversionPrice" => {
                    let v = g("conversionPrice").as_str().map(str::to_string).ok_or_else(ApiError::not_found)?;
                    Step::new("conversion_price", "Conversion price", "q = min(cap ÷ company capitalization, round price × (1 − discount))", format!("{} ({})", v, g("conversionTerm").as_str().unwrap_or("")), vec![Input::src("Round price", p.get("roundPricePerShare").and_then(Value::as_str).unwrap_or("").to_string(), src.clone()), Input::new("Company capitalization", p.get("companyCapitalization").map(|x| x.to_string()).unwrap_or_default())], v, Unit::Price)
                }
                "shares" => {
                    let v = g("sharesIssued").as_i64().or_else(|| p.get("quantity").and_then(Value::as_i64)).ok_or_else(ApiError::not_found)?;
                    Step::new("shares", "Shares", if r.tx_type == "convert" { "floor(principal ÷ conversion price), or the override from the closing documents" } else { "quantity" }, human_shares(v), vec![Input::src("Transaction", r.seq.to_string(), src.clone())], v.to_string(), Unit::Shares)
                }
                "consideration" => {
                    let v = g("amount").as_str().map(str::to_string).ok_or_else(ApiError::not_found)?;
                    Step::new("consideration", "Consideration", "quantity × price (exercise: × strike; SAFE: principal)", parse_decimal(&v).map(|x| human_money(&x)).unwrap_or(v.clone()), vec![Input::src("Transaction", r.seq.to_string(), src.clone())], v, Unit::Money)
                }
                _ => return Err(ApiError::not_found()),
            };
            Ok(Trace { title: format!("Transaction #{} — {}", r.seq, step.label), context: format!("Stored at write time · {}", r.effective_date), formula: step.formula.clone(), steps: vec![step], conventions: vec![CONV_PRICE, CONV_SHARES], sources: vec![src], stale: r.status != "active" })
        }
        Some("scenario") if parts.len() == 3 => {
            let sid = uuid(parts[1])?;
            let s = load_scenario(&mut conn, cid, sid).await?;
            let res = s.result_dto().ok_or_else(ApiError::not_found)?;
            let want = parts[2];
            let idx = res.trace.iter().position(|x| x.id == want).ok_or_else(ApiError::not_found)?;
            // Include the steps this one references (one level), then the step itself.
            let refs: Vec<String> = res.trace[idx].inputs.iter().filter_map(|i| i.step_ref.clone()).collect();
            let mut steps: Vec<Step> = res
                .trace
                .iter()
                .filter(|x| refs.contains(&x.id))
                .chain(std::iter::once(&res.trace[idx]))
                .map(|x| Step::new(x.id.clone(), x.label.clone(), x.formula.clone(), x.substituted.clone(), x.inputs.iter().map(|i| Input { name: i.name.clone(), value: i.value.clone(), step_ref: i.step_ref.clone(), source: None }).collect(), x.value.clone(), match x.unit.as_str() { "shares" => Unit::Shares, "money" => Unit::Money, "price" => Unit::Price, _ => Unit::Ratio }))
                .collect();
            if steps.is_empty() {
                return Err(ApiError::not_found());
            }
            let title = steps.last().map(|x| x.label.clone()).unwrap_or_default();
            steps.dedup_by(|a, b| a.id == b.id);
            Ok(Trace { title: format!("{title} — {}", s.name), context: format!("Saved scenario · base {}", s.base_as_of), formula: res.trace[idx].formula.clone(), steps, conventions: vec![CONV_PRICE, CONV_SHARES, CONV_RATIO], sources: vec![Source { kind: "scenario_input".into(), id: Some(s.id.to_string()), label: s.name.clone(), ..Default::default() }], stale: s.stale() })
        }
        Some("waterfall") if parts.len() == 6 => {
            let (scenario, as_of) = basis(parts[1])?;
            let exit = parse_decimal(parts[2]).ok_or_else(ApiError::not_found)?;
            let expenses = parse_decimal(parts[3]).ok_or_else(ApiError::not_found)?;
            let treat = parse_treatment(Some(parts[4])).map_err(|_| ApiError::not_found())?;
            let (_, w, _) = run(&mut conn, cid, scenario, as_of, &exit, &expenses, treat).await?;
            let step = w.steps.iter().find(|s| s.id == parts[5]).cloned().ok_or_else(ApiError::not_found)?;
            let v = w.steps.iter().find(|s| s.id == "common_value_per_share").cloned();
            let mut steps: Vec<Step> = v.into_iter().filter(|x| x.id != step.id).collect();
            steps.push(step);
            Ok(Trace { title: steps.last().map(|s| s.label.clone()).unwrap_or_default(), context: format!("Exit at {} · net {}", human_money(&exit), human_money(&(&exit - &expenses))), formula: steps.last().map(|s| s.formula.clone()).unwrap_or_default(), steps, conventions: vec![CONV_CENTS, CONV_PRICE], sources: vec![ct_source(&l, as_of)], stale: false })
        }
        Some("breakpoint") if parts.len() == 4 => {
            let (scenario, as_of) = basis(parts[1])?;
            let treat = parse_treatment(Some(parts[2])).map_err(|_| ApiError::not_found())?;
            let index: usize = parts[3].parse().map_err(|_| ApiError::not_found())?;
            let zero = q(0);
            let (_, _, bps) = run(&mut conn, cid, scenario, as_of, &zero, &zero, treat).await?;
            let b = bps.get(index).ok_or_else(ApiError::not_found)?;
            let s = Step::new(
                format!("breakpoint_{index}"),
                b.labels.join("; "),
                "Exit value where a payout slope changes: a preference-stack total or E(κ) at a conversion / cap / strike kink",
                format!("v = {} → E = {}", human_price(&b.v), human_money(&b.e)),
                vec![Input::new("Common value per share", fmt_price(&b.v))],
                fmt_money(&b.e),
                Unit::Money,
            );
            Ok(Trace { title: format!("Breakpoint {index}"), context: "Exit waterfall breakpoints".into(), formula: s.formula.clone(), steps: vec![s], conventions: vec![CONV_PRICE], sources: vec![ct_source(&l, as_of)], stale: false })
        }
        _ => Err(ApiError::not_found()),
    }
}

fn basis(s: &str) -> ApiResult<(Option<Uuid>, NaiveDate)> {
    if let Some(d) = s.strip_prefix("current@") {
        Ok((None, date(d)?))
    } else {
        Ok((Some(uuid(s)?), crate::db::today()))
    }
}

#[utoipa::path(get, path = "/companies/{companyId}/explain", tag = "Explain", operation_id = "getExplanation",
    params(("companyId" = Uuid, Path,), ("id" = String, Query,)),
    responses((status = 200, body = ExplainTrace), (status = 400, body = Problem), (status = 404, body = Problem)))]
pub async fn explain(State(st): State<AppState>, _u: CurrentUser, Path(cid): Path<Uuid>, Query(qs): Query<ExplainQuery>) -> ApiResult<axum::Json<ExplainTrace>> {
    let id = qs.id.filter(|s| !s.is_empty()).ok_or_else(|| ApiError::bad_request("`id` is required."))?;
    if id.len() > 300 {
        return Err(ApiError::bad_request("`id` is limited to 300 characters."));
    }
    let t = trace_for(&st, cid, &id).await?;
    Ok(axum::Json(t.into_dto(&id)?))
}
