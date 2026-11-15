//! Ledger endpoints: append-only transactions, dry-run validation, CSV export, correction, void,
//! grants and SAFEs (F5, F6, F8).

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::PgConnection;
use tranche_engine::num::{fmt_money, fmt_price, fmt_ratio, fmt_ratio_short, parse_decimal};
use uuid::Uuid;

use crate::auth::CurrentUser;
use crate::check::{changed_fields, check, Ctx, Draft};
use crate::db::{self, today, CompanyRow, Ledger, TxRow};
use crate::dto::*;
use crate::error::{ApiError, ApiResult};
use crate::http::{decode_cursor, encode_cursor, etag, if_match, json_with, query_date, query_uuid, ApiJson};
use crate::AppState;

// ------------------------------------------------------------------ shared write helpers

/// Checks `If-Match` against the locked company (428 / 412 with the transactions appended since).
pub async fn require_ledger_version(conn: &mut PgConnection, headers: &HeaderMap, company: &CompanyRow) -> ApiResult<()> {
    let v = if_match(headers)?;
    if v == Some(company.ledger_version) {
        return Ok(());
    }
    let behind = v.map(|v| (company.ledger_version - v).clamp(0, 20)).unwrap_or(5);
    let recent = sqlx::query!(
        r#"SELECT id, seq, type::text AS "t!", effective_date FROM transactions WHERE company_id = $1 ORDER BY seq DESC LIMIT $2"#,
        company.id,
        behind
    )
    .fetch_all(&mut *conn)
    .await?;
    let refs = recent.into_iter().rev().map(|r| TxRef { transaction_id: r.id, seq: r.seq, type_: r.t, effective_date: r.effective_date }).collect();
    Err(ApiError::ledger_conflict(company.ledger_version, refs))
}

/// Inserts a checked draft as a new active transaction.
pub async fn insert_draft(conn: &mut PgConnection, company: Uuid, d: &Draft, user: Uuid, replaces: Option<Uuid>, import_id: Option<Uuid>) -> ApiResult<()> {
    let derived = serde_json::to_value(&d.derived).unwrap_or(json!({}));
    sqlx::query!(
        "INSERT INTO transactions (id, company_id, seq, effective_date, type, payload, derived, stakeholder_id, counterparty_id,
                                   share_class_id, ref_tx_id, certificate_id, note, replaces_tx_id, import_id, created_by)
         VALUES ($1, $2, $3, $4, $5::text::tx_type, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)",
        d.tx.id,
        company,
        d.tx.seq,
        d.date,
        d.tx_type,
        d.payload,
        derived,
        d.stakeholder_id,
        d.counterparty_id,
        d.share_class_id,
        d.ref_tx_id,
        d.certificate_id,
        d.note,
        replaces,
        import_id,
        user
    )
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn void_row(conn: &mut PgConnection, id: Uuid, reason: &str, user: Uuid) -> ApiResult<()> {
    sqlx::query!("UPDATE transactions SET status = 'voided', void_reason = $2, voided_at = now(), voided_by = $3 WHERE id = $1 AND status = 'active'", id, reason, user)
        .execute(conn)
        .await?;
    Ok(())
}

/// 422 or 409 from a checked draft.
fn draft_error(c: &crate::check::Checked) -> Option<ApiError> {
    if c.has_errors() {
        return Some(ApiError::validation(c.errors.clone()));
    }
    if let Some(first) = c.invariant.first() {
        let detail = format!("With this change, transaction #{} on its date fails: {}", first.seq.unwrap_or(0), first.message);
        let mut e = ApiError::new(StatusCode::CONFLICT, "ledger_invariant").detail(detail);
        e.errors = c.invariant.clone();
        return Some(e);
    }
    None
}

/// Active transactions that reference `id` (exercise of a grant, conversion of a SAFE).
fn ref_dependents(l: &Ledger, id: Uuid) -> Vec<TxRef> {
    l.active().filter(|r| r.ref_tx_id == Some(id)).map(TxRow::tx_ref).collect()
}

fn dependents_error(type_label: &str, deps: Vec<TxRef>) -> ApiError {
    let list: Vec<String> = deps.iter().map(|d| format!("#{}", d.seq)).collect();
    ApiError::new(StatusCode::CONFLICT, "void_has_dependents")
        .detail(format!("This {type_label} has {} later dependent transaction(s): {}.", deps.len(), list.join(", ")))
        .with("dependents", serde_json::to_value(deps).unwrap_or(json!([])))
}

fn type_label(t: &str) -> &'static str {
    match t {
        "issue_shares" => "issuance",
        "grant_options" => "grant",
        "exercise" => "exercise",
        "transfer" => "transfer",
        "cancel" => "cancellation",
        "issue_safe" => "SAFE",
        "convert" => "conversion",
        _ => "pool increase",
    }
}

/// Dependents of `target`: rows that reference it, else rows the replay breaks without it.
fn dependents_of(l: &Ledger, target: &TxRow) -> Vec<TxRef> {
    let deps = ref_dependents(l, target.id);
    if !deps.is_empty() {
        return deps;
    }
    let ctx = Ctx::from_ledger(l, &[target.id], today());
    match tranche_engine::ledger::replay(&ctx.classes, &ctx.txs, None) {
        Err(e) => l.row(e.tx).map(|r| vec![r.tx_ref()]).unwrap_or_default(),
        Ok(_) => vec![],
    }
}

// ------------------------------------------------------------------ list

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TxQuery {
    #[serde(rename = "type")]
    pub type_: Option<String>,
    pub stakeholder_id: Option<String>,
    pub share_class_id: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub q: Option<String>,
    pub status: Option<String>,
    pub import_id: Option<String>,
    pub sort: Option<String>,
    pub limit: Option<String>,
    pub cursor: Option<String>,
}

struct TxFilter {
    types: Option<Vec<String>>,
    stakeholder: Option<Uuid>,
    class: Option<Uuid>,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
    q: Option<String>,
    status: Option<String>,
    import: Option<Uuid>,
    asc: bool,
    fingerprint: String,
}

fn parse_filter(qs: &TxQuery, default_status: &str) -> ApiResult<TxFilter> {
    let types = match qs.type_.as_deref().filter(|s| !s.is_empty()) {
        None => None,
        Some(s) => {
            let v: Vec<String> = s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
            if let Some(bad) = v.iter().find(|t| !TransactionType::ALL.contains(&t.as_str())) {
                return Err(ApiError::bad_request(format!("Unknown transaction type `{bad}`.")));
            }
            Some(v)
        }
    };
    let from = query_date(qs.from.as_deref(), "from")?;
    let to = query_date(qs.to.as_deref(), "to")?;
    if let (Some(a), Some(b)) = (from, to) {
        if b < a {
            return Err(ApiError::new(StatusCode::BAD_REQUEST, "date_range_invalid").detail("The ‘to’ date must be on or after the ‘from’ date."));
        }
    }
    let status = qs.status.clone().unwrap_or_else(|| default_status.to_string());
    if !["active", "voided", "all"].contains(&status.as_str()) {
        return Err(ApiError::bad_request("`status` must be active, voided or all."));
    }
    let sort = qs.sort.clone().unwrap_or_else(|| "effectiveDate.desc".into());
    if sort != "effectiveDate.desc" && sort != "effectiveDate.asc" {
        return Err(ApiError::bad_request("`sort` must be effectiveDate.desc or effectiveDate.asc."));
    }
    let q = qs.q.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(|s| {
        if s.chars().count() > 200 {
            Err(ApiError::bad_request("`q` is limited to 200 characters."))
        } else {
            Ok(format!("%{}%", s.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")))
        }
    });
    let q = q.transpose()?;
    let stakeholder = query_uuid(qs.stakeholder_id.as_deref(), "stakeholderId")?;
    let class = query_uuid(qs.share_class_id.as_deref(), "shareClassId")?;
    let import = query_uuid(qs.import_id.as_deref(), "importId")?;
    let fingerprint = format!("{types:?}|{stakeholder:?}|{class:?}|{from:?}|{to:?}|{q:?}|{status}|{import:?}|{sort}");
    Ok(TxFilter {
        types,
        stakeholder,
        class,
        from,
        to,
        q,
        status: (status != "all").then_some(status),
        import,
        asc: sort == "effectiveDate.asc",
        fingerprint,
    })
}

async fn query_txs(conn: &mut PgConnection, company: Uuid, f: &TxFilter, after: Option<(NaiveDate, i64)>, limit: i64) -> ApiResult<Vec<TxRow>> {
    let (kd, ks) = (after.map(|a| a.0), after.map(|a| a.1));
    let rows = if f.asc {
        sqlx::query_as!(
            TxRow,
            r#"SELECT t.id, t.seq, t.effective_date, t.type::text AS "tx_type!", t.payload, t.derived,
                      t.stakeholder_id, t.counterparty_id, t.share_class_id, t.ref_tx_id, t.certificate_id, t.note,
                      t.status::text AS "status!", t.replaces_tx_id,
                      (SELECT r.id FROM transactions r WHERE r.replaces_tx_id = t.id ORDER BY r.seq LIMIT 1) AS replaced_by,
                      t.void_reason, t.voided_at, t.voided_by, vu.display_name AS "voided_by_name?",
                      t.import_id, t.created_at, t.created_by, cu.display_name AS created_by_name
               FROM transactions t JOIN users cu ON cu.id = t.created_by LEFT JOIN users vu ON vu.id = t.voided_by
               WHERE t.company_id = $1
                 AND ($2::text[] IS NULL OR t.type::text = ANY($2))
                 AND ($3::uuid IS NULL OR t.stakeholder_id = $3 OR t.counterparty_id = $3)
                 AND ($4::uuid IS NULL OR t.share_class_id = $4)
                 AND ($5::date IS NULL OR t.effective_date >= $5)
                 AND ($6::date IS NULL OR t.effective_date <= $6)
                 AND ($7::text IS NULL OR t.note ILIKE $7 OR t.certificate_id ILIKE $7 OR EXISTS (
                        SELECT 1 FROM stakeholders s WHERE (s.id = t.stakeholder_id OR s.id = t.counterparty_id) AND s.name ILIKE $7))
                 AND ($8::text IS NULL OR t.status::text = $8)
                 AND ($9::uuid IS NULL OR t.import_id = $9)
                 AND ($10::date IS NULL OR (t.effective_date, t.seq) > ($10, $11::bigint))
               ORDER BY t.effective_date ASC, t.seq ASC LIMIT $12"#,
            company,
            f.types.as_deref(),
            f.stakeholder,
            f.class,
            f.from,
            f.to,
            f.q,
            f.status,
            f.import,
            kd,
            ks,
            limit
        )
        .fetch_all(conn)
        .await?
    } else {
        sqlx::query_as!(
            TxRow,
            r#"SELECT t.id, t.seq, t.effective_date, t.type::text AS "tx_type!", t.payload, t.derived,
                      t.stakeholder_id, t.counterparty_id, t.share_class_id, t.ref_tx_id, t.certificate_id, t.note,
                      t.status::text AS "status!", t.replaces_tx_id,
                      (SELECT r.id FROM transactions r WHERE r.replaces_tx_id = t.id ORDER BY r.seq LIMIT 1) AS replaced_by,
                      t.void_reason, t.voided_at, t.voided_by, vu.display_name AS "voided_by_name?",
                      t.import_id, t.created_at, t.created_by, cu.display_name AS created_by_name
               FROM transactions t JOIN users cu ON cu.id = t.created_by LEFT JOIN users vu ON vu.id = t.voided_by
               WHERE t.company_id = $1
                 AND ($2::text[] IS NULL OR t.type::text = ANY($2))
                 AND ($3::uuid IS NULL OR t.stakeholder_id = $3 OR t.counterparty_id = $3)
                 AND ($4::uuid IS NULL OR t.share_class_id = $4)
                 AND ($5::date IS NULL OR t.effective_date >= $5)
                 AND ($6::date IS NULL OR t.effective_date <= $6)
                 AND ($7::text IS NULL OR t.note ILIKE $7 OR t.certificate_id ILIKE $7 OR EXISTS (
                        SELECT 1 FROM stakeholders s WHERE (s.id = t.stakeholder_id OR s.id = t.counterparty_id) AND s.name ILIKE $7))
                 AND ($8::text IS NULL OR t.status::text = $8)
                 AND ($9::uuid IS NULL OR t.import_id = $9)
                 AND ($10::date IS NULL OR (t.effective_date, t.seq) < ($10, $11::bigint))
               ORDER BY t.effective_date DESC, t.seq DESC LIMIT $12"#,
            company,
            f.types.as_deref(),
            f.stakeholder,
            f.class,
            f.from,
            f.to,
            f.q,
            f.status,
            f.import,
            kd,
            ks,
            limit
        )
        .fetch_all(conn)
        .await?
    };
    Ok(rows)
}

async fn count_txs(conn: &mut PgConnection, company: Uuid, f: &TxFilter) -> ApiResult<i64> {
    Ok(sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM transactions t
           WHERE t.company_id = $1
             AND ($2::text[] IS NULL OR t.type::text = ANY($2))
             AND ($3::uuid IS NULL OR t.stakeholder_id = $3 OR t.counterparty_id = $3)
             AND ($4::uuid IS NULL OR t.share_class_id = $4)
             AND ($5::date IS NULL OR t.effective_date >= $5)
             AND ($6::date IS NULL OR t.effective_date <= $6)
             AND ($7::text IS NULL OR t.note ILIKE $7 OR t.certificate_id ILIKE $7 OR EXISTS (
                    SELECT 1 FROM stakeholders s WHERE (s.id = t.stakeholder_id OR s.id = t.counterparty_id) AND s.name ILIKE $7))
             AND ($8::text IS NULL OR t.status::text = $8)
             AND ($9::uuid IS NULL OR t.import_id = $9)"#,
        company,
        f.types.as_deref(),
        f.stakeholder,
        f.class,
        f.from,
        f.to,
        f.q,
        f.status,
        f.import
    )
    .fetch_one(conn)
    .await?)
}

#[utoipa::path(get, path = "/companies/{companyId}/transactions", tag = "Ledger", operation_id = "listTransactions",
    params(("companyId" = Uuid, Path,), ("type" = Option<String>, Query,), ("stakeholderId" = Option<Uuid>, Query,), ("shareClassId" = Option<Uuid>, Query,),
           ("from" = Option<String>, Query,), ("to" = Option<String>, Query,), ("q" = Option<String>, Query,), ("status" = Option<String>, Query,),
           ("importId" = Option<Uuid>, Query,), ("sort" = Option<String>, Query,), ("limit" = Option<i64>, Query,), ("cursor" = Option<String>, Query,)),
    responses((status = 200, body = TransactionPage), (status = 400, body = Problem), (status = 404, body = Problem)))]
pub async fn list(State(st): State<AppState>, _u: CurrentUser, Path(cid): Path<Uuid>, Query(qs): Query<TxQuery>) -> ApiResult<Response> {
    let f = parse_filter(&qs, "active")?;
    let limit = match qs.limit.as_deref() {
        None | Some("") => 50,
        Some(s) => s.parse::<i64>().ok().filter(|n| (1..=200).contains(n)).ok_or_else(|| ApiError::bad_request("`limit` must be between 1 and 200."))?,
    };
    let after = match qs.cursor.as_deref().filter(|s| !s.is_empty()) {
        None => None,
        Some(c) => {
            let k = decode_cursor(c, &f.fingerprint)?;
            let d = k.get(0).and_then(Value::as_str).and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
            let s = k.get(1).and_then(Value::as_i64);
            match (d, s) {
                (Some(d), Some(s)) => Some((d, s)),
                _ => return Err(ApiError::new(StatusCode::BAD_REQUEST, "cursor_invalid").detail("Malformed cursor.")),
            }
        }
    };
    let mut conn = st.pool.acquire().await?;
    let company = db::company(&mut conn, cid).await?;
    let mut rows = query_txs(&mut conn, cid, &f, after, limit + 1).await?;
    let total = count_txs(&mut conn, cid, &f).await?;
    let next = if rows.len() as i64 > limit {
        rows.truncate(limit as usize);
        rows.last().map(|r| encode_cursor(json!([r.effective_date.to_string(), r.seq]), &f.fingerprint))
    } else {
        None
    };
    let page = TransactionPage { items: rows.iter().map(TxRow::to_dto).collect(), ledger_version: company.ledger_version, next_cursor: next, total };
    Ok(json_with(StatusCode::OK, vec![etag(company.ledger_version)], page))
}

// ------------------------------------------------------------------ create / validate

#[utoipa::path(post, path = "/companies/{companyId}/transactions", tag = "Ledger", operation_id = "createTransaction",
    params(("companyId" = Uuid, Path,), ("If-Match" = String, Header,)), request_body = TransactionInput,
    responses((status = 201, body = TransactionWriteResult), (status = 404, body = Problem), (status = 409, body = Problem), (status = 412, body = Problem), (status = 422, body = Problem), (status = 428, body = Problem)))]
pub async fn create(State(st): State<AppState>, user: CurrentUser, Path(cid): Path<Uuid>, headers: HeaderMap, ApiJson(body): ApiJson<Value>) -> ApiResult<Response> {
    let mut tx = st.pool.begin().await?;
    let company = db::lock_company(&mut tx, cid).await?;
    require_ledger_version(&mut tx, &headers, &company).await?;
    let l = Ledger::load(&mut tx, company.clone()).await?;
    let ctx = Ctx::from_ledger(&l, &[], today());
    let c = check(&ctx, &body, "", Uuid::now_v7(), company.next_seq);
    if let Some(e) = draft_error(&c) {
        return Err(e);
    }
    let d = c.draft.ok_or_else(ApiError::internal)?;
    insert_draft(&mut tx, cid, &d, user.id, None, None).await?;
    let v = db::bump(&mut tx, cid, true, 1).await?;
    let row = db::tx_by_id(&mut tx, cid, d.tx.id).await?;
    tx.commit().await?;
    tracing::info!(company = %cid, seq = row.seq, tx_type = %row.tx_type, "transaction appended");
    Ok(json_with(StatusCode::CREATED, vec![etag(v)], TransactionWriteResult { transaction: row.to_dto(), ledger_version: v }))
}

#[utoipa::path(post, path = "/companies/{companyId}/transactions/validate", tag = "Ledger", operation_id = "validateTransaction",
    params(("companyId" = Uuid, Path,)), request_body = ValidateRequest,
    responses((status = 200, body = ValidateResult), (status = 404, body = Problem)))]
pub async fn validate(State(st): State<AppState>, _u: CurrentUser, Path(cid): Path<Uuid>, ApiJson(body): ApiJson<Value>) -> ApiResult<Response> {
    let draft = body.get("transaction").filter(|v| v.is_object()).ok_or_else(|| ApiError::bad_request("Send `transaction` as an object."))?;
    let replaces = match body.get("replacesTransactionId") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_str().and_then(|s| Uuid::parse_str(s).ok()).ok_or_else(|| ApiError::bad_request("`replacesTransactionId` must be a UUID."))?),
    };
    let mut conn = st.pool.acquire().await?;
    let l = Ledger::load_id(&mut conn, cid).await?;
    let mut extra_errors = Vec::new();
    let exclude: Vec<Uuid> = match replaces {
        Some(r) => {
            let row = l.row(r).ok_or_else(ApiError::not_found)?;
            let deps = dependents_of(&l, row);
            if !deps.is_empty() {
                let seqs: Vec<String> = deps.iter().map(|d| format!("#{}", d.seq)).collect();
                extra_errors.push(FieldError::new("", "void_has_dependents", format!("This {} has {} later dependent transaction(s): {}. Void or edit those first, then change this one.", type_label(&row.tx_type), deps.len(), seqs.join(", ")), json!({"seqs": deps.iter().map(|d| d.seq).collect::<Vec<_>>()})));
            }
            vec![r]
        }
        None => vec![],
    };
    let ctx = Ctx::from_ledger(&l, &exclude, today());
    let c = check(&ctx, draft, "", Uuid::now_v7(), l.company.next_seq);
    let mut errors = c.errors.clone();
    errors.extend(c.invariant.clone());
    errors.extend(extra_errors);
    let valid = !errors.iter().any(|e| !e.is_warning());
    let res = ValidateResult { valid, ledger_version: l.company.ledger_version, errors, derived: c.derived, impact: if valid { c.impact } else { None } };
    Ok(json_with(StatusCode::OK, vec![etag(l.company.ledger_version)], res))
}

// ------------------------------------------------------------------ export

const CSV_HEADER: [&str; 31] = [
    "seq", "date", "type", "stakeholder", "stakeholder_external_id", "stakeholder_type", "counterparty", "counterparty_external_id", "share_class", "quantity",
    "price_per_share", "amount", "grant_ref", "safe_ref", "strike_price", "vesting_start", "vesting_months", "cliff_months", "vesting_frequency",
    "expiration_date", "option_type", "valuation_cap", "discount", "conversion_price", "reason", "return_to_pool", "certificate_id", "ref", "status",
    "void_reason", "note",
];

pub fn csv_header() -> &'static [&'static str] {
    &CSV_HEADER
}

/// Columns of `CSV_HEADER` written as numbers or dates (seq, date, quantity, price_per_share,
/// amount, strike_price, vesting_start, vesting_months, cliff_months, expiration_date,
/// valuation_cap, discount, conversion_price). They are never prefixed, so a negative quantity
/// stays a number.
const CSV_NUMERIC_COLUMNS: [usize; 13] = [0, 1, 9, 10, 11, 14, 15, 16, 17, 19, 21, 22, 23];

/// Characters that make a spreadsheet treat a cell as a formula (or that some sheets strip first).
const FORMULA_LEAD: [char; 6] = ['=', '+', '-', '@', '\t', '\r'];

/// CSV formula-injection guard (OWASP): a text cell starting with `= + - @ \t \r` is written with a
/// leading `'`, so Excel / Sheets / LibreOffice show it as text instead of evaluating it.
pub fn csv_text_cell(v: String) -> String {
    if v.starts_with(FORMULA_LEAD) {
        format!("'{v}")
    } else {
        v
    }
}

/// Reverses [`csv_text_cell`] on import: a leading `'` followed by one of `= + - @ \t \r` is
/// removed, so an exported ledger imports unchanged. Other cells (including a lone `'` or `'abc`)
/// are left as they are.
pub fn csv_untext_cell(v: &str) -> &str {
    match v.strip_prefix('\'') {
        Some(rest) if rest.starts_with(FORMULA_LEAD) => rest,
        _ => v,
    }
}

#[utoipa::path(get, path = "/companies/{companyId}/transactions.csv", tag = "Ledger", operation_id = "exportTransactionsCsv",
    params(("companyId" = Uuid, Path,), ("type" = Option<String>, Query,), ("stakeholderId" = Option<Uuid>, Query,), ("shareClassId" = Option<Uuid>, Query,),
           ("from" = Option<String>, Query,), ("to" = Option<String>, Query,), ("q" = Option<String>, Query,), ("status" = Option<String>, Query,)),
    responses((status = 200, content_type = "text/csv", body = String), (status = 400, body = Problem), (status = 404, body = Problem)))]
pub async fn export_csv(State(st): State<AppState>, _u: CurrentUser, Path(cid): Path<Uuid>, Query(mut qs): Query<TxQuery>) -> ApiResult<Response> {
    qs.sort = Some("effectiveDate.asc".into());
    qs.import_id = None;
    let f = parse_filter(&qs, "all")?;
    let mut conn = st.pool.acquire().await?;
    let l = Ledger::load_id(&mut conn, cid).await?;
    let rows = query_txs(&mut conn, cid, &f, None, i64::MAX).await?;
    let mut w = csv::Writer::from_writer(Vec::new());
    let _ = w.write_record(CSV_HEADER);
    let g = |p: &Value, k: &str| -> String {
        match p.get(k) {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            Some(Value::Bool(b)) => b.to_string(),
            _ => String::new(),
        }
    };
    for r in &rows {
        let p = &r.payload;
        let holder = r.stakeholder_id.and_then(|h| l.holder(h));
        let cp = r.counterparty_id.and_then(|h| l.holder(h));
        let class = r.share_class_id.map(|c| l.class_name(c)).unwrap_or_default();
        let qty = match r.tx_type.as_str() {
            "convert" => r.derived.get("sharesIssued").and_then(Value::as_i64).map(|n| n.to_string()).unwrap_or_default(),
            "issue_safe" => String::new(),
            _ => g(p, "quantity"),
        };
        let price = match r.tx_type.as_str() {
            "convert" => g(p, "roundPricePerShare"),
            _ => g(p, "pricePerShare"),
        };
        let amount = match r.tx_type.as_str() {
            "issue_safe" => g(p, "principal"),
            _ => r.derived.get("amount").and_then(Value::as_str).unwrap_or("").to_string(),
        };
        let discount = p.get("discount").and_then(Value::as_str).and_then(parse_decimal).map(|d| fmt_ratio_short(&(d * tranche_engine::num::q(100)))).unwrap_or_default();
        let rec = vec![
            r.seq.to_string(),
            r.effective_date.to_string(),
            r.tx_type.clone(),
            holder.map(|h| h.name.clone()).unwrap_or_default(),
            holder.and_then(|h| h.external_id.clone()).unwrap_or_default(),
            holder.map(|h| h.kind.clone()).unwrap_or_default(),
            cp.map(|h| h.name.clone()).unwrap_or_default(),
            cp.and_then(|h| h.external_id.clone()).unwrap_or_default(),
            class,
            qty,
            price,
            amount,
            g(p, "grantId"),
            g(p, "safeId"),
            g(p, "strikePrice"),
            g(p, "vestingStartDate"),
            g(p, "vestingMonths"),
            g(p, "cliffMonths"),
            g(p, "vestingFrequency"),
            g(p, "expirationDate"),
            g(p, "optionType"),
            g(p, "valuationCap"),
            discount,
            r.derived.get("conversionPrice").and_then(Value::as_str).unwrap_or("").to_string(),
            g(p, "reason"),
            g(p, "returnToPool"),
            r.certificate_id.clone().unwrap_or_default(),
            r.id.to_string(),
            r.status.clone(),
            r.void_reason.clone().unwrap_or_default(),
            r.note.clone().unwrap_or_default(),
        ];
        let rec: Vec<String> = rec.into_iter().enumerate().map(|(i, v)| if CSV_NUMERIC_COLUMNS.contains(&i) { v } else { csv_text_cell(v) }).collect();
        let _ = w.write_record(rec);
    }
    let bytes = w.into_inner().map_err(|_| ApiError::internal())?;
    let filename = format!("{}_ledger_{}.csv", l.company.slug, today());
    Ok((
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()), (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{filename}\""))],
        bytes,
    )
        .into_response())
}

// ------------------------------------------------------------------ detail / correction / void

#[utoipa::path(get, path = "/companies/{companyId}/transactions/{transactionId}", tag = "Ledger", operation_id = "getTransaction",
    params(("companyId" = Uuid, Path,), ("transactionId" = Uuid, Path,)),
    responses((status = 200, body = TransactionDetail), (status = 404, body = Problem)))]
pub async fn get(State(st): State<AppState>, _u: CurrentUser, Path((cid, tid)): Path<(Uuid, Uuid)>) -> ApiResult<Response> {
    let mut conn = st.pool.acquire().await?;
    let l = Ledger::load_id(&mut conn, cid).await?;
    let row = l.row(tid).ok_or_else(ApiError::not_found)?;
    // Walk the correction chain back to its root, then forward.
    let mut root = row;
    while let Some(prev) = root.replaces_tx_id.and_then(|p| l.row(p)) {
        root = prev;
    }
    let mut chain = vec![root];
    while let Some(next) = chain.last().and_then(|c| c.replaced_by).and_then(|n| l.row(n)) {
        if chain.iter().any(|c| c.id == next.id) {
            break;
        }
        chain.push(next);
    }
    let history = chain
        .iter()
        .enumerate()
        .map(|(i, r)| HistoryEntry {
            transaction_id: r.id,
            seq: r.seq,
            status: r.status.clone(),
            created_at: r.created_at,
            created_by: UserRef { id: r.created_by, display_name: r.created_by_name.clone() },
            changed_fields: if i == 0 { vec![] } else { changed_fields(&chain[i - 1].payload, &r.payload) },
        })
        .collect();
    let dependents = if row.status == "active" { ref_dependents(&l, row.id) } else { vec![] };
    let detail = TransactionDetail { transaction: row.to_dto(), history, dependents };
    Ok(json_with(StatusCode::OK, vec![etag(l.company.ledger_version)], detail))
}

fn reason(body: &Value, required: bool) -> ApiResult<String> {
    let msg = "Enter a reason of at least 3 characters so the history explains the change.";
    match body.get("reason") {
        None | Some(Value::Null) if !required => Ok("Corrected".into()),
        Some(Value::String(s)) if (3..=500).contains(&s.trim().chars().count()) => Ok(s.trim().to_string()),
        Some(Value::String(s)) if s.trim().chars().count() > 500 => Err(ApiError::field("/reason", "too_long", "Keep the reason under 500 characters.", json!({"max": 500}))),
        Some(Value::String(s)) if !s.trim().is_empty() => Err(ApiError::field("/reason", "out_of_range", msg, json!({"min": 3}))),
        _ => Err(ApiError::field("/reason", "required", msg, json!({"min": 3}))),
    }
}

#[utoipa::path(post, path = "/companies/{companyId}/transactions/{transactionId}/correction", tag = "Ledger", operation_id = "correctTransaction",
    params(("companyId" = Uuid, Path,), ("transactionId" = Uuid, Path,), ("If-Match" = String, Header,)), request_body = CorrectionRequest,
    responses((status = 201, body = CorrectionResult), (status = 404, body = Problem), (status = 409, body = Problem), (status = 412, body = Problem), (status = 422, body = Problem), (status = 428, body = Problem)))]
pub async fn correct(State(st): State<AppState>, user: CurrentUser, Path((cid, tid)): Path<(Uuid, Uuid)>, headers: HeaderMap, ApiJson(body): ApiJson<Value>) -> ApiResult<Response> {
    let mut tx = st.pool.begin().await?;
    let company = db::lock_company(&mut tx, cid).await?;
    let l = Ledger::load(&mut tx, company.clone()).await?;
    let orig = l.row(tid).ok_or_else(ApiError::not_found)?.clone();
    require_ledger_version(&mut tx, &headers, &company).await?;
    let why = reason(&body, false)?;
    let draft = body.get("transaction").filter(|v| v.is_object()).ok_or_else(|| ApiError::field("/transaction", "required", "Send the corrected transaction.", json!({})))?;
    if orig.status != "active" {
        return Err(ApiError::field("", "out_of_range", "This transaction is already voided; record a new transaction instead.", json!({"seq": orig.seq})));
    }
    if draft.get("type").and_then(Value::as_str) != Some(orig.tx_type.as_str()) {
        return Err(ApiError::field("/transaction/type", "invalid_format", "A correction keeps the original transaction type.", json!({"type": orig.tx_type})));
    }
    let deps = ref_dependents(&l, orig.id);
    if !deps.is_empty() {
        return Err(dependents_error(type_label(&orig.tx_type), deps));
    }
    let ctx = Ctx::from_ledger(&l, &[orig.id], today());
    let c = check(&ctx, draft, "/transaction", Uuid::now_v7(), company.next_seq);
    if let Some(e) = draft_error(&c) {
        return Err(e);
    }
    let d = c.draft.ok_or_else(ApiError::internal)?;
    void_row(&mut tx, orig.id, &why, user.id).await?;
    insert_draft(&mut tx, cid, &d, user.id, Some(orig.id), None).await?;
    let v = db::bump(&mut tx, cid, true, 1).await?;
    let voided = db::tx_by_id(&mut tx, cid, orig.id).await?;
    let created = db::tx_by_id(&mut tx, cid, d.tx.id).await?;
    tx.commit().await?;
    tracing::info!(company = %cid, voided = voided.seq, created = created.seq, "transaction corrected");
    Ok(json_with(StatusCode::CREATED, vec![etag(v)], CorrectionResult { voided: voided.to_dto(), created: created.to_dto(), ledger_version: v }))
}

#[utoipa::path(post, path = "/companies/{companyId}/transactions/{transactionId}/void", tag = "Ledger", operation_id = "voidTransaction",
    params(("companyId" = Uuid, Path,), ("transactionId" = Uuid, Path,), ("If-Match" = String, Header,)), request_body = VoidRequest,
    responses((status = 200, body = TransactionWriteResult), (status = 404, body = Problem), (status = 409, body = Problem), (status = 412, body = Problem), (status = 422, body = Problem), (status = 428, body = Problem)))]
pub async fn void(State(st): State<AppState>, user: CurrentUser, Path((cid, tid)): Path<(Uuid, Uuid)>, headers: HeaderMap, ApiJson(body): ApiJson<Value>) -> ApiResult<Response> {
    let mut tx = st.pool.begin().await?;
    let company = db::lock_company(&mut tx, cid).await?;
    let l = Ledger::load(&mut tx, company.clone()).await?;
    let orig = l.row(tid).ok_or_else(ApiError::not_found)?.clone();
    require_ledger_version(&mut tx, &headers, &company).await?;
    let why = reason(&body, true)?;
    if orig.status != "active" {
        return Err(ApiError::field("", "out_of_range", "This transaction is already voided.", json!({"seq": orig.seq})));
    }
    let deps = dependents_of(&l, &orig);
    if !deps.is_empty() {
        return Err(dependents_error(type_label(&orig.tx_type), deps));
    }
    void_row(&mut tx, orig.id, &why, user.id).await?;
    let v = db::bump(&mut tx, cid, true, 0).await?;
    let row = db::tx_by_id(&mut tx, cid, orig.id).await?;
    tx.commit().await?;
    tracing::info!(company = %cid, seq = row.seq, "transaction voided");
    Ok(json_with(StatusCode::OK, vec![etag(v)], TransactionWriteResult { transaction: row.to_dto(), ledger_version: v }))
}

// ------------------------------------------------------------------ grants / SAFEs

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GrantQuery {
    pub as_of: Option<String>,
    pub stakeholder_id: Option<String>,
    pub status: Option<String>,
    pub include: Option<String>,
}

fn grant_status(outstanding: i64, exercised: i64, expired: bool) -> &'static str {
    if outstanding > 0 && expired {
        "expired"
    } else if outstanding > 0 {
        "outstanding"
    } else if exercised > 0 {
        "fully_exercised"
    } else {
        "cancelled"
    }
}

/// Grants as of a date (shared with the explain endpoint).
pub fn grants_as_of(l: &Ledger, as_of: NaiveDate, holder: Option<Uuid>, only_outstanding: bool, schedule: bool) -> ApiResult<Vec<Grant>> {
    let st = l.state(as_of)?;
    let freq_name = |f: u32| match f {
        3 => "quarterly",
        12 => "annually",
        _ => "monthly",
    };
    let mut out = Vec::new();
    for gid in &st.grant_order {
        let Some(g) = st.grants.get(gid) else { continue };
        if holder.is_some_and(|h| h != g.holder) {
            continue;
        }
        let expired = as_of > g.expiration;
        let outstanding = g.outstanding();
        if only_outstanding && (outstanding <= 0 || expired) {
            continue;
        }
        let pool = l.class(g.pool);
        let under = pool.and_then(|p| p.underlying_class_id);
        let row = l.row(g.id);
        out.push(Grant {
            id: g.id,
            seq: g.seq,
            stakeholder: NamedRef { id: g.holder, name: l.holder_name(g.holder) },
            pool_class: NamedRef { id: g.pool, name: l.class_name(g.pool) },
            underlying_class: NamedRef { id: under.unwrap_or(g.pool), name: under.map(|u| l.class_name(u)).unwrap_or_default() },
            grant_date: g.date,
            quantity: g.quantity,
            strike_price: fmt_price(&g.strike),
            option_type: row.and_then(|r| r.payload.get("optionType")).and_then(Value::as_str).unwrap_or("iso").to_string(),
            vesting: GrantVesting { start_date: g.terms.start, months: g.terms.months as i32, cliff_months: g.terms.cliff as i32, frequency: freq_name(g.terms.frequency).into() },
            expiration_date: g.expiration,
            vested: g.vested(as_of),
            exercised: g.exercised,
            cancelled: g.cancelled,
            outstanding,
            exercisable: g.exercisable(as_of),
            unvested: g.unvested(as_of),
            status: grant_status(outstanding, g.exercised, expired).into(),
            exercises: g.exercises.iter().map(|e| GrantExercise { transaction_id: e.tx, seq: e.seq, date: e.date, quantity: e.quantity }).collect(),
            schedule: schedule.then(|| g.terms.schedule().into_iter().map(|(date, vested)| VestingPoint { date, vested }).collect()),
        });
    }
    Ok(out)
}

#[utoipa::path(get, path = "/companies/{companyId}/grants", tag = "Ledger", operation_id = "listGrants",
    params(("companyId" = Uuid, Path,), ("asOf" = Option<String>, Query,), ("stakeholderId" = Option<Uuid>, Query,), ("status" = Option<String>, Query,), ("include" = Option<String>, Query,)),
    responses((status = 200, body = GrantPage), (status = 400, body = Problem), (status = 404, body = Problem)))]
pub async fn grants(State(st): State<AppState>, _u: CurrentUser, Path(cid): Path<Uuid>, Query(qs): Query<GrantQuery>) -> ApiResult<Response> {
    let as_of = query_date(qs.as_of.as_deref(), "asOf")?.unwrap_or_else(today);
    let holder = query_uuid(qs.stakeholder_id.as_deref(), "stakeholderId")?;
    let only = match qs.status.as_deref() {
        None | Some("") | Some("all") => false,
        Some("outstanding") => true,
        Some(_) => return Err(ApiError::bad_request("`status` must be outstanding or all.")),
    };
    let schedule = match qs.include.as_deref() {
        None | Some("") => false,
        Some("schedule") => true,
        Some(_) => return Err(ApiError::bad_request("`include` must be schedule.")),
    };
    let mut conn = st.pool.acquire().await?;
    let l = Ledger::load_id(&mut conn, cid).await?;
    let items = grants_as_of(&l, as_of, holder, only, schedule)?;
    let total = items.len() as i64;
    Ok(json_with(StatusCode::OK, vec![etag(l.company.ledger_version)], GrantPage { items, next_cursor: None, total }))
}

/// SAFEs as of a date (shared with explain).
pub fn safes_as_of(l: &Ledger, as_of: NaiveDate, holder: Option<Uuid>, status: &str) -> ApiResult<Vec<Safe>> {
    let (st, ct) = l.project(as_of)?;
    let mut out = Vec::new();
    for sid in &st.safe_order {
        let Some(s) = st.safes.get(sid) else { continue };
        if holder.is_some_and(|h| h != s.holder) {
            continue;
        }
        let converted = s.conversion.is_some();
        if (status == "outstanding" && converted) || (status == "converted" && !converted) {
            continue;
        }
        let row = l.row(s.id);
        let p = row.map(|r| &r.payload);
        out.push(Safe {
            id: s.id,
            seq: s.seq,
            stakeholder: NamedRef { id: s.holder, name: l.holder_name(s.holder) },
            issue_date: s.date,
            principal: fmt_money(&s.principal),
            safe_type: "post_money".into(),
            valuation_cap: s.cap.as_ref().map(fmt_money),
            discount: p.and_then(|p| p.get("discount")).and_then(Value::as_str).map(str::to_string),
            status: if converted { "converted" } else { "outstanding" }.into(),
            conversion: s.conversion.as_ref().map(|c| SafeConversion {
                transaction_id: c.tx,
                seq: c.seq,
                date: c.date,
                share_class: NamedRef { id: c.class, name: l.class_name(c.class) },
                conversion_price: fmt_price(&c.price),
                shares: c.shares,
            }),
            estimate: ct.safe_estimates.get(&s.id).map(|e| SafeEstimate { as_of, shares: e.shares, ownership: fmt_ratio(&e.ownership) }),
        });
    }
    Ok(out)
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SafeQuery {
    pub as_of: Option<String>,
    pub stakeholder_id: Option<String>,
    pub status: Option<String>,
}

#[utoipa::path(get, path = "/companies/{companyId}/safes", tag = "Ledger", operation_id = "listSafes",
    params(("companyId" = Uuid, Path,), ("asOf" = Option<String>, Query,), ("stakeholderId" = Option<Uuid>, Query,), ("status" = Option<String>, Query,)),
    responses((status = 200, body = SafePage), (status = 400, body = Problem), (status = 404, body = Problem)))]
pub async fn safes(State(st): State<AppState>, _u: CurrentUser, Path(cid): Path<Uuid>, Query(qs): Query<SafeQuery>) -> ApiResult<Response> {
    let as_of = query_date(qs.as_of.as_deref(), "asOf")?.unwrap_or_else(today);
    let holder = query_uuid(qs.stakeholder_id.as_deref(), "stakeholderId")?;
    let status = qs.status.clone().unwrap_or_else(|| "all".into());
    if !["outstanding", "converted", "all"].contains(&status.as_str()) {
        return Err(ApiError::bad_request("`status` must be outstanding, converted or all."));
    }
    let mut conn = st.pool.acquire().await?;
    let l = Ledger::load_id(&mut conn, cid).await?;
    let items = safes_as_of(&l, as_of, holder, &status)?;
    let total = items.len() as i64;
    Ok(json_with(StatusCode::OK, vec![etag(l.company.ledger_version)], SafePage { items, next_cursor: None, total }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_formula_cells_are_neutralised_and_restored() {
        for v in ["=HYPERLINK(\"http://x\")", "+1 call", "-SUM(A1)", "@cmd", "\tx", "\rx"] {
            let out = csv_text_cell(v.to_string());
            assert_eq!(out, format!("'{v}"));
            assert_eq!(csv_untext_cell(&out), v);
        }
        for v in ["Maya Okafor", "", "'quoted", "'", "1=1"] {
            assert_eq!(csv_text_cell(v.to_string()), v);
            assert_eq!(csv_untext_cell(v), v);
        }
        let numeric: Vec<&str> = CSV_NUMERIC_COLUMNS.iter().map(|i| CSV_HEADER[*i]).collect();
        assert_eq!(
            numeric,
            ["seq", "date", "quantity", "price_per_share", "amount", "strike_price", "vesting_start", "vesting_months", "cliff_months", "expiration_date", "valuation_cap", "discount", "conversion_price"]
        );
    }
}
