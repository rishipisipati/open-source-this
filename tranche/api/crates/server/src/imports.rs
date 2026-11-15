//! CSV ledger import (F14.2): upload → map + dry run → atomic commit → undo.

use std::collections::{BTreeMap, HashMap};

use axum::extract::{DefaultBodyLimit, Multipart, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use chrono::{Duration, NaiveDate, Utc};
use serde_json::{json, Map, Value};
use sqlx::PgConnection;
use tranche_engine::ledger::{ClassDef, ClassKind, Tx};
use uuid::Uuid;

use crate::auth::CurrentUser;
use crate::check::{check, Ctx, Draft};
use crate::db::{self, today, Ledger};
use crate::dto::*;
use crate::error::{ApiError, ApiResult};
use crate::http::{etag, if_match, json_with, ApiJson};
use crate::ledger::require_ledger_version;
use crate::AppState;

pub const MAX_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_ROWS: usize = 10_000;

/// Body limit layer for the upload route (a little above 10 MB so we can answer 413 ourselves).
pub fn body_limit() -> DefaultBodyLimit {
    DefaultBodyLimit::max(MAX_BYTES + 64 * 1024)
}

const FIELDS: [&str; 31] = [
    "seq", "date", "type", "stakeholder", "stakeholder_external_id", "stakeholder_type", "counterparty", "counterparty_external_id", "share_class", "quantity",
    "price_per_share", "amount", "grant_ref", "safe_ref", "strike_price", "vesting_start", "vesting_months", "cliff_months", "vesting_frequency",
    "expiration_date", "option_type", "valuation_cap", "discount", "conversion_price", "reason", "return_to_pool", "certificate_id", "ref", "status",
    "void_reason", "note",
];

fn norm(h: &str) -> String {
    h.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

/// Header synonyms → canonical field.
pub fn suggest(header: &str) -> Option<&'static str> {
    let n = norm(header);
    if let Some(f) = FIELDS.iter().find(|f| norm(f) == n) {
        return Some(f);
    }
    let syn: &[(&str, &[&str])] = &[
        ("date", &["effectivedate", "txdate", "transactiondate", "issuedate", "grantdate"]),
        ("type", &["transactiontype", "kind", "event"]),
        ("stakeholder", &["holder", "name", "shareholder", "investor", "employee", "from", "fromstakeholder"]),
        ("counterparty", &["to", "tostakeholder", "transferee", "recipient"]),
        ("share_class", &["class", "shareclass", "security", "pool"]),
        ("quantity", &["shares", "qty", "options", "numberofshares", "amountofshares"]),
        ("price_per_share", &["price", "pps", "pricepershare", "shareprice"]),
        ("amount", &["principal", "investment", "consideration", "cash"]),
        ("strike_price", &["strike", "exerciseprice"]),
        ("valuation_cap", &["cap", "valuationcap"]),
        ("certificate_id", &["certificate", "cert", "certificateno"]),
        ("note", &["notes", "memo", "comment", "description"]),
        ("vesting_start", &["vestingstartdate", "vestingcommencement", "vcd"]),
        ("vesting_months", &["vestingperiod", "vestingterm"]),
        ("cliff_months", &["cliff"]),
        ("expiration_date", &["expiration", "expiry", "expires"]),
    ];
    syn.iter().find(|(_, alts)| alts.contains(&n.as_str())).map(|(f, _)| *f)
}

fn parse_date(s: &str, fmt: &str) -> Option<NaiveDate> {
    let f = match fmt {
        "MM/DD/YYYY" => "%m/%d/%Y",
        "DD/MM/YYYY" => "%d/%m/%Y",
        _ => "%Y-%m-%d",
    };
    NaiveDate::parse_from_str(s.trim(), f).ok()
}

/// Detects the date format of a column: (detected, ambiguous).
pub fn detect_dates(values: &[&str]) -> (Option<&'static str>, bool) {
    let vals: Vec<&str> = values.iter().copied().filter(|v| !v.trim().is_empty()).collect();
    if vals.is_empty() {
        return (None, false);
    }
    let all = |f: &str| vals.iter().all(|v| parse_date(v, f).is_some());
    if all("YYYY-MM-DD") {
        return (Some("YYYY-MM-DD"), false);
    }
    match (all("MM/DD/YYYY"), all("DD/MM/YYYY")) {
        (true, true) => (Some("MM/DD/YYYY"), true),
        (true, false) => (Some("MM/DD/YYYY"), false),
        (false, true) => (Some("DD/MM/YYYY"), false),
        _ => (None, false),
    }
}

/// Header row and data rows of a CSV file.
pub type Csv = (Vec<String>, Vec<Vec<String>>);
/// A file-level error: (code, message).
pub type FileError = (&'static str, String);

/// Parses CSV bytes into (headers, rows) or a file-level error code.
pub fn parse_csv(bytes: &[u8]) -> Result<Csv, FileError> {
    let text = std::str::from_utf8(bytes).map_err(|_| ("not_utf8", "The file isn't UTF-8 text. Save it as CSV UTF-8 and upload again.".to_string()))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.trim().is_empty() {
        return Err(("file_empty", "The file is empty.".into()));
    }
    let mut rdr = csv::ReaderBuilder::new().flexible(true).has_headers(true).from_reader(text.as_bytes());
    let headers: Vec<String> = rdr.headers().map_err(|_| ("not_csv", "This doesn't look like a CSV file.".to_string()))?.iter().map(|h| h.trim().to_string()).collect();
    if headers.len() < 2 {
        return Err(("not_csv", "This doesn't look like a CSV file: it needs a header row with at least two columns.".into()));
    }
    let mut rows = Vec::new();
    for rec in rdr.records() {
        let rec = rec.map_err(|_| ("not_csv", "The CSV couldn't be parsed. Check quoting and separators.".to_string()))?;
        if rec.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        // Undo the export's formula-injection guard (`'=…` → `=…`, see `ledger::csv_text_cell`).
        rows.push(rec.iter().map(|c| crate::ledger::csv_untext_cell(c.trim()).to_string()).collect());
        if rows.len() > MAX_ROWS {
            return Err(("too_many_rows", format!("The file has more than {MAX_ROWS} rows. Split it and import in parts.")));
        }
    }
    if rows.is_empty() {
        return Err(("file_empty", "The file has a header row but no data rows.".into()));
    }
    Ok((headers, rows))
}

fn file_error(code: &'static str, msg: String) -> ApiError {
    ApiError::field("/file", code, msg, json!({}))
}

#[utoipa::path(post, path = "/companies/{companyId}/imports", tag = "Import", operation_id = "uploadImport",
    params(("companyId" = Uuid, Path,)), request_body(content = ImportUploadForm, content_type = "multipart/form-data"),
    responses((status = 201, body = ImportUpload), (status = 404, body = Problem), (status = 413, body = Problem), (status = 422, body = Problem)))]
pub async fn upload(State(st): State<AppState>, user: CurrentUser, Path(cid): Path<Uuid>, mut mp: Multipart) -> ApiResult<Response> {
    let too_large = || ApiError::new(StatusCode::PAYLOAD_TOO_LARGE, "file_too_large").detail("The file is larger than 10 MB. Split it and import in parts.");
    let mut file: Option<(String, Vec<u8>)> = None;
    loop {
        let field = match mp.next_field().await {
            Ok(Some(f)) => f,
            Ok(None) => break,
            Err(e) if e.status() == StatusCode::PAYLOAD_TOO_LARGE => return Err(too_large()),
            Err(e) => return Err(ApiError::bad_request(e.body_text())),
        };
        if field.name() == Some("file") {
            let name = field.file_name().unwrap_or("upload.csv").chars().take(200).collect::<String>();
            let bytes = field.bytes().await.map_err(|e| if e.status() == StatusCode::PAYLOAD_TOO_LARGE { too_large() } else { ApiError::bad_request(e.body_text()) })?;
            file = Some((name, bytes.to_vec()));
        }
    }
    let (name, bytes) = file.ok_or_else(|| ApiError::field("/file", "required", "Choose a CSV file to upload.", json!({})))?;
    if bytes.len() > MAX_BYTES {
        return Err(too_large());
    }
    let mut conn = st.pool.acquire().await?;
    db::company(&mut conn, cid).await?;
    let (headers, rows) = parse_csv(&bytes).map_err(|(c, m)| file_error(c, m))?;
    let mut columns = Vec::new();
    let mut detected = (None, false);
    for (i, h) in headers.iter().enumerate() {
        let samples: Vec<String> = rows.iter().take(3).map(|r| r.get(i).cloned().unwrap_or_default()).collect();
        let sug = suggest(h);
        if sug == Some("date") && detected.0.is_none() {
            let vals: Vec<&str> = rows.iter().filter_map(|r| r.get(i).map(String::as_str)).collect();
            detected = detect_dates(&vals);
        }
        columns.push(ImportColumn { index: i as i64, header: h.clone(), samples, suggested_field: sug.map(str::to_string) });
    }
    let id = Uuid::now_v7();
    let expires = Utc::now() + Duration::hours(24);
    sqlx::query!("INSERT INTO imports (id, company_id, file_name, file_bytes, created_by, expires_at) VALUES ($1, $2, $3, $4, $5, $6)", id, cid, name, bytes, user.id, expires)
        .execute(&mut *conn)
        .await?;
    let dto = ImportUpload {
        import_id: id,
        file_name: name,
        size_bytes: bytes.len() as i64,
        row_count: rows.len() as i64,
        columns,
        date_format: DateFormatDetection { detected: detected.0.map(str::to_string), ambiguous: detected.1 },
        expires_at: expires,
    };
    Ok(json_with(StatusCode::CREATED, vec![], dto))
}

struct ImportRow {
    file_bytes: Vec<u8>,
    mapping: Option<Value>,
    validated_version: Option<i64>,
    error_count: Option<i32>,
    idempotency_key: Option<String>,
    commit_result: Option<Value>,
    committed_at: Option<chrono::DateTime<Utc>>,
    undone_at: Option<chrono::DateTime<Utc>>,
    expires_at: chrono::DateTime<Utc>,
}

async fn load_import(conn: &mut PgConnection, cid: Uuid, iid: Uuid, lock: bool) -> ApiResult<ImportRow> {
    let row = if lock {
        sqlx::query_as!(ImportRow, "SELECT file_bytes, mapping, validated_version, error_count, idempotency_key, commit_result, committed_at, undone_at, expires_at FROM imports WHERE company_id = $1 AND id = $2 FOR UPDATE", cid, iid)
            .fetch_optional(conn)
            .await?
    } else {
        sqlx::query_as!(ImportRow, "SELECT file_bytes, mapping, validated_version, error_count, idempotency_key, commit_result, committed_at, undone_at, expires_at FROM imports WHERE company_id = $1 AND id = $2", cid, iid)
            .fetch_optional(conn)
            .await?
    };
    row.ok_or_else(ApiError::not_found)
}

/// Validated mapping + options.
#[derive(Debug, Clone)]
struct Mapping {
    cols: BTreeMap<String, usize>,
    date_format: String,
    create_stakeholders: bool,
    create_classes: bool,
    import_voided: bool,
}

fn parse_mapping(body: &Value, ncols: usize) -> ApiResult<Mapping> {
    let mut errs = Vec::new();
    let date_format = match body.get("dateFormat").and_then(Value::as_str) {
        Some(f @ ("YYYY-MM-DD" | "MM/DD/YYYY" | "DD/MM/YYYY")) => f.to_string(),
        _ => {
            errs.push(FieldError::new("/dateFormat", "ambiguous_date", "Choose how dates are written: YYYY-MM-DD, MM/DD/YYYY or DD/MM/YYYY.", json!({})));
            String::new()
        }
    };
    let mut cols = BTreeMap::new();
    match body.get("mapping").and_then(Value::as_array) {
        None => errs.push(FieldError::new("/mapping", "mapping_required", "Map the CSV columns to ledger fields.", json!({}))),
        Some(a) => {
            for (i, m) in a.iter().enumerate() {
                let idx = m.get("columnIndex").and_then(Value::as_i64);
                let field = m.get("field").and_then(Value::as_str).filter(|f| FIELDS.contains(f));
                match (idx, field) {
                    (Some(c), Some(f)) if c >= 0 && (c as usize) < ncols => {
                        if cols.insert(f.to_string(), c as usize).is_some() {
                            errs.push(FieldError::new(&format!("/mapping/{i}/field"), "mapping_duplicate", format!("Two columns are mapped to {f}. Map each field once."), json!({"field": f})));
                        }
                    }
                    (Some(_), Some(_)) => errs.push(FieldError::new(&format!("/mapping/{i}/columnIndex"), "out_of_range", "That column doesn't exist in the file.", json!({"max": ncols as i64 - 1}))),
                    _ => errs.push(FieldError::new(&format!("/mapping/{i}"), "invalid_format", "Each mapping needs a column index and a field.", json!({}))),
                }
            }
            for req in ["date", "type"] {
                if !cols.contains_key(req) {
                    errs.push(FieldError::new("/mapping", "mapping_required", format!("Map a column to {req}."), json!({"field": req})));
                }
            }
        }
    }
    if !errs.is_empty() {
        return Err(ApiError::validation(errs));
    }
    let b = |k: &str, d: bool| body.get(k).and_then(Value::as_bool).unwrap_or(d);
    Ok(Mapping { cols, date_format, create_stakeholders: b("createStakeholders", true), create_classes: b("createShareClasses", false), import_voided: b("importVoidedRows", false) })
}

/// A share class the import will create: (id, name, kind, underlying, authorized).
type NewClass = (Uuid, String, ClassKind, Option<Uuid>, Option<i64>);

/// The dry-run plan: what commit will write.
#[derive(Default)]
struct Plan {
    issues: Vec<FieldError>,
    error_lines: std::collections::BTreeSet<i64>,
    skipped: i64,
    new_holders: Vec<(Uuid, String, String, Option<String>)>,
    new_classes: Vec<NewClass>,
    drafts: Vec<(Draft, Option<String>)>,
    by_type: BTreeMap<String, i64>,
    fd_before: i64,
    fd_after: i64,
}

fn clean_num(s: &str) -> String {
    s.replace([',', '$', ' '], "")
}

fn dry_run(l: &Ledger, headers: &[String], rows: &[Vec<String>], m: &Mapping) -> Plan {
    let mut plan = Plan::default();
    let today = today();
    let mut ctx = Ctx::from_ledger(l, &[], today);
    plan.fd_before = l.project(today).map(|(_, c)| c.fd).unwrap_or(0);
    let get = |r: &Vec<String>, f: &str| -> Option<String> { m.cols.get(f).and_then(|i| r.get(*i)).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) };
    let col = |f: &str| m.cols.get(f).and_then(|i| headers.get(*i)).cloned();
    let issue = |plan: &mut Plan, line: i64, field: &str, code: &str, msg: String, params: Value, warning: bool| {
        let mut e = FieldError::new("", code, format!("Line {line}, {field}: {msg}"), params);
        e.line = Some(line);
        e.column = col(field).or_else(|| Some(field.to_string()));
        e.severity = Some(if warning { "warning" } else { "error" }.into());
        if !warning {
            plan.error_lines.insert(line);
        }
        plan.issues.push(e);
    };
    // Pre-assign ids so references can point at any row of the file.
    let ids: Vec<Uuid> = rows.iter().map(|_| Uuid::now_v7()).collect();
    let mut ref_map: HashMap<String, Uuid> = HashMap::new();
    for (i, r) in rows.iter().enumerate() {
        if let Some(x) = get(r, "ref") {
            ref_map.insert(x, ids[i]);
        }
        if let Some(x) = get(r, "seq") {
            ref_map.insert(format!("#{x}"), ids[i]);
            ref_map.entry(x).or_insert(ids[i]);
        }
    }
    let existing_ids: Vec<Uuid> = l.rows.iter().map(|r| r.id).collect();
    let mut holder_by_name: HashMap<String, Uuid> = l.holders.iter().map(|h| (h.name.to_lowercase(), h.id)).collect();
    let mut holder_by_ext: HashMap<String, Uuid> = l.holders.iter().filter_map(|h| h.external_id.clone().map(|e| (e, h.id))).collect();
    let mut class_by_name: HashMap<String, Uuid> = l.classes.iter().map(|c| (c.name.to_lowercase(), c.id)).collect();

    struct Prepared {
        line: i64,
        date: NaiveDate,
        input: Value,
        voided: Option<String>,
        id: Uuid,
    }
    let mut prepared = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        let line = i as i64 + 2;
        let status = get(r, "status").unwrap_or_else(|| "active".into()).to_lowercase();
        if status == "voided" && !m.import_voided {
            plan.skipped += 1;
            continue;
        }
        let Some(date) = get(r, "date").and_then(|d| parse_date(&d, &m.date_format)) else {
            issue(&mut plan, line, "date", "invalid_format", format!("Enter a date in {} format.", m.date_format), json!({"format": m.date_format}), false);
            continue;
        };
        let ty = get(r, "type").unwrap_or_default().to_lowercase();
        if !TransactionType::ALL.contains(&ty.as_str()) {
            issue(&mut plan, line, "type", "invalid_format", format!("Unknown transaction type “{ty}”."), json!({"value": ty}), false);
            continue;
        }
        let mut resolve_holder = |plan: &mut Plan, name_f: &str, ext_f: &str| -> Option<Uuid> {
            let ext = get(r, ext_f);
            let name = get(r, name_f);
            if let Some(e) = &ext {
                if let Some(id) = holder_by_ext.get(e) {
                    return Some(*id);
                }
            }
            let name = name?;
            if let Some(id) = holder_by_name.get(&name.to_lowercase()) {
                return Some(*id);
            }
            if !m.create_stakeholders {
                issue(plan, line, name_f, "unknown_stakeholder", format!("No stakeholder named “{name}”. Turn on “Create missing stakeholders” or add them first."), json!({"name": name}), false);
                return None;
            }
            let kind = get(r, "stakeholder_type").filter(|k| StakeholderKind::ALL.contains(&k.as_str()) && name_f == "stakeholder").unwrap_or_else(|| {
                match ty.as_str() {
                    "grant_options" => "employee",
                    "issue_safe" | "convert" => "investor",
                    _ => "entity",
                }
                .into()
            });
            let id = Uuid::now_v7();
            holder_by_name.insert(name.to_lowercase(), id);
            if let Some(e) = &ext {
                holder_by_ext.insert(e.clone(), id);
            }
            ctx.holders.insert(id, (name.clone(), kind.clone()));
            plan.new_holders.push((id, name, kind, ext));
            Some(id)
        };
        let holder = resolve_holder(&mut plan, "stakeholder", "stakeholder_external_id");
        let counterparty = if ty == "transfer" { resolve_holder(&mut plan, "counterparty", "counterparty_external_id") } else { None };
        let class = match get(r, "share_class") {
            None => None,
            Some(name) => match class_by_name.get(&name.to_lowercase()) {
                Some(id) => Some(*id),
                None if m.create_classes && ty != "convert" => {
                    let id = Uuid::now_v7();
                    let (kind, under) = if matches!(ty.as_str(), "grant_options" | "authorize_pool") {
                        let first_common = ctx.classes.iter().find(|c| c.kind == ClassKind::Common).map(|c| c.id);
                        (ClassKind::OptionPool, first_common)
                    } else {
                        (ClassKind::Common, None)
                    };
                    if kind == ClassKind::OptionPool && under.is_none() {
                        issue(&mut plan, line, "share_class", "unknown_share_class", format!("Pool “{name}” needs a common class to convert into. Create the common class first."), json!({"name": name}), false);
                        None
                    } else {
                        let auth = (kind == ClassKind::Common).then(|| {
                            rows.iter().filter(|x| get(x, "share_class").map(|c| c.eq_ignore_ascii_case(&name)).unwrap_or(false)).filter_map(|x| get(x, "quantity").and_then(|q| clean_num(&q).parse::<i64>().ok())).sum::<i64>().max(1)
                        });
                        class_by_name.insert(name.to_lowercase(), id);
                        ctx.classes.push(ClassDef { id, name: name.clone(), kind, underlying: under, authorized: auth, oip: None, seniority: None, multiple: None, participation: None, cap_multiple: None, conversion_ratio: None });
                        plan.new_classes.push((id, name, kind, under, auth));
                        Some(id)
                    }
                }
                None => {
                    issue(&mut plan, line, "share_class", "unknown_share_class", format!("No share class named “{name}”."), json!({"name": name}), false);
                    None
                }
            },
        };
        let resolve_ref = |f: &str| -> Result<Option<Uuid>, String> {
            match get(r, f) {
                None => Ok(None),
                Some(x) => {
                    if let Ok(u) = Uuid::parse_str(&x) {
                        if existing_ids.contains(&u) {
                            return Ok(Some(u));
                        }
                    }
                    ref_map.get(&x).copied().map(Some).ok_or(x)
                }
            }
        };
        let mut o = Map::new();
        o.insert("type".into(), json!(ty));
        o.insert("effectiveDate".into(), json!(date.to_string()));
        if let Some(n) = get(r, "note") {
            o.insert("note".into(), json!(n));
        }
        let num = |f: &str| get(r, f).map(|s| clean_num(&s));
        let int = |f: &str| num(f).map(|s| s.parse::<i64>().map(Value::from).unwrap_or(Value::String(s)));
        let put_opt = |o: &mut Map<String, Value>, k: &str, v: Option<Value>| {
            if let Some(v) = v {
                o.insert(k.into(), v);
            }
        };
        let mut ref_err = None;
        match ty.as_str() {
            "issue_shares" => {
                put_opt(&mut o, "stakeholderId", holder.map(|x| json!(x)));
                put_opt(&mut o, "shareClassId", class.map(|x| json!(x)));
                put_opt(&mut o, "quantity", int("quantity"));
                put_opt(&mut o, "pricePerShare", num("price_per_share").map(Value::from));
                put_opt(&mut o, "certificateId", get(r, "certificate_id").map(Value::from));
            }
            "grant_options" => {
                put_opt(&mut o, "stakeholderId", holder.map(|x| json!(x)));
                put_opt(&mut o, "poolClassId", class.map(|x| json!(x)));
                put_opt(&mut o, "quantity", int("quantity"));
                put_opt(&mut o, "strikePrice", num("strike_price").or_else(|| num("price_per_share")).map(Value::from));
                let vs = get(r, "vesting_start").and_then(|d| parse_date(&d, &m.date_format)).unwrap_or(date);
                o.insert("vestingStartDate".into(), json!(vs.to_string()));
                o.insert("vestingMonths".into(), int("vesting_months").unwrap_or(json!(48)));
                o.insert("cliffMonths".into(), int("cliff_months").unwrap_or(json!(12)));
                o.insert("vestingFrequency".into(), json!(get(r, "vesting_frequency").map(|s| s.to_lowercase()).unwrap_or_else(|| "monthly".into())));
                put_opt(&mut o, "expirationDate", get(r, "expiration_date").and_then(|d| parse_date(&d, &m.date_format)).map(|d| json!(d.to_string())));
                put_opt(&mut o, "optionType", get(r, "option_type").map(|s| json!(s.to_lowercase())));
            }
            "exercise" => {
                match resolve_ref("grant_ref") {
                    Ok(g) => put_opt(&mut o, "grantId", g.map(|x| json!(x))),
                    Err(x) => ref_err = Some(("grant_ref", x)),
                }
                put_opt(&mut o, "quantity", int("quantity"));
            }
            "transfer" => {
                put_opt(&mut o, "fromStakeholderId", holder.map(|x| json!(x)));
                put_opt(&mut o, "toStakeholderId", counterparty.map(|x| json!(x)));
                put_opt(&mut o, "shareClassId", class.map(|x| json!(x)));
                put_opt(&mut o, "quantity", int("quantity"));
                put_opt(&mut o, "pricePerShare", num("price_per_share").map(Value::from));
            }
            "cancel" => {
                o.insert("reason".into(), json!(get(r, "reason").map(|s| s.to_lowercase()).unwrap_or_else(|| "other".into())));
                put_opt(&mut o, "quantity", int("quantity"));
                if get(r, "grant_ref").is_some() {
                    o.insert("target".into(), json!("options"));
                    match resolve_ref("grant_ref") {
                        Ok(g) => put_opt(&mut o, "grantId", g.map(|x| json!(x))),
                        Err(x) => ref_err = Some(("grant_ref", x)),
                    }
                    put_opt(&mut o, "returnToPool", get(r, "return_to_pool").map(|s| json!(!matches!(s.to_lowercase().as_str(), "false" | "no" | "0"))));
                } else {
                    o.insert("target".into(), json!("shares"));
                    put_opt(&mut o, "stakeholderId", holder.map(|x| json!(x)));
                    put_opt(&mut o, "shareClassId", class.map(|x| json!(x)));
                    put_opt(&mut o, "repurchasePricePerShare", num("price_per_share").map(Value::from));
                }
            }
            "issue_safe" => {
                put_opt(&mut o, "stakeholderId", holder.map(|x| json!(x)));
                put_opt(&mut o, "principal", num("amount").map(Value::from));
                put_opt(&mut o, "valuationCap", num("valuation_cap").map(Value::from));
                // CSV discount is a percent number (20 → 0.2).
                put_opt(&mut o, "discount", num("discount").map(|d| {
                    tranche_engine::num::parse_decimal(d.trim_end_matches('%'))
                        .map(|x| json!(tranche_engine::num::fmt_ratio_short(&(x / tranche_engine::num::q(100)))))
                        .unwrap_or(Value::String(d))
                }));
            }
            "convert" => {
                match resolve_ref("safe_ref") {
                    Ok(s) => put_opt(&mut o, "safeId", s.map(|x| json!(x))),
                    Err(x) => ref_err = Some(("safe_ref", x)),
                }
                put_opt(&mut o, "shareClassId", class.map(|x| json!(x)));
                put_opt(&mut o, "roundPricePerShare", num("price_per_share").map(Value::from));
                put_opt(&mut o, "sharesOverride", int("quantity"));
            }
            "authorize_pool" => {
                put_opt(&mut o, "poolClassId", class.map(|x| json!(x)));
                put_opt(&mut o, "quantity", int("quantity"));
            }
            _ => {}
        }
        if let Some((f, x)) = ref_err {
            issue(&mut plan, line, f, "unknown_ref", format!("No transaction “{x}” in the ledger or this file."), json!({"ref": x}), false);
            continue;
        }
        let voided = (status == "voided").then(|| get(r, "void_reason").unwrap_or_else(|| "Imported as voided".into()));
        prepared.push(Prepared { line, date, input: Value::Object(o), voided, id: ids[i] });
    }
    prepared.sort_by_key(|p| (p.date, p.line));
    let mut seq = l.company.next_seq;
    let pointer_field = |p: &str| -> &'static str {
        match p.trim_start_matches('/') {
            "effectiveDate" => "date",
            "stakeholderId" | "fromStakeholderId" => "stakeholder",
            "toStakeholderId" => "counterparty",
            "shareClassId" | "poolClassId" => "share_class",
            "quantity" | "sharesOverride" => "quantity",
            "pricePerShare" | "roundPricePerShare" | "repurchasePricePerShare" => "price_per_share",
            "principal" => "amount",
            "grantId" => "grant_ref",
            "safeId" => "safe_ref",
            "strikePrice" => "strike_price",
            "vestingStartDate" => "vesting_start",
            "vestingMonths" => "vesting_months",
            "cliffMonths" => "cliff_months",
            "vestingFrequency" => "vesting_frequency",
            "expirationDate" => "expiration_date",
            "valuationCap" => "valuation_cap",
            "discount" => "discount",
            "certificateId" => "certificate_id",
            "reason" => "reason",
            "note" => "note",
            _ => "type",
        }
    };
    let mut last_draft: Option<Draft> = None;
    for p in prepared {
        let mut c = check(&ctx, &p.input, "", p.id, seq);
        // A convert row's capitalization defaults to the drawer's prefill when the CSV has no K.
        if c.errors.iter().any(|e| e.pointer == "/companyCapitalization" && e.code == "required") {
            if let (Some(k), Some(obj)) = (c.derived.default_company_capitalization, p.input.as_object()) {
                let mut obj = obj.clone();
                obj.insert("companyCapitalization".into(), json!(k));
                c = check(&ctx, &Value::Object(obj), "", p.id, seq);
            }
        }
        let had_errors = c.has_errors() || !c.invariant.is_empty();
        for e in c.errors.iter().chain(c.invariant.iter()) {
            let field = pointer_field(&e.pointer);
            let params = e.params.clone().unwrap_or(json!({}));
            issue(&mut plan, p.line, field, &e.code, e.message.clone(), params, e.is_warning());
        }
        if had_errors {
            continue;
        }
        let Some(d) = c.draft else { continue };
        if p.voided.is_none() {
            ctx.txs.push(Tx { id: d.tx.id, seq: d.tx.seq, date: d.tx.date, op: d.tx.op.clone() });
            if let Some(cert) = &d.certificate_id {
                ctx.certificates.insert(cert.clone(), d.tx.seq);
            }
        }
        *plan.by_type.entry(d.tx_type.clone()).or_default() += 1;
        seq += 1;
        last_draft = Some(d.clone());
        plan.drafts.push((d, p.voided));
    }
    let _ = last_draft;
    plan.fd_after = tranche_engine::ledger::replay(&ctx.classes, &ctx.txs, Some(today))
        .map(|s| {
            let hs: Vec<tranche_engine::captable::Holder> = ctx.holders.iter().map(|(id, (n, k))| tranche_engine::captable::Holder { id: *id, name: n.clone(), kind: k.clone() }).collect();
            tranche_engine::captable::build(&s, &ctx.classes, &hs, today).fd
        })
        .unwrap_or(plan.fd_before);
    plan
}

fn validation_dto(iid: Uuid, version: i64, plan: &Plan, total_rows: usize) -> ImportValidation {
    let error_rows = plan.error_lines.len() as i64;
    ImportValidation {
        import_id: iid,
        ledger_version: version,
        summary: ImportSummary {
            ok_rows: (total_rows as i64 - plan.skipped - error_rows).max(0),
            error_rows,
            warning_count: plan.issues.iter().filter(|i| i.is_warning()).count() as i64,
            skipped_rows: plan.skipped,
            new_stakeholders: plan.new_holders.iter().map(|h| h.1.clone()).collect(),
            new_share_classes: plan.new_classes.iter().map(|c| c.1.clone()).collect(),
            by_type: plan.by_type.clone(),
        },
        issues: plan.issues.clone(),
        preview: ImportPreview { fd_shares_before: plan.fd_before, fd_shares_after: plan.fd_after },
    }
}

fn guard(imp: &ImportRow) -> ApiResult<()> {
    if imp.committed_at.is_some() {
        return Err(ApiError::conflict("import_already_committed", "This import was already committed. Upload the file again to import it twice."));
    }
    if imp.expires_at < Utc::now() {
        return Err(ApiError::conflict("import_expired", "This upload is more than 24 hours old. Upload the file again."));
    }
    Ok(())
}

#[utoipa::path(post, path = "/companies/{companyId}/imports/{importId}/validate", tag = "Import", operation_id = "validateImport",
    params(("companyId" = Uuid, Path,), ("importId" = Uuid, Path,)), request_body = ImportValidateRequest,
    responses((status = 200, body = ImportValidation), (status = 404, body = Problem), (status = 409, body = Problem), (status = 422, body = Problem)))]
pub async fn validate(State(st): State<AppState>, _u: CurrentUser, Path((cid, iid)): Path<(Uuid, Uuid)>, ApiJson(body): ApiJson<Value>) -> ApiResult<Response> {
    let mut conn = st.pool.acquire().await?;
    let imp = load_import(&mut conn, cid, iid, false).await?;
    guard(&imp)?;
    let (headers, rows) = parse_csv(&imp.file_bytes).map_err(|(c, m)| file_error(c, m))?;
    let m = parse_mapping(&body, headers.len())?;
    let l = Ledger::load_id(&mut conn, cid).await?;
    let plan = dry_run(&l, &headers, &rows, &m);
    let errors = plan.error_lines.len() as i32;
    sqlx::query!("UPDATE imports SET mapping = $2, validated_version = $3, error_count = $4 WHERE id = $1", iid, body, l.company.ledger_version, errors).execute(&mut *conn).await?;
    let dto = validation_dto(iid, l.company.ledger_version, &plan, rows.len());
    Ok(json_with(StatusCode::OK, vec![etag(l.company.ledger_version)], dto))
}

#[utoipa::path(post, path = "/companies/{companyId}/imports/{importId}/commit", tag = "Import", operation_id = "commitImport",
    params(("companyId" = Uuid, Path,), ("importId" = Uuid, Path,), ("If-Match" = String, Header,), ("Idempotency-Key" = String, Header,)),
    responses((status = 200, body = ImportCommitResult), (status = 404, body = Problem), (status = 409, body = Problem), (status = 412, body = Problem), (status = 428, body = Problem)))]
pub async fn commit(State(st): State<AppState>, user: CurrentUser, Path((cid, iid)): Path<(Uuid, Uuid)>, headers: HeaderMap) -> ApiResult<Response> {
    let key = headers
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|k| (8..=128).contains(&k.len()))
        .map(str::to_string)
        .ok_or_else(|| ApiError::new(StatusCode::PRECONDITION_REQUIRED, "precondition_required").detail("Send an Idempotency-Key header (8–128 characters)."))?;
    let mut tx = st.pool.begin().await?;
    let company = db::lock_company(&mut tx, cid).await?;
    let imp = load_import(&mut tx, cid, iid, true).await?;
    if imp.committed_at.is_some() && imp.idempotency_key.as_deref() == Some(key.as_str()) {
        if let Some(r) = imp.commit_result {
            return Ok(json_with(StatusCode::OK, vec![etag(company.ledger_version)], r));
        }
    }
    if_match(&headers)?;
    guard(&imp)?;
    let Some(mapping) = imp.mapping.clone() else {
        return Err(ApiError::conflict("import_not_validated", "Validate the mapped rows before importing."));
    };
    if imp.error_count.unwrap_or(1) > 0 {
        return Err(ApiError::conflict("import_has_errors", "Fix the rows with errors and validate again."));
    }
    require_ledger_version(&mut tx, &headers, &company).await?;
    if imp.validated_version != Some(company.ledger_version) {
        return Err(ApiError::ledger_conflict(company.ledger_version, vec![]).detail("The ledger changed since validation. Re-validate."));
    }
    let (hdrs, rows) = parse_csv(&imp.file_bytes).map_err(|(c, m)| file_error(c, m))?;
    let m = parse_mapping(&mapping, hdrs.len())?;
    let l = Ledger::load(&mut tx, company.clone()).await?;
    let plan = dry_run(&l, &hdrs, &rows, &m);
    if !plan.error_lines.is_empty() {
        return Err(ApiError::conflict("import_has_errors", "Fix the rows with errors and validate again."));
    }
    // Bulk inserts (review #6): a few statements per 1,000 rows instead of one round trip per row,
    // still inside this transaction and under the company lock taken above.
    insert_holders_bulk(&mut tx, cid, &plan.new_holders).await?;
    insert_classes_bulk(&mut tx, cid, &plan.new_classes).await?;
    let drafts: Vec<(&Draft, Option<String>)> = plan
        .drafts
        .iter()
        .map(|(d, voided)| (d, voided.as_ref().map(|r| if r.chars().count() < 3 { "Imported as voided".to_string() } else { r.chars().take(500).collect() })))
        .collect();
    insert_drafts_bulk(&mut tx, cid, &drafts, user.id, iid).await?;
    let n = plan.drafts.len() as i64;
    let v = db::bump(&mut tx, cid, true, n).await?;
    let now = Utc::now();
    let result = ImportCommitResult {
        import_id: iid,
        created_transactions: n,
        created_stakeholders: plan.new_holders.len() as i64,
        created_share_classes: plan.new_classes.len() as i64,
        first_seq: plan.drafts.iter().map(|d| d.0.tx.seq).min(),
        last_seq: plan.drafts.iter().map(|d| d.0.tx.seq).max(),
        ledger_version: v,
        committed_at: now,
    };
    let rv = serde_json::to_value(&result).unwrap_or(Value::Null);
    let dup = sqlx::query!("UPDATE imports SET committed_at = $2, idempotency_key = $3, commit_result = $4 WHERE id = $1", iid, now, key, rv).execute(&mut *tx).await;
    if let Err(sqlx::Error::Database(e)) = &dup {
        if e.is_unique_violation() {
            return Err(ApiError::conflict("import_already_committed", "This Idempotency-Key was already used for another import."));
        }
    }
    dup?;
    tx.commit().await?;
    tracing::info!(company = %cid, import = %iid, rows = n, "import committed");
    Ok(json_with(StatusCode::OK, vec![etag(v)], result))
}

/// Rows per bulk INSERT (13 array parameters each, well under Postgres' limits).
const BULK_CHUNK: usize = 1000;

async fn insert_holders_bulk(conn: &mut PgConnection, cid: Uuid, holders: &[(Uuid, String, String, Option<String>)]) -> ApiResult<()> {
    for chunk in holders.chunks(BULK_CHUNK) {
        let ids: Vec<Uuid> = chunk.iter().map(|h| h.0).collect();
        let names: Vec<String> = chunk.iter().map(|h| h.1.clone()).collect();
        let kinds: Vec<String> = chunk.iter().map(|h| h.2.clone()).collect();
        let exts: Vec<Option<String>> = chunk.iter().map(|h| h.3.clone()).collect();
        sqlx::query!(
            "INSERT INTO stakeholders (id, company_id, name, kind, external_id)
             SELECT u.id, $1, u.name, u.kind::stakeholder_kind, u.ext
             FROM UNNEST($2::uuid[], $3::text[], $4::text[], $5::text[]) AS u(id, name, kind, ext)",
            cid,
            &ids,
            &names,
            &kinds,
            &exts[..] as &[Option<String>]
        )
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn insert_classes_bulk(conn: &mut PgConnection, cid: Uuid, classes: &[NewClass]) -> ApiResult<()> {
    for chunk in classes.chunks(BULK_CHUNK) {
        let ids: Vec<Uuid> = chunk.iter().map(|c| c.0).collect();
        let names: Vec<String> = chunk.iter().map(|c| c.1.clone()).collect();
        let kinds: Vec<String> = chunk.iter().map(|c| c.2.as_str().to_string()).collect();
        let unders: Vec<Option<Uuid>> = chunk.iter().map(|c| c.3).collect();
        let auths: Vec<Option<i64>> = chunk.iter().map(|c| c.4).collect();
        sqlx::query!(
            "INSERT INTO share_classes (id, company_id, name, kind, underlying_class_id, authorized)
             SELECT u.id, $1, u.name, u.kind::share_class_kind, u.under, u.auth
             FROM UNNEST($2::uuid[], $3::text[], $4::text[], $5::uuid[], $6::bigint[]) AS u(id, name, kind, under, auth)",
            cid,
            &ids,
            &names,
            &kinds,
            &unders[..] as &[Option<Uuid>],
            &auths[..] as &[Option<i64>]
        )
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// Inserts import drafts in (date, seq) order; a draft with a void reason is inserted already voided
/// (same columns as `ledger::void_row` would set).
async fn insert_drafts_bulk(conn: &mut PgConnection, cid: Uuid, drafts: &[(&Draft, Option<String>)], user: Uuid, iid: Uuid) -> ApiResult<()> {
    for chunk in drafts.chunks(BULK_CHUNK) {
        let ids: Vec<Uuid> = chunk.iter().map(|d| d.0.tx.id).collect();
        let seqs: Vec<i64> = chunk.iter().map(|d| d.0.tx.seq).collect();
        let dates: Vec<NaiveDate> = chunk.iter().map(|d| d.0.date).collect();
        let types: Vec<String> = chunk.iter().map(|d| d.0.tx_type.clone()).collect();
        let payloads: Vec<Value> = chunk.iter().map(|d| d.0.payload.clone()).collect();
        let derived: Vec<Value> = chunk.iter().map(|d| serde_json::to_value(&d.0.derived).unwrap_or(json!({}))).collect();
        let holders: Vec<Option<Uuid>> = chunk.iter().map(|d| d.0.stakeholder_id).collect();
        let counterparties: Vec<Option<Uuid>> = chunk.iter().map(|d| d.0.counterparty_id).collect();
        let classes: Vec<Option<Uuid>> = chunk.iter().map(|d| d.0.share_class_id).collect();
        let refs: Vec<Option<Uuid>> = chunk.iter().map(|d| d.0.ref_tx_id).collect();
        let certs: Vec<Option<String>> = chunk.iter().map(|d| d.0.certificate_id.clone()).collect();
        let notes: Vec<Option<String>> = chunk.iter().map(|d| d.0.note.clone()).collect();
        let voids: Vec<Option<String>> = chunk.iter().map(|d| d.1.clone()).collect();
        sqlx::query!(
            "INSERT INTO transactions (id, company_id, seq, effective_date, type, payload, derived, stakeholder_id, counterparty_id,
                                       share_class_id, ref_tx_id, certificate_id, note, import_id, created_by,
                                       status, void_reason, voided_at, voided_by)
             SELECT u.id, $1, u.seq, u.d, u.t::tx_type, u.p, u.dv, u.h, u.cp, u.c, u.r, u.cert, u.note, $2, $3,
                    (CASE WHEN u.vr IS NULL THEN 'active' ELSE 'voided' END)::tx_status, u.vr,
                    CASE WHEN u.vr IS NULL THEN NULL ELSE now() END,
                    CASE WHEN u.vr IS NULL THEN NULL ELSE $3::uuid END
             FROM UNNEST($4::uuid[], $5::bigint[], $6::date[], $7::text[], $8::jsonb[], $9::jsonb[], $10::uuid[], $11::uuid[],
                         $12::uuid[], $13::uuid[], $14::text[], $15::text[], $16::text[])
                  AS u(id, seq, d, t, p, dv, h, cp, c, r, cert, note, vr)
             ORDER BY u.seq",
            cid,
            iid,
            user,
            &ids,
            &seqs,
            &dates,
            &types,
            &payloads,
            &derived,
            &holders[..] as &[Option<Uuid>],
            &counterparties[..] as &[Option<Uuid>],
            &classes[..] as &[Option<Uuid>],
            &refs[..] as &[Option<Uuid>],
            &certs[..] as &[Option<String>],
            &notes[..] as &[Option<String>],
            &voids[..] as &[Option<String>]
        )
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

#[utoipa::path(post, path = "/companies/{companyId}/imports/{importId}/undo", tag = "Import", operation_id = "undoImport",
    params(("companyId" = Uuid, Path,), ("importId" = Uuid, Path,), ("If-Match" = String, Header,)),
    responses((status = 200, body = ImportUndoResult), (status = 404, body = Problem), (status = 409, body = Problem), (status = 412, body = Problem), (status = 428, body = Problem)))]
pub async fn undo(State(st): State<AppState>, user: CurrentUser, Path((cid, iid)): Path<(Uuid, Uuid)>, headers: HeaderMap) -> ApiResult<Response> {
    let mut tx = st.pool.begin().await?;
    let company = db::lock_company(&mut tx, cid).await?;
    let imp = load_import(&mut tx, cid, iid, true).await?;
    require_ledger_version(&mut tx, &headers, &company).await?;
    if imp.committed_at.is_none() {
        return Err(ApiError::conflict("import_not_validated", "Only a committed import can be undone."));
    }
    let l = Ledger::load(&mut tx, company.clone()).await?;
    let mine: Vec<Uuid> = l.active().filter(|r| r.import_id == Some(iid)).map(|r| r.id).collect();
    if imp.undone_at.is_some() || mine.is_empty() {
        return Ok(json_with(StatusCode::OK, vec![etag(company.ledger_version)], ImportUndoResult { import_id: iid, voided_transactions: 0, ledger_version: company.ledger_version }));
    }
    let mut deps: Vec<TxRef> = l.active().filter(|r| r.import_id != Some(iid) && r.ref_tx_id.is_some_and(|x| mine.contains(&x))).map(|r| r.tx_ref()).collect();
    if deps.is_empty() {
        let ctx = Ctx::from_ledger(&l, &mine, today());
        if let Err(e) = tranche_engine::ledger::replay(&ctx.classes, &ctx.txs, None) {
            if let Some(r) = l.row(e.tx) {
                deps.push(r.tx_ref());
            }
        }
    }
    if !deps.is_empty() {
        let list: Vec<String> = deps.iter().map(|d| format!("#{}", d.seq)).collect();
        return Err(ApiError::new(StatusCode::CONFLICT, "void_has_dependents")
            .detail(format!("This import has {} later dependent transaction(s): {}.", deps.len(), list.join(", ")))
            .with("dependents", serde_json::to_value(deps).unwrap_or(json!([]))));
    }
    // One statement for the whole import (the append-only trigger still checks each row).
    sqlx::query!(
        "UPDATE transactions SET status = 'voided', void_reason = 'Import undone', voided_at = now(), voided_by = $3
         WHERE company_id = $1 AND id = ANY($2) AND status = 'active'",
        cid,
        &mine,
        user.id
    )
    .execute(&mut *tx)
    .await?;
    let v = db::bump(&mut tx, cid, true, 0).await?;
    sqlx::query!("UPDATE imports SET undone_at = now() WHERE id = $1", iid).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(json_with(StatusCode::OK, vec![etag(v)], ImportUndoResult { import_id: iid, voided_transactions: mine.len() as i64, ledger_version: v }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestions_and_dates() {
        assert_eq!(suggest("Date"), Some("date"));
        assert_eq!(suggest("Holder"), Some("stakeholder"));
        assert_eq!(suggest("Shares"), Some("quantity"));
        assert_eq!(suggest("price_per_share"), Some("price_per_share"));
        assert_eq!(suggest("Zebra"), None);
        assert_eq!(detect_dates(&["02/01/2023", "03/15/2023"]), (Some("MM/DD/YYYY"), false));
        assert_eq!(detect_dates(&["02/01/2023", "03/04/2023"]), (Some("MM/DD/YYYY"), true));
        assert_eq!(detect_dates(&["2023-02-01"]), (Some("YYYY-MM-DD"), false));
        assert_eq!(detect_dates(&["15/03/2023"]), (Some("DD/MM/YYYY"), false));
    }

    #[test]
    fn csv_file_errors() {
        assert_eq!(parse_csv(b"").unwrap_err().0, "file_empty");
        assert_eq!(parse_csv(&[0xff, 0xfe, 0x00]).unwrap_err().0, "not_utf8");
        assert_eq!(parse_csv(b"just one column\nx\n").unwrap_err().0, "not_csv");
        assert_eq!(parse_csv(b"a,b\n").unwrap_err().0, "file_empty");
        let (h, r) = parse_csv("\u{feff}date,type\n2024-01-01,issue_shares\n".as_bytes()).unwrap();
        assert_eq!(h, vec!["date", "type"]);
        assert_eq!(r.len(), 1);
        let (_, r) = parse_csv(b"name,note\n'=SUM(A1),'+1 call\n'plain,-5\n").unwrap();
        assert_eq!(r, vec![vec!["=SUM(A1)", "+1 call"], vec!["'plain", "-5"]]);
    }
}
