//! Round scenarios (F10, F11) and the exit waterfall (F12).

use std::collections::{BTreeMap, HashMap};

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::Response;
use chrono::{NaiveDate, Utc};
use num_traits::{One, Signed, Zero};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::PgConnection;
use tranche_engine::captable::Group;
use tranche_engine::explain::SAFE_EXIT_NOTE;
use tranche_engine::ledger::{ClassKind, Participation as EPart};
use tranche_engine::num::{floor_i64, fmt_money, fmt_price, fmt_ratio, parse_decimal, q, ratio, Q};
use tranche_engine::round::{self, BaseRow, InvestorIn, PoolIn, PoolMode, RoundIn, RoundOut, SafeIn, Sizing};
use tranche_engine::waterfall::{self, cents_str, CommonClass, OptionLot, Part, PrefClass, WInput, WOut};
use uuid::Uuid;

use crate::auth::CurrentUser;
use crate::db::{self, today, Ledger};
use crate::dto::*;
use crate::error::{ApiError, ApiResult};
use crate::http::{if_match, is_money, is_ratio, json_with, optional_json, query_date, query_uuid, ApiJson, Fields, MAX_SAFE_INT};
use crate::AppState;

// ------------------------------------------------------------------ inputs

/// Validated round inputs.
#[derive(Debug, Clone)]
pub struct Inputs {
    pub dto: RoundInputs,
    pub pre_money: Q,
    pub investors: Vec<(String, Option<Uuid>, String, Q)>,
    pub multiple: Q,
    pub participation: String,
    pub cap: Option<Q>,
    pub ratio: Q,
}

/// Validates `RoundInputs` against the ledger (pointers under `prefix`).
pub fn parse_inputs(v: &Value, prefix: &str, l: &Ledger) -> Result<Inputs, Vec<FieldError>> {
    let mut f = Fields::new(v, prefix);
    if !v.is_object() {
        f.push("", "required", "Send the round inputs.", json!({}));
        return Err(f.errs);
    }
    let pre = f.decimal_req("preMoney", is_money, "Enter a pre-money valuation like 10,000,000.", "Enter a pre-money valuation like 10,000,000.");
    if pre.as_ref().is_some_and(|p| !p.0.is_positive()) {
        f.push("preMoney", "out_of_range", "Enter a pre-money valuation greater than 0.", json!({}));
    }
    let mut investors = Vec::new();
    let mut inv_dto = Vec::new();
    match v.get("investors").and_then(Value::as_array) {
        None => f.required("investors", "Add at least one investor."),
        Some(a) if a.is_empty() => f.push("investors", "out_of_range", "Add at least one investor.", json!({"min": 1})),
        Some(a) => {
            let mut seen_rows = Vec::new();
            let mut seen_holders: Vec<String> = Vec::new();
            for (i, inv) in a.iter().enumerate() {
                let mut g = Fields::new(inv, &format!("{prefix}/investors/{i}"));
                let row_id = match inv.get("rowId").and_then(Value::as_str) {
                    Some(s) if !s.is_empty() && s.len() <= 12 && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()) => Some(s.to_string()),
                    Some(_) => {
                        g.push("rowId", "invalid_format", "Row ids are 1–12 lowercase letters or digits.", json!({}));
                        None
                    }
                    None => {
                        g.required("rowId", "Row ids are 1–12 lowercase letters or digits.");
                        None
                    }
                };
                let sid = g.uuid_opt("stakeholderId", "Choose an existing stakeholder or enter a new name.");
                if let Some(s) = sid {
                    if l.holder(s).is_none() {
                        g.push("stakeholderId", "unknown_stakeholder", "That stakeholder doesn't exist in this company.", json!({}));
                    }
                }
                let name = g.str_req("name", 160, "Enter the investor's name.", "Keep the name under 160 characters.");
                let amount = g.decimal_req("amount", is_money, "Enter an amount like 2,000,000.", "Enter an amount like 2,000,000.");
                if amount.as_ref().is_some_and(|a| !a.0.is_positive()) {
                    g.push("amount", "out_of_range", "Enter an amount greater than 0.", json!({}));
                }
                if let Some(r) = &row_id {
                    if seen_rows.contains(r) {
                        g.push("rowId", "duplicate_investor", "Each investor row needs a unique id.", json!({}));
                    }
                    seen_rows.push(r.clone());
                }
                let hkey = sid.map(|s| s.to_string()).or_else(|| name.as_ref().map(|n| n.to_lowercase()));
                if let Some(k) = hkey {
                    if seen_holders.contains(&k) {
                        g.push("name", "duplicate_investor", "This investor is already in the round. Combine the amounts into one row.", json!({"name": name}));
                    }
                    seen_holders.push(k);
                }
                f.errs.extend(g.errs);
                if let (Some(r), Some(n), Some((a, s))) = (row_id, name, amount) {
                    inv_dto.push(RoundInvestorInput { row_id: r.clone(), stakeholder_id: sid, name: n.clone(), amount: s });
                    investors.push((r, sid, n, a));
                }
            }
        }
    }
    let nc_val = v.get("newClass").cloned().unwrap_or(Value::Null);
    let mut g = Fields::new(&nc_val, &format!("{prefix}/newClass"));
    if nc_val.is_null() {
        f.required("newClass", "Describe the new share class.");
    }
    let nc_name = g.str_req("name", 60, "Enter the new class name.", "Keep the class name under 60 characters.");
    let mode_s = g.enum_req("seniorityMode", &["senior", "pari_passu"], "Choose senior or pari passu.");
    let mult = g.decimal_req("liquidationMultiple", is_ratio, "Enter a multiple like 1.", "Enter a multiple like 1.");
    if mult.as_ref().is_some_and(|m| m.0 > q(10)) {
        g.push("liquidationMultiple", "out_of_range", "Enter a multiple between 0 and 10.", json!({"max": 10}));
    }
    let part = g.enum_req("participation", &["none", "full", "capped"], "Choose a participation type.");
    let cap = g.decimal_opt("participationCapMultiple", is_ratio, "Enter a cap multiple like 3.");
    if part.as_deref() == Some("capped") {
        match (&cap, &mult) {
            (None, _) if !g.has_error("participationCapMultiple") => g.required("participationCapMultiple", "Enter the participation cap multiple, like 3."),
            (Some(c), Some(m)) if c.0 <= m.0 || c.0 > q(20) => g.push("participationCapMultiple", "participation_cap_too_low", "The cap must be above the liquidation multiple (and at most 20×).", json!({})),
            _ => {}
        }
    }
    let ratio_v = g.decimal_req("conversionRatio", is_ratio, "Enter a conversion ratio like 1.", "Enter a conversion ratio like 1.");
    if ratio_v.as_ref().is_some_and(|r| !r.0.is_positive()) {
        g.push("conversionRatio", "out_of_range", "Enter a conversion ratio greater than 0.", json!({}));
    }
    if !nc_val.is_null() {
        f.errs.extend(g.errs);
    }
    let pool_val = v.get("pool").cloned().unwrap_or(Value::Null);
    let mut h = Fields::new(&pool_val, &format!("{prefix}/pool"));
    if pool_val.is_null() {
        f.required("pool", "Choose how the option pool is handled.");
    }
    let pmode = h.enum_req("mode", &["pre", "post", "none"], "Choose pre-money, post-money or no top-up.");
    let sizing = h.enum_req("sizing", &["target", "exact"], "Choose a target % or exact shares.");
    let target = h.decimal_opt("targetAvailable", is_ratio, "Enter a target between 0% and 50%.");
    let exact = h.int_opt("exactShares", 0, MAX_SAFE_INT, "Enter a whole number of shares, like 250,000.");
    let pool_cls = h.uuid_opt("poolClassId", "Choose an option pool.");
    if pmode.as_deref() != Some("none") {
        match sizing.as_deref() {
            Some("target") => match &target {
                None if !h.has_error("targetAvailable") => h.required("targetAvailable", "Enter a target between 0% and 50%."),
                Some(t) if t.0 > Q::new(1.into(), 2.into()) => h.push("targetAvailable", "out_of_range", "Enter a target between 0% and 50%.", json!({"min": "0", "max": "0.5"})),
                _ => {}
            },
            Some("exact") if exact.is_none() && !h.has_error("exactShares") => h.required("exactShares", "Enter a whole number of shares, like 250,000."),
            _ => {}
        }
    }
    if let Some(p) = pool_cls {
        if l.class(p).map(|c| c.kind != "option_pool").unwrap_or(true) {
            h.push("poolClassId", "unknown_share_class", "Choose an option pool of this company.", json!({}));
        }
    }
    if !pool_val.is_null() {
        f.errs.extend(h.errs);
    }
    let mut safes = Vec::new();
    match v.get("safes") {
        None | Some(Value::Null) => f.required("safes", "List the outstanding SAFEs with their include flag."),
        Some(Value::Array(a)) => {
            let known: Vec<Uuid> = l.active().filter(|r| r.tx_type == "issue_safe").map(|r| r.id).collect();
            for (i, s) in a.iter().enumerate() {
                let mut g = Fields::new(s, &format!("{prefix}/safes/{i}"));
                let id = g.uuid_req("safeId", "Choose a SAFE.");
                let inc = g.bool_opt("include");
                if inc.is_none() && !g.has_error("include") {
                    g.required("include", "Choose whether the SAFE converts.");
                }
                if id.is_some_and(|id| !known.contains(&id)) {
                    g.push("safeId", "unknown_ref", "That SAFE doesn't exist in this company.", json!({}));
                }
                f.errs.extend(g.errs);
                if let (Some(id), Some(inc)) = (id, inc) {
                    safes.push(RoundSafeInclude { safe_id: id, include: inc });
                }
            }
        }
        Some(_) => f.push("safes", "invalid_format", "Send the SAFEs as a list.", json!({})),
    }
    if !f.errs.is_empty() {
        return Err(f.errs);
    }
    let (Some((pre_q, pre_s)), Some(nc_name), Some(mode_s), Some((mult_q, mult_s)), Some(part), Some((ratio_q, ratio_s)), Some(pmode), Some(sizing)) = (pre, nc_name, mode_s, mult, part, ratio_v, pmode, sizing) else {
        return Err(vec![FieldError::new(prefix, "required", "Complete the round inputs.", json!({}))]);
    };
    let cap = if part == "capped" { cap } else { None };
    let dto = RoundInputs {
        pre_money: fmt_money(&pre_q),
        investors: inv_dto.into_iter().map(|mut i| {
            i.amount = parse_decimal(&i.amount).map(|a| fmt_money(&a)).unwrap_or(i.amount);
            i
        }).collect(),
        new_class: RoundNewClass {
            name: nc_name,
            seniority_mode: mode_s,
            liquidation_multiple: mult_s,
            participation: part.clone(),
            participation_cap_multiple: cap.as_ref().map(|c| c.1.clone()),
            conversion_ratio: ratio_s,
        },
        pool: RoundPool { mode: pmode, sizing, target_available: target.map(|t| t.1), exact_shares: exact, pool_class_id: pool_cls },
        safes,
    };
    let _ = pre_s;
    Ok(Inputs { dto, pre_money: pre_q, investors, multiple: mult_q, participation: part, cap: cap.map(|c| c.0), ratio: ratio_q })
}

/// Rebuilds `Inputs` from a stored DTO (already validated at save time).
pub fn inputs_from_dto(dto: &RoundInputs) -> Option<Inputs> {
    Some(Inputs {
        pre_money: parse_decimal(&dto.pre_money)?,
        investors: dto.investors.iter().map(|i| Some((i.row_id.clone(), i.stakeholder_id, i.name.clone(), parse_decimal(&i.amount)?))).collect::<Option<Vec<_>>>()?,
        multiple: parse_decimal(&dto.new_class.liquidation_multiple)?,
        participation: dto.new_class.participation.clone(),
        cap: dto.new_class.participation_cap_multiple.as_deref().and_then(parse_decimal),
        ratio: parse_decimal(&dto.new_class.conversion_ratio)?,
        dto: dto.clone(),
    })
}

fn group_of(l: &Ledger, id: Uuid) -> Group {
    l.holder(id).map(|h| Group::for_kind(&h.kind)).unwrap_or(Group::Investors)
}

/// Runs the round engine on the ledger as of `base_as_of`.
pub fn compute(l: &Ledger, base_as_of: NaiveDate, inp: &Inputs) -> Result<RoundOut, round::RoundError> {
    let (st, ct) = l.project(base_as_of).map_err(|_| round::RoundError { code: "out_of_range", pointer: String::new(), message: "The ledger can't be projected.".into() })?;
    let holders = ct
        .holders
        .iter()
        .map(|h| BaseRow { key: h.id.to_string(), label: h.name.clone(), group: h.group, stakeholder: Some(h.id), shares: h.fd })
        .collect();
    let pools: Vec<PoolIn> = ct.pools.iter().map(|p| PoolIn { key: format!("pool:{}", p.id), label: p.name.clone(), available: p.available }).collect();
    let includes: HashMap<Uuid, bool> = inp.dto.safes.iter().map(|s| (s.safe_id, s.include)).collect();
    let safes = st
        .safe_order
        .iter()
        .filter_map(|id| st.safes.get(id))
        .filter(|s| s.conversion.is_none() && includes.get(&s.id).copied().unwrap_or(true))
        .map(|s| SafeIn {
            key: s.id.to_string(),
            label: format!("{} SAFE", l.holder_name(s.holder)),
            holder_key: s.holder.to_string(),
            holder_label: l.holder_name(s.holder),
            holder_group: group_of(l, s.holder),
            holder_id: Some(s.holder),
            principal: s.principal.clone(),
            cap: s.cap.clone(),
            discount: s.discount.clone(),
        })
        .collect();
    let investors = inp
        .investors
        .iter()
        .map(|(row, sid, name, amount)| InvestorIn {
            row_id: row.clone(),
            label: name.clone(),
            holder_key: sid.map(|s| s.to_string()).unwrap_or_else(|| format!("new:{row}")),
            holder_group: sid.map(|s| group_of(l, s)).unwrap_or(Group::Investors),
            holder_id: *sid,
            amount: amount.clone(),
        })
        .collect();
    let p = &inp.dto.pool;
    let mode = match p.mode.as_str() {
        "pre" => PoolMode::Pre,
        "post" => PoolMode::Post,
        _ => PoolMode::None,
    };
    let sizing = if p.sizing == "exact" { Sizing::Exact(p.exact_shares.unwrap_or(0)) } else { Sizing::Target(p.target_available.as_deref().and_then(parse_decimal).unwrap_or_else(Q::zero)) };
    let topup_pool = p.pool_class_id.map(|c| format!("pool:{c}")).or_else(|| pools.first().map(|x| x.key.clone()));
    round::model_round(&RoundIn { os: ct.os, options: ct.options_outstanding, holders, pools, topup_pool, pre_money: inp.pre_money.clone(), investors, safes, mode, sizing })
}

fn uuid_of(key: &str) -> Option<Uuid> {
    Uuid::parse_str(key).ok()
}

pub fn result_dto(r: &RoundOut) -> RoundResult {
    RoundResult {
        price_per_share: fmt_price(&r.pps),
        pre_money: fmt_money(&r.pre_money),
        post_money: fmt_money(&r.post_money),
        total_raise: fmt_money(&r.raise),
        fd_pre: r.fd_pre,
        fd_post: r.fd_post,
        pool_top_up_shares: r.topup,
        post_pool_pct: fmt_ratio(&r.post_pool_pct),
        investors: r.investors.iter().map(|i| RoundInvestorResult { row_id: i.row_id.clone(), stakeholder_id: i.holder_id, name: i.label.clone(), amount: fmt_money(&i.amount), shares: i.shares }).collect(),
        safes: r
            .safes
            .iter()
            .map(|s| RoundSafeResult {
                safe_id: uuid_of(&s.key).unwrap_or_default(),
                stakeholder_id: s.holder_id.unwrap_or_default(),
                name: s.label.clone(),
                principal: fmt_money(&s.principal),
                cap_price: s.cap_price.as_ref().map(fmt_price),
                discount_price: s.discount_price.as_ref().map(fmt_price),
                conversion_price: fmt_price(&s.price),
                term: s.term.as_str().into(),
                shares: s.shares,
            })
            .collect(),
        rows: r
            .rows
            .iter()
            .map(|x| RoundRow {
                key: x.key.clone(),
                stakeholder_id: x.stakeholder,
                label: x.label.clone(),
                group: x.group.as_str().into(),
                is_new: x.is_new,
                shares_before: x.before,
                fd_pct_before: fmt_ratio(&x.before_pct),
                new_shares: x.new_shares,
                shares_after: x.after,
                fd_pct_after: fmt_ratio(&x.after_pct),
                delta_pp: fmt_ratio(&x.delta),
            })
            .collect(),
        groups: r.groups.iter().map(|g| RoundGroup { group: g.group.as_str().into(), fd_pct_before: fmt_ratio(&g.before_pct), fd_pct_after: fmt_ratio(&g.after_pct), delta_pp: fmt_ratio(&g.delta) }).collect(),
        trace: r.trace.iter().cloned().map(Into::into).collect(),
    }
}

fn infeasible(prefix: &str, e: round::RoundError) -> ApiError {
    ApiError::infeasible(&format!("{prefix}{}", e.pointer), e.code, e.message)
}

// ------------------------------------------------------------------ scenario rows

pub struct ScenarioRow {
    pub id: Uuid,
    pub name: String,
    pub revision: i64,
    pub base_as_of: NaiveDate,
    pub base_ledger_version: i64,
    pub inputs: Value,
    pub result: Option<Value>,
    pub engine_version: String,
    pub created_at: chrono::DateTime<Utc>,
    pub updated_at: chrono::DateTime<Utc>,
    pub updated_by: Uuid,
    pub updated_by_name: String,
    pub ledger_version: i64,
}

pub async fn load_scenario(conn: &mut PgConnection, company: Uuid, id: Uuid) -> ApiResult<ScenarioRow> {
    sqlx::query_as!(
        ScenarioRow,
        r#"SELECT s.id, s.name, s.revision, s.base_as_of, s.base_ledger_version, s.inputs, s.result, s.engine_version, s.created_at, s.updated_at,
                  s.updated_by, u.display_name AS updated_by_name, c.ledger_version
           FROM scenarios s JOIN users u ON u.id = s.updated_by JOIN companies c ON c.id = s.company_id
           WHERE s.company_id = $1 AND s.id = $2"#,
        company,
        id
    )
    .fetch_optional(conn)
    .await?
    .ok_or_else(ApiError::not_found)
}

impl ScenarioRow {
    pub fn stale(&self) -> bool {
        self.ledger_version != self.base_ledger_version
    }
    pub fn inputs_dto(&self) -> Option<RoundInputs> {
        serde_json::from_value(self.inputs.clone()).ok()
    }
    pub fn result_dto(&self) -> Option<RoundResult> {
        self.result.clone().and_then(|r| serde_json::from_value(r).ok())
    }
    pub fn summary(&self) -> ScenarioSummary {
        let inp = self.inputs_dto();
        let pre = inp.as_ref().and_then(|i| parse_decimal(&i.pre_money)).unwrap_or_default();
        let raise: Q = inp.as_ref().map(|i| i.investors.iter().filter_map(|x| parse_decimal(&x.amount)).sum()).unwrap_or_default();
        ScenarioSummary {
            id: self.id,
            name: self.name.clone(),
            revision: self.revision,
            base_as_of: self.base_as_of,
            stale: self.stale(),
            pre_money: fmt_money(&pre),
            raise: fmt_money(&raise),
            post_money: fmt_money(&(&pre + &raise)),
            price_per_share: self.result_dto().map(|r| r.price_per_share),
            pool_mode: inp.map(|i| i.pool.mode).unwrap_or_else(|| "pre".into()),
            updated_at: self.updated_at,
            updated_by: UserRef { id: self.updated_by, display_name: self.updated_by_name.clone() },
        }
    }
    pub fn dto(&self) -> ApiResult<Scenario> {
        Ok(Scenario {
            summary: self.summary(),
            base_ledger_version: self.base_ledger_version,
            inputs: self.inputs_dto().ok_or_else(ApiError::internal)?,
            result: self.result_dto(),
            engine_version: self.engine_version.clone(),
            created_at: self.created_at,
        })
    }
}

fn scenario_response(status: StatusCode, row: &ScenarioRow) -> ApiResult<Response> {
    Ok(json_with(status, vec![(header::ETAG, format!("\"{}\"", row.revision))], row.dto()?))
}

#[utoipa::path(get, path = "/companies/{companyId}/scenarios", tag = "Modeling", operation_id = "listScenarios", params(("companyId" = Uuid, Path,)),
    responses((status = 200, body = ScenarioPage), (status = 404, body = Problem)))]
pub async fn list(State(st): State<AppState>, _u: CurrentUser, Path(cid): Path<Uuid>) -> ApiResult<axum::Json<ScenarioPage>> {
    let mut conn = st.pool.acquire().await?;
    db::company(&mut conn, cid).await?;
    let rows = sqlx::query_as!(
        ScenarioRow,
        r#"SELECT s.id, s.name, s.revision, s.base_as_of, s.base_ledger_version, s.inputs, s.result, s.engine_version, s.created_at, s.updated_at,
                  s.updated_by, u.display_name AS updated_by_name, c.ledger_version
           FROM scenarios s JOIN users u ON u.id = s.updated_by JOIN companies c ON c.id = s.company_id
           WHERE s.company_id = $1 ORDER BY s.updated_at DESC, s.id"#,
        cid
    )
    .fetch_all(&mut *conn)
    .await?;
    let items: Vec<ScenarioSummary> = rows.iter().map(ScenarioRow::summary).collect();
    let total = items.len() as i64;
    Ok(axum::Json(ScenarioPage { items, next_cursor: None, total }))
}

async fn scenario_name_taken(conn: &mut PgConnection, company: Uuid, name: &str, except: Option<Uuid>) -> ApiResult<bool> {
    Ok(sqlx::query_scalar!(r#"SELECT EXISTS (SELECT 1 FROM scenarios WHERE company_id = $1 AND lower(name) = lower($2) AND ($3::uuid IS NULL OR id <> $3)) AS "e!""#, company, name, except)
        .fetch_one(conn)
        .await?)
}

async fn free_name(conn: &mut PgConnection, company: Uuid, base: &str) -> ApiResult<String> {
    let mut name: String = base.chars().take(80).collect();
    let mut n = 2;
    while scenario_name_taken(conn, company, &name, None).await? {
        let suffix = format!(" ({n})");
        name = format!("{}{}", base.chars().take(80 - suffix.chars().count()).collect::<String>(), suffix);
        n += 1;
    }
    Ok(name)
}

fn next_series_letter(l: &Ledger) -> char {
    let mut max: Option<char> = None;
    for c in l.classes.iter().filter(|c| c.kind == "preferred") {
        if let Some(rest) = c.name.strip_prefix("Series ") {
            let mut it = rest.chars();
            if let (Some(ch), next) = (it.next(), it.next()) {
                if ch.is_ascii_uppercase() && next.map(|n| !n.is_alphabetic()).unwrap_or(true) {
                    max = Some(max.map_or(ch, |m: char| m.max(ch)));
                }
            }
        }
    }
    match max {
        Some(m) if m < 'Z' => ((m as u8) + 1) as char,
        Some(_) => 'Z',
        None => 'A',
    }
}

/// Default inputs for a new scenario (documented in createScenario).
pub fn default_inputs(l: &Ledger, as_of: NaiveDate, letter: char) -> ApiResult<RoundInputs> {
    let (st, _) = l.project(as_of)?;
    let pool = l.defs.iter().find(|c| c.kind == ClassKind::OptionPool).map(|c| c.id);
    Ok(RoundInputs {
        pre_money: "10000000.00".into(),
        investors: vec![RoundInvestorInput { row_id: "inv1".into(), stakeholder_id: None, name: "New investor".into(), amount: "2000000.00".into() }],
        new_class: RoundNewClass {
            name: format!("Series {letter} Preferred"),
            seniority_mode: "senior".into(),
            liquidation_multiple: "1".into(),
            participation: "none".into(),
            participation_cap_multiple: None,
            conversion_ratio: "1".into(),
        },
        pool: RoundPool { mode: "pre".into(), sizing: "target".into(), target_available: Some("0.1".into()), exact_shares: None, pool_class_id: pool },
        safes: st.safe_order.iter().filter_map(|id| st.safes.get(id)).filter(|s| s.conversion.is_none()).map(|s| RoundSafeInclude { safe_id: s.id, include: true }).collect(),
    })
}

/// Inserts a scenario (shared with seeding).
pub async fn insert_scenario(conn: &mut PgConnection, l: &Ledger, name: &str, base_as_of: NaiveDate, inputs: &RoundInputs, result: Option<&RoundResult>, user: Uuid) -> ApiResult<Uuid> {
    let id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO scenarios (id, company_id, name, base_as_of, base_ledger_version, inputs, result, engine_version, created_by, updated_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $9)",
        id,
        l.company.id,
        name,
        base_as_of,
        l.company.ledger_version,
        serde_json::to_value(inputs).unwrap_or(Value::Null),
        result.map(|r| serde_json::to_value(r).unwrap_or(Value::Null)),
        tranche_engine::ENGINE_VERSION,
        user
    )
    .execute(conn)
    .await?;
    Ok(id)
}

#[utoipa::path(post, path = "/companies/{companyId}/scenarios", tag = "Modeling", operation_id = "createScenario", params(("companyId" = Uuid, Path,)),
    request_body(content = Option<ScenarioCreate>),
    responses((status = 201, body = Scenario), (status = 404, body = Problem), (status = 422, body = Problem)))]
pub async fn create(State(st): State<AppState>, user: CurrentUser, Path(cid): Path<Uuid>, body: axum::body::Body) -> ApiResult<Response> {
    let body = optional_json(body).await?.unwrap_or(json!({}));
    let mut tx = st.pool.begin().await?;
    let l = Ledger::load_id(&mut tx, cid).await?;
    let mut f = Fields::new(&body, "");
    let name = f.str_opt("name", 80, "Keep the scenario name under 80 characters.");
    let base_as_of = f.date_opt("baseAsOf", "Enter a date, like 2026-11-12.");
    let source = f.uuid_opt("sourceScenarioId", "Choose a scenario to duplicate.");
    if !f.errs.is_empty() {
        return Err(ApiError::validation(f.errs));
    }
    let (inputs, as_of, default_name, explicit) = if let Some(src) = source {
        let s = load_scenario(&mut tx, cid, src).await.map_err(|_| ApiError::field("/sourceScenarioId", "unknown_ref", "That scenario doesn't exist.", json!({})))?;
        let dto: RoundInputs = serde_json::from_value(s.inputs.clone()).map_err(|_| ApiError::internal())?;
        (inputs_from_dto(&dto).ok_or_else(ApiError::internal)?, base_as_of.unwrap_or(s.base_as_of), format!("{} (copy)", s.name), false)
    } else if let Some(iv) = body.get("inputs").filter(|v| !v.is_null()) {
        let inp = parse_inputs(iv, "/inputs", &l).map_err(ApiError::validation)?;
        (inp, base_as_of.unwrap_or_else(today), String::new(), true)
    } else {
        let as_of = base_as_of.unwrap_or_else(today);
        let letter = next_series_letter(&l);
        let dto = default_inputs(&l, as_of, letter)?;
        (inputs_from_dto(&dto).ok_or_else(ApiError::internal)?, as_of, format!("Series {letter} — {}", today().format("%b %Y")), false)
    };
    let name = match name {
        Some(n) => {
            if scenario_name_taken(&mut tx, cid, &n, None).await? {
                return Err(ApiError::field("/name", "name_taken", format!("A scenario named “{n}” already exists. Use a different name."), json!({"name": n})));
            }
            n
        }
        None => {
            let base = if default_name.is_empty() { "Untitled scenario".to_string() } else { default_name };
            free_name(&mut tx, cid, &base).await?
        }
    };
    let result = match compute(&l, as_of, &inputs) {
        Ok(r) => Some(result_dto(&r)),
        Err(e) if explicit => return Err(infeasible("/inputs", e)),
        Err(_) => None,
    };
    let id = insert_scenario(&mut tx, &l, &name, as_of, &inputs.dto, result.as_ref(), user.id).await?;
    let row = load_scenario(&mut tx, cid, id).await?;
    tx.commit().await?;
    scenario_response(StatusCode::CREATED, &row)
}

#[utoipa::path(get, path = "/companies/{companyId}/scenarios/{scenarioId}", tag = "Modeling", operation_id = "getScenario",
    params(("companyId" = Uuid, Path,), ("scenarioId" = Uuid, Path,)), responses((status = 200, body = Scenario), (status = 404, body = Problem)))]
pub async fn get(State(st): State<AppState>, _u: CurrentUser, Path((cid, sid)): Path<(Uuid, Uuid)>) -> ApiResult<Response> {
    let mut conn = st.pool.acquire().await?;
    let row = load_scenario(&mut conn, cid, sid).await?;
    scenario_response(StatusCode::OK, &row)
}

#[utoipa::path(put, path = "/companies/{companyId}/scenarios/{scenarioId}", tag = "Modeling", operation_id = "saveScenario",
    params(("companyId" = Uuid, Path,), ("scenarioId" = Uuid, Path,), ("If-Match" = String, Header,)), request_body = ScenarioUpdate,
    responses((status = 200, body = Scenario), (status = 404, body = Problem), (status = 412, body = Problem), (status = 422, body = Problem), (status = 428, body = Problem)))]
pub async fn save(State(st): State<AppState>, user: CurrentUser, Path((cid, sid)): Path<(Uuid, Uuid)>, headers: HeaderMap, ApiJson(body): ApiJson<Value>) -> ApiResult<Response> {
    let mut tx = st.pool.begin().await?;
    db::lock_company(&mut tx, cid).await?;
    let cur = load_scenario(&mut tx, cid, sid).await?;
    let v = if_match(&headers)?;
    if v != Some(cur.revision) {
        return Err(ApiError::new(StatusCode::PRECONDITION_FAILED, "scenario_conflict").detail("Someone saved this scenario after you opened it. Reload to see their changes.").with("currentVersion", json!(cur.revision)));
    }
    let l = Ledger::load_id(&mut tx, cid).await?;
    let mut f = Fields::new(&body, "");
    let name = f.str_req("name", 80, "Enter a scenario name.", "Keep the scenario name under 80 characters.");
    let as_of = f.date_req("baseAsOf", "Enter the base date.", "Enter a date, like 2026-11-12.");
    if as_of.is_some_and(|d| d > today()) {
        f.push("baseAsOf", "future_date", "The base date can't be in the future.", json!({}));
    }
    let inputs = match body.get("inputs") {
        None | Some(Value::Null) => {
            f.required("inputs", "Send the round inputs.");
            None
        }
        Some(iv) => match parse_inputs(iv, "/inputs", &l) {
            Ok(i) => Some(i),
            Err(e) => {
                f.errs.extend(e);
                None
            }
        },
    };
    if let Some(n) = &name {
        if scenario_name_taken(&mut tx, cid, n, Some(sid)).await? {
            f.push("name", "name_taken", format!("A scenario named “{n}” already exists. Use a different name."), json!({"name": n}));
        }
    }
    if !f.errs.is_empty() {
        return Err(ApiError::validation(f.errs));
    }
    let (Some(name), Some(as_of), Some(inputs)) = (name, as_of, inputs) else { return Err(ApiError::internal()) };
    let result = compute(&l, as_of, &inputs).map_err(|e| infeasible("/inputs", e))?;
    let result = result_dto(&result);
    sqlx::query!(
        "UPDATE scenarios SET name = $3, base_as_of = $4, base_ledger_version = $5, inputs = $6, result = $7, engine_version = $8,
             revision = revision + 1, updated_at = now(), updated_by = $9
         WHERE company_id = $1 AND id = $2",
        cid,
        sid,
        name,
        as_of,
        l.company.ledger_version,
        serde_json::to_value(&inputs.dto).unwrap_or(Value::Null),
        serde_json::to_value(&result).unwrap_or(Value::Null),
        tranche_engine::ENGINE_VERSION,
        user.id
    )
    .execute(&mut *tx)
    .await?;
    let row = load_scenario(&mut tx, cid, sid).await?;
    tx.commit().await?;
    scenario_response(StatusCode::OK, &row)
}

#[utoipa::path(delete, path = "/companies/{companyId}/scenarios/{scenarioId}", tag = "Modeling", operation_id = "deleteScenario",
    params(("companyId" = Uuid, Path,), ("scenarioId" = Uuid, Path,)), responses((status = 204, description = "Deleted."), (status = 404, body = Problem)))]
pub async fn delete(State(st): State<AppState>, _u: CurrentUser, Path((cid, sid)): Path<(Uuid, Uuid)>) -> ApiResult<StatusCode> {
    let n = sqlx::query!("DELETE FROM scenarios WHERE company_id = $1 AND id = $2", cid, sid).execute(&st.pool).await?.rows_affected();
    if n == 0 {
        return Err(ApiError::not_found());
    }
    Ok(StatusCode::NO_CONTENT)
}

// ------------------------------------------------------------------ waterfall

/// Who a holder key is (for output rows).
#[derive(Debug, Clone)]
pub struct HolderMeta {
    pub name: String,
    pub kind: String,
    pub stakeholder_id: Option<Uuid>,
    pub invested: Option<Q>,
}

pub struct ExitBase {
    pub input: WInput,
    pub meta: BTreeMap<String, HolderMeta>,
    pub notes: Vec<String>,
    pub basis: WaterfallBasis,
}

fn pref_part(def: &tranche_engine::ledger::ClassDef, shares: i64) -> Part {
    match def.participation {
        Some(EPart::Full) => Part::Full,
        Some(EPart::Capped) => Part::Capped(q(shares) * def.oip.clone().unwrap_or_default() * def.cap_multiple.clone().unwrap_or_default()),
        _ => Part::None,
    }
}

/// True when a ledger entry dated on or before the scenario's base date was recorded, or voided,
/// after the scenario was last saved: the base the scenario was modelled on has changed (and a
/// round recorded in the ledger since would be modelled twice).
pub fn base_changed_since(l: &Ledger, s: &ScenarioRow) -> bool {
    l.rows.iter().any(|r| r.effective_date <= s.base_as_of && (r.created_at > s.updated_at || r.voided_at.is_some_and(|v| v > s.updated_at)))
}

/// Assembles the waterfall inputs for the current cap table or a saved scenario (§5.4, §5.5).
pub fn exit_base(l: &Ledger, as_of: NaiveDate, treatment: OptionsTreatment, scenario: Option<&ScenarioRow>) -> ApiResult<ExitBase> {
    let base_date = scenario.map(|s| s.base_as_of).unwrap_or(as_of);
    let (st, ct) = l.project(base_date)?;
    let invested = l.invested();
    let mut meta: BTreeMap<String, HolderMeta> = BTreeMap::new();
    for h in &l.holders {
        meta.insert(h.id.to_string(), HolderMeta { name: h.name.clone(), kind: h.kind.clone(), stakeholder_id: Some(h.id), invested: invested.get(&h.id).cloned() });
    }
    // A scenario base never reuses the scenario's saved outputs: they were computed on the ledger as
    // it was when the scenario was saved, and adding them to a fresh projection double-counts any
    // round or SAFE conversion recorded since (review #1, contract C-003 #1). The round is re-run
    // from the saved inputs on the current ledger projected at the scenario's base date.
    let rerun: Option<(RoundOut, RoundInputs)> = scenario
        .map(|s| {
            let dto = s.inputs_dto().ok_or_else(ApiError::internal)?;
            let inp = inputs_from_dto(&dto).ok_or_else(ApiError::internal)?;
            let out = compute(l, s.base_as_of, &inp).map_err(|e| {
                ApiError::infeasible("/scenarioId", e.code, format!("This scenario can't be computed on the current ledger: {} Open the scenario to review it.", e.message))
            })?;
            Ok::<_, ApiError>((out, dto))
        })
        .transpose()?;
    let inputs: Option<&RoundInputs> = rerun.as_ref().map(|r| &r.1);
    let senior_shift = inputs.map(|i| i.new_class.seniority_mode == "senior").unwrap_or(false);

    let mut prefs = Vec::new();
    let mut commons = Vec::new();
    let mut by_class: BTreeMap<Uuid, Vec<(String, i64)>> = BTreeMap::new();
    for ((holder, class), n) in &st.holdings {
        if *n > 0 {
            by_class.entry(*class).or_default().push((holder.to_string(), *n));
        }
    }
    let mut os_total = ct.os;
    for def in &l.defs {
        let holders = by_class.remove(&def.id).unwrap_or_default();
        match def.kind {
            ClassKind::Preferred => {
                let shares: i64 = holders.iter().map(|h| h.1).sum();
                if shares == 0 {
                    continue;
                }
                let rank = def.seniority.unwrap_or(1) + i32::from(senior_shift);
                prefs.push(PrefClass {
                    key: def.id.to_string(),
                    name: def.name.clone(),
                    kind: "preferred",
                    rank,
                    seniority: Some(rank),
                    n: def.as_converted(shares),
                    lp: def.liquidation_preference(shares),
                    part: pref_part(def, shares),
                    holders,
                });
            }
            ClassKind::Common => {
                if !holders.is_empty() {
                    commons.push(CommonClass { key: def.id.to_string(), name: def.name.clone(), holders });
                }
            }
            ClassKind::OptionPool => {}
        }
    }
    let mut converted_in_scenario: Vec<Uuid> = vec![];
    if let (Some(s), Some((r, i))) = (scenario, &rerun) {
        let pps = r.pps.clone();
        let mut holders: Vec<(String, i64)> = Vec::new();
        for inv in &r.investors {
            let key = inv.holder_id.map(|x| x.to_string()).unwrap_or_else(|| format!("new:{}", inv.row_id));
            let m = meta.entry(key.clone()).or_insert(HolderMeta { name: inv.label.clone(), kind: "investor".into(), stakeholder_id: inv.holder_id, invested: None });
            m.invested = Some(m.invested.clone().unwrap_or_default() + &inv.amount);
            holders.push((key, inv.shares));
        }
        for sf in &r.safes {
            holders.push((sf.holder_id.unwrap_or_default().to_string(), sf.shares));
            if let Some(id) = uuid_of(&sf.key) {
                converted_in_scenario.push(id);
            }
        }
        let shares: i64 = holders.iter().map(|h| h.1).sum();
        os_total += shares;
        let mult = parse_decimal(&i.new_class.liquidation_multiple).unwrap_or_else(Q::one);
        let ratio_v = parse_decimal(&i.new_class.conversion_ratio).unwrap_or_else(Q::one);
        let rank = if senior_shift { 1 } else { prefs.iter().map(|p| p.rank).min().unwrap_or(1) };
        let part = match i.new_class.participation.as_str() {
            "full" => Part::Full,
            "capped" => Part::Capped(q(shares) * &pps * i.new_class.participation_cap_multiple.as_deref().and_then(parse_decimal).unwrap_or_default()),
            _ => Part::None,
        };
        if shares > 0 {
            prefs.push(PrefClass {
                key: format!("scenario:{}:class", s.id),
                name: i.new_class.name.clone(),
                kind: "preferred",
                rank,
                seniority: Some(rank),
                n: floor_i64(&(q(shares) * &ratio_v)),
                lp: q(shares) * &pps * mult,
                part,
                holders,
            });
        }
    }
    // Options per treatment.
    let mut options = Vec::new();
    let mut g_part = 0;
    if treatment != OptionsTreatment::Exclude {
        for gid in &st.grant_order {
            let Some(g) = st.grants.get(gid) else { continue };
            let n = match treatment {
                OptionsTreatment::VestedOnly => g.vested_unexercised(as_of.max(base_date)),
                _ => g.outstanding(),
            };
            if n <= 0 {
                continue;
            }
            g_part += n;
            options.push(OptionLot { class_key: g.pool.to_string(), class_name: l.class_name(g.pool), holder_key: g.holder.to_string(), n, strike: g.strike.clone() });
        }
    }
    // Unconverted SAFEs as synthetic non-participating classes (§5.5).
    let open: Vec<&tranche_engine::ledger::SafeState> = st.safe_order.iter().filter_map(|id| st.safes.get(id)).filter(|s| s.conversion.is_none() && !converted_in_scenario.contains(&s.id)).collect();
    let mut notes = Vec::new();
    if !open.is_empty() {
        let (ns, _) = waterfall::safe_exit_shares(os_total, g_part, &open.iter().map(|s| (s.principal.clone(), s.cap.clone())).collect::<Vec<_>>());
        let rank = prefs.iter().map(|p| p.rank).max().unwrap_or(1);
        for (s, n) in open.iter().zip(ns) {
            prefs.push(PrefClass {
                key: format!("safe:{}", s.id),
                name: format!("{} SAFE", l.holder_name(s.holder)),
                kind: "safe",
                rank,
                seniority: None,
                n,
                lp: s.principal.clone(),
                part: Part::None,
                holders: vec![(s.holder.to_string(), 1)],
            });
        }
        notes.push(SAFE_EXIT_NOTE.to_string());
    }
    prefs.sort_by(|a, b| a.rank.cmp(&b.rank).then(a.key.cmp(&b.key)));
    let basis = match scenario {
        Some(s) => WaterfallBasis {
            kind: "scenario".into(),
            as_of: s.base_as_of,
            ledger_version: s.base_ledger_version,
            scenario_id: Some(s.id),
            scenario_name: Some(s.name.clone()),
            scenario_stale: Some(base_changed_since(l, s)),
        },
        None => WaterfallBasis { kind: "captable".into(), as_of, ledger_version: l.company.ledger_version, scenario_id: None, scenario_name: None, scenario_stale: None },
    };
    Ok(ExitBase { input: WInput { prefs, commons, options }, meta, notes, basis })
}

/// Builds the Waterfall DTO from an engine result.
pub fn waterfall_dto(base: &ExitBase, w: &WOut, bps: &[waterfall::Breakpoint], exit: &Q, expenses: &Q, treatment: OptionsTreatment) -> Waterfall {
    let net = exit - expenses;
    let mut holders = Vec::new();
    let mut keys: Vec<&String> = w.holder_cents.keys().collect();
    keys.sort_by_key(|k| std::cmp::Reverse(w.holder_cents.get(*k).copied().unwrap_or(0)));
    for k in keys {
        let lines: Vec<&waterfall::Line> = w.lines.iter().filter(|l| &l.holder_key == k).collect();
        let total_c = w.holder_cents.get(k).copied().unwrap_or(0);
        let total = q(total_c) / q(100);
        let pref_c: i64 = lines.iter().map(|l| tranche_engine::num::floor_i64(&(&l.preference * q(100))).min(l.cents)).sum();
        let ac: i64 = lines.iter().map(|l| l.as_converted).sum();
        let m = base.meta.get(k);
        let invested = m.and_then(|m| m.invested.clone()).filter(|x| x.is_positive());
        holders.push(WaterfallHolder {
            key: k.clone(),
            stakeholder_id: m.and_then(|m| m.stakeholder_id),
            name: m.map(|m| m.name.clone()).unwrap_or_else(|| k.clone()),
            kind: m.map(|m| m.kind.clone()).unwrap_or_else(|| "investor".into()),
            as_converted_shares: ac,
            preference: cents_str(pref_c),
            participation: cents_str(total_c - pref_c),
            total: cents_str(total_c),
            pct_of_proceeds: fmt_ratio(&ratio(&total, &net)),
            per_share: (ac > 0).then(|| fmt_price(&(&total / q(ac)))),
            invested: invested.as_ref().map(fmt_money),
            multiple: invested.as_ref().map(|i| fmt_ratio(&(&total / i))),
            lines: lines.iter().map(|l| WaterfallLine { class_key: l.class_key.clone(), class_name: l.class_name.clone(), as_converted_shares: l.as_converted, takes: l.takes.as_str().into(), total: cents_str(l.cents) }).collect(),
        });
    }
    let classes = w
        .classes
        .iter()
        .map(|c| WaterfallClass {
            key: c.key.clone(),
            name: c.name.clone(),
            kind: c.kind.into(),
            seniority: c.seniority,
            as_converted_shares: c.as_converted,
            liquidation_preference: fmt_money(&c.lp),
            takes: c.takes.as_str().into(),
            payout: cents_str(c.cents),
            conversion_threshold: c.threshold.as_ref().map(fmt_price),
        })
        .collect();
    let breakpoints = bps
        .iter()
        .map(|b| Breakpoint {
            index: b.index as i64,
            exit_value: fmt_money(&(&b.e + expenses)),
            net_proceeds: fmt_money(&b.e),
            labels: b.labels.clone(),
            class_keys: b.class_keys.clone(),
            common_value_per_share: fmt_price(&b.v),
            payouts: b.payouts.iter().map(|(k, v)| (k.clone(), fmt_money(v))).collect(),
            per_class: b.per_class.iter().map(|(k, v)| (k.clone(), fmt_money(v))).collect(),
        })
        .collect();
    Waterfall {
        basis: base.basis.clone(),
        exit_value: fmt_money(exit),
        expenses: fmt_money(expenses),
        net_proceeds: fmt_money(&net),
        options_treatment: treatment,
        common_value_per_share: fmt_price(&w.v),
        total_preference: fmt_money(&w.total_pref),
        holders,
        classes,
        breakpoints,
        notes: base.notes.clone(),
        computed_at: Utc::now(),
        engine_version: tranche_engine::ENGINE_VERSION.into(),
    }
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WaterfallQuery {
    pub scenario_id: Option<String>,
    pub as_of: Option<String>,
    pub exit_value: Option<String>,
    pub expenses: Option<String>,
    pub options: Option<String>,
}

pub fn parse_treatment(s: Option<&str>) -> ApiResult<OptionsTreatment> {
    match s {
        None | Some("") | Some("all_outstanding") => Ok(OptionsTreatment::AllOutstanding),
        Some("vested_only") => Ok(OptionsTreatment::VestedOnly),
        Some("exclude") => Ok(OptionsTreatment::Exclude),
        Some(_) => Err(ApiError::bad_request("`options` must be all_outstanding, vested_only or exclude.")),
    }
}

/// Parsed and validated waterfall parameters → result. Shared with explain.
pub async fn run(conn: &mut PgConnection, cid: Uuid, scenario: Option<Uuid>, as_of: NaiveDate, exit: &Q, expenses: &Q, treatment: OptionsTreatment) -> ApiResult<(ExitBase, WOut, Vec<waterfall::Breakpoint>)> {
    if expenses > exit {
        return Err(ApiError::field("/expenses", "expenses_exceed_exit_value", "Expenses can't be more than the exit value.", json!({"exitValue": fmt_money(exit), "expenses": fmt_money(expenses)})));
    }
    let l = Ledger::load_id(conn, cid).await?;
    let srow = match scenario {
        Some(s) => Some(load_scenario(conn, cid, s).await?),
        None => None,
    };
    let base = exit_base(&l, as_of, treatment, srow.as_ref())?;
    let net = exit - expenses;
    let w = waterfall::waterfall(&base.input, &net).map_err(|e| ApiError::infeasible("/exitValue", e.code, e.message))?;
    let bps = waterfall::breakpoints(&base.input).map_err(|e| ApiError::infeasible("/exitValue", e.code, e.message))?;
    Ok((base, w, bps))
}

fn money_param(v: Option<&str>, name: &str, required: bool) -> ApiResult<Q> {
    match v {
        None | Some("") if !required => Ok(Q::zero()),
        None | Some("") => Err(ApiError::bad_request(format!("`{name}` is required, like 45000000.00."))),
        Some(s) if is_money(s) => parse_decimal(s).ok_or_else(|| ApiError::bad_request(format!("`{name}` must be an amount like 45000000.00."))),
        Some(_) => Err(ApiError::bad_request(format!("`{name}` must be an amount like 45000000.00."))),
    }
}

#[utoipa::path(get, path = "/companies/{companyId}/waterfall", tag = "Modeling", operation_id = "getWaterfall",
    params(("companyId" = Uuid, Path,), ("scenarioId" = Option<Uuid>, Query,), ("asOf" = Option<String>, Query,), ("exitValue" = String, Query,), ("expenses" = Option<String>, Query,), ("options" = Option<String>, Query,)),
    responses((status = 200, body = Waterfall), (status = 400, body = Problem), (status = 404, body = Problem), (status = 422, body = Problem)))]
pub async fn get_waterfall(State(st): State<AppState>, _u: CurrentUser, Path(cid): Path<Uuid>, Query(qs): Query<WaterfallQuery>) -> ApiResult<axum::Json<Waterfall>> {
    let scenario = query_uuid(qs.scenario_id.as_deref(), "scenarioId")?;
    let as_of = query_date(qs.as_of.as_deref(), "asOf")?.unwrap_or_else(today);
    let exit = money_param(qs.exit_value.as_deref(), "exitValue", true)?;
    let expenses = money_param(qs.expenses.as_deref(), "expenses", false)?;
    let treatment = parse_treatment(qs.options.as_deref())?;
    let mut conn = st.pool.acquire().await?;
    let (base, w, bps) = run(&mut conn, cid, scenario, as_of, &exit, &expenses, treatment).await?;
    Ok(axum::Json(waterfall_dto(&base, &w, &bps, &exit, &expenses, treatment)))
}
