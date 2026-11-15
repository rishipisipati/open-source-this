//! Companies (F2) and the cap-table projection (F3, F4).

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::PgConnection;
use tranche_engine::ledger::ClassKind;
use tranche_engine::num::{fmt_money, fmt_price, fmt_ratio};
use uuid::Uuid;

use crate::auth::CurrentUser;
use crate::check::{check, Ctx};
use crate::db::{self, today, CompanyRow, Ledger};
use crate::dto::*;
use crate::error::{ApiError, ApiResult};
use crate::http::{json_with, query_date, ApiJson, Fields, MAX_SAFE_INT};
use crate::ledger::insert_draft;
use crate::AppState;

/// `name` → `northwind-robotics`.
pub fn slugify(name: &str) -> String {
    let mut s = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            s.push(c);
        } else if !s.ends_with('-') {
            s.push('-');
        }
    }
    let s = s.trim_matches('-').to_string();
    if s.is_empty() {
        "company".into()
    } else {
        s.chars().take(60).collect()
    }
}

async fn unique_slug(conn: &mut PgConnection, name: &str, except: Option<Uuid>) -> ApiResult<String> {
    let base = slugify(name);
    let mut slug = base.clone();
    let mut n = 2;
    while sqlx::query_scalar!(r#"SELECT EXISTS (SELECT 1 FROM companies WHERE slug = $1 AND ($2::uuid IS NULL OR id <> $2)) AS "e!""#, slug, except).fetch_one(&mut *conn).await? {
        slug = format!("{base}-{n}");
        n += 1;
    }
    Ok(slug)
}

async fn name_taken(conn: &mut PgConnection, name: &str, except: Option<Uuid>) -> ApiResult<bool> {
    Ok(sqlx::query_scalar!(r#"SELECT EXISTS (SELECT 1 FROM companies WHERE lower(name) = lower($1) AND ($2::uuid IS NULL OR id <> $2)) AS "e!""#, name, except).fetch_one(conn).await?)
}

/// Builds the `Company` DTO (FD shares as of today, counts, currency lock).
pub async fn company_dto(conn: &mut PgConnection, row: CompanyRow) -> ApiResult<Company> {
    ledger_company_dto(Ledger::load(conn, row).await?)
}

/// Builds the `Company` DTO from an already loaded ledger.
fn ledger_company_dto(l: Ledger) -> ApiResult<Company> {
    let (_, ct) = l.project(today())?;
    let locked = l.active().any(|r| {
        matches!(r.tx_type.as_str(), "grant_options" | "issue_safe" | "convert" | "exercise")
            || r.payload.get("pricePerShare").map(|v| !v.is_null()).unwrap_or(false)
            || r.payload.get("repurchasePricePerShare").map(|v| !v.is_null()).unwrap_or(false)
    });
    let c = l.company;
    Ok(Company {
        id: c.id,
        name: c.name,
        slug: c.slug,
        currency: c.currency,
        incorporation_date: c.incorporation_date,
        ledger_version: c.ledger_version,
        data_version: c.data_version,
        currency_locked: locked,
        stakeholder_count: l.holders.len() as i64,
        last_tx_date: l.rows.iter().filter(|r| r.status == "active").map(|r| r.effective_date).max(),
        fd_shares: ct.fd,
        created_at: c.created_at,
        updated_at: c.updated_at,
    })
}

pub async fn all_companies(conn: &mut PgConnection) -> ApiResult<Vec<Company>> {
    Ledger::load_all(conn).await?.into_iter().map(ledger_company_dto).collect()
}

/// Weak ETag of `GET /companies`: the company ids and their `dataVersion`s (every write that can
/// change a `Company` bumps `data_version`), plus today's date because `fdShares` and
/// `lastTxDate` are as of today. Cheap: one index-only query, no ledger replay.
pub async fn companies_etag(conn: &mut PgConnection) -> ApiResult<String> {
    let rows = sqlx::query!("SELECT id, data_version FROM companies ORDER BY id").fetch_all(conn).await?;
    // FNV-1a 64-bit over "id:version;" pairs and the date.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |bytes: &[u8]| {
        for b in bytes {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    for r in &rows {
        feed(r.id.as_bytes());
        feed(&r.data_version.to_be_bytes());
        feed(b";");
    }
    feed(today().to_string().as_bytes());
    Ok(format!("W/\"c{}-{h:016x}\"", rows.len()))
}

/// `If-None-Match` matches `tag` (weak comparison; `*` matches anything).
pub fn none_match(headers: &HeaderMap, tag: &str) -> bool {
    let weak = |t: &str| t.trim().trim_start_matches("W/").to_string();
    let want = weak(tag);
    headers
        .get_all(header::IF_NONE_MATCH)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .any(|t| t.trim() == "*" || weak(t) == want)
}

fn not_modified(tag: &str) -> Response {
    let mut r = StatusCode::NOT_MODIFIED.into_response();
    if let Ok(v) = HeaderValue::from_str(tag) {
        r.headers_mut().insert(header::ETAG, v);
    }
    r
}

#[utoipa::path(get, path = "/companies", tag = "Companies", operation_id = "listCompanies",
    params(("If-None-Match" = Option<String>, Header,)),
    responses((status = 200, body = CompanyPage), (status = 304, description = "Not modified."), (status = 401, body = Problem)))]
pub async fn list(State(st): State<AppState>, _u: CurrentUser, headers: HeaderMap) -> ApiResult<Response> {
    let mut conn = st.pool.acquire().await?;
    let tag = companies_etag(&mut conn).await?;
    if none_match(&headers, &tag) {
        return Ok(not_modified(&tag));
    }
    let items = all_companies(&mut conn).await?;
    let total = items.len() as i64;
    Ok(json_with(StatusCode::OK, vec![(header::ETAG, tag)], CompanyPage { items, next_cursor: None, total }))
}

/// Parameters of a new company (validated).
pub struct NewCompany {
    pub name: String,
    pub currency: String,
    pub incorporation_date: Option<chrono::NaiveDate>,
    pub common_authorized: Option<i64>,
    pub pool: Option<(String, i64)>,
}

fn parse_create(body: &Value) -> Result<NewCompany, Vec<FieldError>> {
    let mut f = Fields::new(body, "");
    let name = f.str_req("name", 120, "Enter a company name.", "Keep the name under 120 characters.");
    let currency = match f.raw("currency") {
        None => Some("USD".to_string()),
        Some(Value::String(s)) if s.len() == 3 && s.bytes().all(|b| b.is_ascii_uppercase()) => Some(s.clone()),
        Some(_) => {
            f.push("currency", "invalid_format", "Choose a currency, like USD.", json!({}));
            None
        }
    };
    let inc = f.date_opt("incorporationDate", "Enter a date, like 2023-01-17.");
    if inc.is_some_and(|d| d > today()) {
        f.push("incorporationDate", "future_date", "Incorporation date can't be in the future.", json!({}));
    }
    let common = match f.raw("commonClass") {
        None => None,
        Some(v) => {
            let mut g = Fields::new(v, "/commonClass");
            let a = g.int_req("authorized", 1, MAX_SAFE_INT, "Enter the number of authorized common shares, like 10,000,000.");
            f.errs.extend(g.errs);
            a
        }
    };
    let pool = match f.raw("optionPool") {
        None => None,
        Some(v) => {
            let mut g = Fields::new(v, "/optionPool");
            let n = g.str_opt("name", 60, "Keep the pool name under 60 characters.").unwrap_or_else(|| "Equity incentive plan".into());
            let r = g.int_req("reservedShares", 0, MAX_SAFE_INT, "Enter the number of reserved shares, like 1,500,000.");
            f.errs.extend(g.errs);
            if f.raw("commonClass").is_none() {
                f.push("commonClass", "required", "An option pool needs a common class to convert into.", json!({}));
            }
            if let (Some(r), Some(a)) = (r, common) {
                if r > a {
                    f.push("optionPool/reservedShares", "pool_exceeds_authorized", format!("The pool can't reserve more than the {a} authorized common shares."), json!({"n": a}));
                }
            }
            r.map(|r| (n, r))
        }
    };
    if !f.errs.is_empty() {
        return Err(f.errs);
    }
    match (name, currency) {
        (Some(name), Some(currency)) => Ok(NewCompany { name, currency, incorporation_date: inc, common_authorized: common, pool }),
        _ => Err(vec![]),
    }
}

/// Creates a company (+ Common, + pool with its first `authorize_pool`), inside `conn`'s transaction.
pub async fn insert_company(conn: &mut PgConnection, nc: &NewCompany, user: Uuid) -> ApiResult<Uuid> {
    if name_taken(conn, &nc.name, None).await? {
        return Err(ApiError::field("/name", "name_taken", format!("A company named “{}” already exists. Use a different name.", nc.name), json!({"name": nc.name})));
    }
    let id = Uuid::now_v7();
    let slug = unique_slug(conn, &nc.name, None).await?;
    sqlx::query!("INSERT INTO companies (id, name, slug, currency, incorporation_date) VALUES ($1, $2, $3, $4, $5)", id, nc.name, slug, nc.currency, nc.incorporation_date)
        .execute(&mut *conn)
        .await?;
    if let Some(auth) = nc.common_authorized {
        let common = Uuid::now_v7();
        sqlx::query!("INSERT INTO share_classes (id, company_id, name, kind, authorized) VALUES ($1, $2, 'Common', 'common', $3)", common, id, auth).execute(&mut *conn).await?;
        if let Some((pname, reserved)) = &nc.pool {
            let pool = Uuid::now_v7();
            sqlx::query!("INSERT INTO share_classes (id, company_id, name, kind, underlying_class_id) VALUES ($1, $2, $3, 'option_pool', $4)", pool, id, pname, common)
                .execute(&mut *conn)
                .await?;
            if *reserved > 0 {
                let company = db::lock_company(conn, id).await?;
                let l = Ledger::load(conn, company.clone()).await?;
                let date = nc.incorporation_date.unwrap_or_else(today);
                let input = json!({"type": "authorize_pool", "effectiveDate": date.to_string(), "poolClassId": pool, "quantity": reserved, "note": "Initial option pool reserve"});
                let c = check(&Ctx::from_ledger(&l, &[], today()), &input, "/optionPool", Uuid::now_v7(), company.next_seq);
                if c.has_errors() {
                    return Err(ApiError::validation(c.errors));
                }
                let d = c.draft.ok_or_else(ApiError::internal)?;
                insert_draft(conn, id, &d, user, None, None).await?;
                db::bump(conn, id, true, 1).await?;
            }
        }
    }
    Ok(id)
}

#[utoipa::path(post, path = "/companies", tag = "Companies", operation_id = "createCompany", request_body = CompanyCreate,
    responses((status = 201, body = Company), (status = 422, body = Problem)))]
pub async fn create(State(st): State<AppState>, user: CurrentUser, ApiJson(body): ApiJson<Value>) -> ApiResult<Response> {
    let nc = parse_create(&body).map_err(ApiError::validation)?;
    let mut tx = st.pool.begin().await?;
    let id = insert_company(&mut tx, &nc, user.id).await?;
    let row = db::company(&mut tx, id).await?;
    let dto = company_dto(&mut tx, row).await?;
    tx.commit().await?;
    tracing::info!(company = %id, "company created");
    Ok(json_with(StatusCode::CREATED, vec![(header::LOCATION, format!("/api/companies/{id}"))], dto))
}

#[utoipa::path(post, path = "/demo-data", tag = "Companies", operation_id = "loadDemoData",
    responses((status = 201, body = CompanyPage), (status = 403, body = Problem), (status = 409, body = Problem)))]
pub async fn demo(State(st): State<AppState>, user: CurrentUser) -> ApiResult<Response> {
    user.require_admin()?;
    let mut tx = st.pool.begin().await?;
    let ids = crate::seed::load_demo(&mut tx, user.id).await?;
    let mut items = Vec::new();
    for id in ids {
        let row = db::company(&mut tx, id).await?;
        items.push(company_dto(&mut tx, row).await?);
    }
    tx.commit().await?;
    let total = items.len() as i64;
    Ok(json_with(StatusCode::CREATED, vec![], CompanyPage { items, next_cursor: None, total }))
}

#[utoipa::path(get, path = "/companies/{companyId}", tag = "Companies", operation_id = "getCompany", params(("companyId" = Uuid, Path,)),
    responses((status = 200, body = Company), (status = 404, body = Problem)))]
pub async fn get(State(st): State<AppState>, _u: CurrentUser, Path(cid): Path<Uuid>) -> ApiResult<Response> {
    let mut conn = st.pool.acquire().await?;
    let row = db::company(&mut conn, cid).await?;
    let dto = company_dto(&mut conn, row).await?;
    Ok(json_with(StatusCode::OK, vec![crate::http::etag(dto.ledger_version)], dto))
}

#[utoipa::path(patch, path = "/companies/{companyId}", tag = "Companies", operation_id = "updateCompany", params(("companyId" = Uuid, Path,)), request_body = CompanyUpdate,
    responses((status = 200, body = Company), (status = 404, body = Problem), (status = 422, body = Problem)))]
pub async fn update(State(st): State<AppState>, _u: CurrentUser, Path(cid): Path<Uuid>, ApiJson(body): ApiJson<Value>) -> ApiResult<Response> {
    let mut tx = st.pool.begin().await?;
    let row = db::lock_company(&mut tx, cid).await?;
    let obj = body.as_object().ok_or_else(|| ApiError::bad_request("Send a JSON object."))?;
    if !obj.keys().any(|k| ["name", "currency", "incorporationDate"].contains(&k.as_str())) {
        return Err(ApiError::field("", "required", "Change at least one setting.", json!({})));
    }
    let mut f = Fields::new(&body, "");
    let name = if obj.contains_key("name") { f.str_req("name", 120, "Enter a company name.", "Keep the name under 120 characters.") } else { None };
    let currency = match obj.get("currency") {
        None => None,
        Some(Value::String(s)) if s.len() == 3 && s.bytes().all(|b| b.is_ascii_uppercase()) => Some(s.clone()),
        Some(_) => {
            f.push("currency", "invalid_format", "Choose a currency, like USD.", json!({}));
            None
        }
    };
    let inc_present = obj.contains_key("incorporationDate");
    let inc = f.date_opt("incorporationDate", "Enter a date, like 2023-01-17.");
    let current = company_dto(&mut tx, row.clone()).await?;
    if let Some(n) = &name {
        if name_taken(&mut tx, n, Some(cid)).await? {
            f.push("name", "name_taken", format!("A company named “{n}” already exists. Use a different name."), json!({"name": n}));
        }
    }
    if let Some(c) = &currency {
        if *c != row.currency && current.currency_locked {
            f.push("currency", "currency_locked", "Currency is locked because the ledger has priced transactions.", json!({}));
        }
    }
    if let Some(d) = inc {
        if d > today() {
            f.push("incorporationDate", "future_date", "Incorporation date can't be in the future.", json!({}));
        } else {
            let first = sqlx::query_scalar!("SELECT min(effective_date) FROM transactions WHERE company_id = $1 AND status = 'active'", cid).fetch_one(&mut *tx).await?;
            if let Some(first) = first {
                if first < d {
                    f.push("incorporationDate", "before_incorporation", format!("The ledger has transactions dated {first}, before this incorporation date."), json!({"date": first.to_string()}));
                }
            }
        }
    }
    if !f.errs.is_empty() {
        return Err(ApiError::validation(f.errs));
    }
    let new_name = name.unwrap_or(row.name.clone());
    let slug = if new_name != row.name { unique_slug(&mut tx, &new_name, Some(cid)).await? } else { row.slug.clone() };
    let new_inc = if inc_present { inc } else { row.incorporation_date };
    sqlx::query!(
        "UPDATE companies SET name = $2, slug = $3, currency = $4, incorporation_date = $5, data_version = data_version + 1, updated_at = now() WHERE id = $1",
        cid,
        new_name,
        slug,
        currency.unwrap_or(row.currency.clone()),
        new_inc
    )
    .execute(&mut *tx)
    .await?;
    let row = db::company(&mut tx, cid).await?;
    let dto = company_dto(&mut tx, row).await?;
    tx.commit().await?;
    Ok(json_with(StatusCode::OK, vec![], dto))
}

#[utoipa::path(delete, path = "/companies/{companyId}", tag = "Companies", operation_id = "deleteCompany", params(("companyId" = Uuid, Path,)),
    responses((status = 204, description = "Deleted."), (status = 403, body = Problem), (status = 404, body = Problem)))]
pub async fn delete(State(st): State<AppState>, user: CurrentUser, Path(cid): Path<Uuid>) -> ApiResult<StatusCode> {
    user.require_admin()?;
    let n = sqlx::query!("DELETE FROM companies WHERE id = $1", cid).execute(&st.pool).await?.rows_affected();
    if n == 0 {
        return Err(ApiError::not_found());
    }
    tracing::info!(company = %cid, user = %user.username, "company deleted");
    Ok(StatusCode::NO_CONTENT)
}

// ------------------------------------------------------------------ cap table

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AsOfQuery {
    pub as_of: Option<String>,
}

/// Builds the CapTable DTO for a loaded ledger.
pub fn cap_table_dto(l: &Ledger, as_of: chrono::NaiveDate) -> ApiResult<CapTable> {
    let (st, ct) = l.project(as_of)?;
    let last = st.last_priced.as_ref().map(|p| LastPricedRound {
        price_per_share: fmt_price(&p.price),
        share_class_id: p.class,
        class_name: l.class_name(p.class),
        effective_date: p.date,
        transaction_id: p.tx,
    });
    Ok(CapTable {
        company_id: l.company.id,
        as_of,
        ledger_version: l.company.ledger_version,
        data_version: l.company.data_version,
        computed_at: Utc::now(),
        engine_version: tranche_engine::ENGINE_VERSION.into(),
        totals: CapTableTotals {
            outstanding_shares: ct.os,
            options_outstanding: ct.options_outstanding,
            pool_available: ct.pool_available,
            fully_diluted_shares: ct.fd,
            safe_estimate_shares: ct.safe_estimate_shares,
            safe_principal: fmt_money(&ct.safe_principal),
            liquidation_preference: fmt_money(&ct.liquidation_preference),
        },
        last_priced_round: last,
        stakeholders: ct
            .holders
            .iter()
            .map(|h| CapTableHolderRow {
                stakeholder_id: h.id,
                name: h.name.clone(),
                kind: h.kind.clone(),
                group: h.group.as_str().into(),
                holdings: h.holdings.iter().map(|x| Holding { share_class_id: x.class, shares: x.shares, as_converted_shares: x.as_converted }).collect(),
                options: HolderOptions { outstanding: h.options_outstanding, vested: h.options_vested, unvested: h.options_unvested },
                os_shares: h.os,
                fd_shares: h.fd,
                os_pct: fmt_ratio(&h.os_pct),
                fd_pct: fmt_ratio(&h.fd_pct),
                safe_principal: fmt_money(&h.safe_principal),
                safe_estimate_shares: h.safe_estimate,
            })
            .collect(),
        groups: ct.groups.iter().map(|g| CapTableGroupRow { group: g.group.as_str().into(), os_shares: g.os, fd_shares: g.fd, os_pct: fmt_ratio(&g.os_pct), fd_pct: fmt_ratio(&g.fd_pct) }).collect(),
        classes: ct
            .classes
            .iter()
            .map(|c| CapTableClassRow {
                share_class_id: c.id,
                name: c.name.clone(),
                kind: c.kind.as_str().into(),
                seniority: c.seniority,
                authorized: c.authorized,
                issued: c.issued,
                as_converted_shares: c.as_converted,
                options_outstanding: c.options_outstanding,
                pool_available: c.pool_available,
                fd_shares: c.fd,
                fd_pct: fmt_ratio(&c.fd_pct),
                os_pct: fmt_ratio(&c.os_pct),
                liquidation_preference: fmt_money(&c.liquidation_preference),
            })
            .collect(),
        pools: ct
            .pools
            .iter()
            .map(|p| PoolStats {
                share_class_id: p.id,
                name: p.name.clone(),
                reserved: p.reserved,
                granted: p.granted,
                exercised: p.exercised,
                cancelled_returned: p.cancelled_returned,
                outstanding: p.outstanding,
                available: p.available,
                fd_pct: fmt_ratio(&p.fd_pct),
            })
            .collect(),
        timeline: l.timeline(),
    })
}

#[utoipa::path(get, path = "/companies/{companyId}/cap-table", tag = "Cap table", operation_id = "getCapTable",
    params(("companyId" = Uuid, Path,), ("asOf" = Option<String>, Query,), ("If-None-Match" = Option<String>, Header,)),
    responses((status = 200, body = CapTable), (status = 304, description = "Not modified."), (status = 400, body = Problem), (status = 404, body = Problem)))]
pub async fn cap_table(State(st): State<AppState>, _u: CurrentUser, Path(cid): Path<Uuid>, Query(qs): Query<AsOfQuery>, headers: HeaderMap) -> ApiResult<Response> {
    let as_of = query_date(qs.as_of.as_deref(), "asOf")?.unwrap_or_else(today);
    let mut conn = st.pool.acquire().await?;
    let company = db::company(&mut conn, cid).await?;
    let tag = format!("W/\"{}:{}\"", company.data_version, as_of);
    if none_match(&headers, &tag) {
        return Ok(not_modified(&tag));
    }
    let l = Ledger::load(&mut conn, company).await?;
    let dto = cap_table_dto(&l, as_of)?;
    Ok(json_with(StatusCode::OK, vec![(header::ETAG, tag)], dto))
}

/// Pool classes of a ledger (first is the default top-up target).
pub fn pool_ids(l: &Ledger) -> Vec<Uuid> {
    l.defs.iter().filter(|c| c.kind == ClassKind::OptionPool).map(|c| c.id).collect()
}
