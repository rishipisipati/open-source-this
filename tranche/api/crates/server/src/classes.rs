//! Share classes (F9).

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use serde_json::{json, Value};
use tranche_engine::ledger::{self, ClassKind};
use tranche_engine::num::{fmt_money, fmt_price, fmt_ratio_short, parse_decimal, q, Q};
use uuid::Uuid;

use crate::auth::CurrentUser;
use crate::check::{check, Ctx};
use crate::db::{self, today, ClassRow, Ledger};
use crate::dto::*;
use crate::error::{ApiError, ApiResult};
use crate::http::{etag, is_price, is_ratio, json_with, ApiJson, Fields, MAX_SAFE_INT};
use crate::ledger::{insert_draft, require_ledger_version};
use crate::AppState;

fn short(s: &Option<String>) -> Option<String> {
    s.as_deref().and_then(parse_decimal).map(|x| fmt_ratio_short(&x))
}

/// ShareClass DTO with stats as of today.
pub fn class_dto(l: &Ledger, st: &ledger::State, c: &ClassRow) -> ShareClass {
    let def = c.def();
    let issued = if def.kind == ClassKind::OptionPool { 0 } else { st.issued_in(c.id) };
    let used = l.rows.iter().filter(|r| r.share_class_id == Some(c.id)).count() as i64;
    ShareClass {
        id: c.id,
        name: c.name.clone(),
        kind: c.kind.clone(),
        underlying_class_id: c.underlying_class_id,
        authorized: c.authorized,
        original_issue_price: c.original_issue_price.as_deref().and_then(parse_decimal).map(|x| fmt_price(&x)),
        seniority: c.seniority,
        liquidation_multiple: short(&c.liquidation_multiple),
        participation: c.participation.clone(),
        participation_cap_multiple: short(&c.participation_cap_multiple),
        conversion_ratio: short(&c.conversion_ratio),
        stats: ShareClassStats {
            issued,
            liquidation_preference: fmt_money(&def.liquidation_preference(issued)),
            used_by_transaction_count: used,
            reserved: (def.kind == ClassKind::OptionPool).then(|| st.pool(c.id).reserved),
        },
        created_at: c.created_at,
        updated_at: c.updated_at,
    }
}

fn sorted(l: &Ledger) -> Vec<&ClassRow> {
    let mut v: Vec<&ClassRow> = l.classes.iter().collect();
    v.sort_by_key(|c| tranche_engine::captable::class_order(&c.def()));
    v
}

#[utoipa::path(get, path = "/companies/{companyId}/share-classes", tag = "Share classes", operation_id = "listShareClasses",
    params(("companyId" = Uuid, Path,)), responses((status = 200, body = ShareClassPage), (status = 404, body = Problem)))]
pub async fn list(State(st): State<AppState>, _u: CurrentUser, Path(cid): Path<Uuid>) -> ApiResult<axum::Json<ShareClassPage>> {
    let mut conn = st.pool.acquire().await?;
    let l = Ledger::load_id(&mut conn, cid).await?;
    let s = l.state(today())?;
    let items: Vec<ShareClass> = sorted(&l).into_iter().map(|c| class_dto(&l, &s, c)).collect();
    let total = items.len() as i64;
    Ok(axum::Json(ShareClassPage { items, next_cursor: None, total }))
}

/// Validated terms (strings normalised for numeric columns).
#[derive(Debug, Clone, Default)]
pub struct Terms {
    pub name: Option<String>,
    pub authorized: Option<i64>,
    pub oip: Option<String>,
    pub seniority: Option<i32>,
    pub multiple: Option<String>,
    pub participation: Option<String>,
    pub cap: Option<String>,
    pub ratio: Option<String>,
}

/// Validates terms for `kind`; `prev` holds current values on PATCH.
fn parse_terms(body: &Value, kind: ClassKind, prev: Option<&ClassRow>) -> Result<Terms, Vec<FieldError>> {
    let mut f = Fields::new(body, "");
    let has = |k: &str| body.get(k).is_some();
    let mut t = Terms::default();
    if prev.is_none() || has("name") {
        t.name = f.str_req("name", 60, "Enter a class name.", "Keep the class name under 60 characters.");
    }
    if kind == ClassKind::OptionPool {
        if !f.errs.is_empty() {
            return Err(f.errs);
        }
        return Ok(t);
    }
    let auth_msg = "Enter the number of authorized shares, like 10,000,000.";
    t.authorized = if has("authorized") || prev.is_none() { f.int_req("authorized", 1, MAX_SAFE_INT, auth_msg) } else { prev.and_then(|p| p.authorized) };
    if kind == ClassKind::Preferred {
        let take = |f: &mut Fields, k: &str, check: fn(&str) -> bool, msg: &str, prev: Option<String>, default: Option<&str>| -> Option<String> {
            if has(k) {
                f.decimal_opt(k, check, msg).map(|x| x.1)
            } else {
                prev.or(default.map(str::to_string))
            }
        };
        t.oip = take(&mut f, "originalIssuePrice", is_price, "Enter the original issue price, like 1.60.", prev.and_then(|p| p.original_issue_price.clone()), None);
        if t.oip.is_none() && !f.has_error("originalIssuePrice") {
            f.required("originalIssuePrice", "Enter the original issue price, like 1.60.");
        }
        if t.oip.as_deref().and_then(parse_decimal).is_some_and(|x| x <= Q::default()) {
            f.push("originalIssuePrice", "out_of_range", "The original issue price must be greater than 0.", json!({}));
        }
        t.seniority = if has("seniority") { f.int_opt("seniority", 1, 1000, "Enter a seniority of 1 or more (1 is paid first).").map(|x| x as i32) } else { prev.and_then(|p| p.seniority) };
        if t.seniority.is_none() && !f.has_error("seniority") {
            f.required("seniority", "Enter a seniority of 1 or more (1 is paid first).");
        }
        t.multiple = take(&mut f, "liquidationMultiple", is_ratio, "Enter a multiple between 0 and 10, like 1.", prev.and_then(|p| p.liquidation_multiple.clone()), Some("1"));
        if t.multiple.as_deref().and_then(parse_decimal).is_some_and(|m| m > q(10)) {
            f.push("liquidationMultiple", "out_of_range", "Enter a multiple between 0 and 10, like 1.", json!({"min": 0, "max": 10}));
        }
        t.participation = if has("participation") { f.enum_opt("participation", &["none", "full", "capped"], "Choose a participation type.") } else { prev.and_then(|p| p.participation.clone()).or(Some("none".into())) };
        t.cap = take(&mut f, "participationCapMultiple", is_ratio, "Enter a cap multiple like 3.", prev.and_then(|p| p.participation_cap_multiple.clone()), None);
        if t.participation.as_deref() == Some("capped") {
            match (t.cap.as_deref().and_then(parse_decimal), t.multiple.as_deref().and_then(parse_decimal)) {
                (None, _) if !f.has_error("participationCapMultiple") => f.required("participationCapMultiple", "Enter the participation cap multiple, like 3."),
                (Some(c), Some(m)) if c <= m || c > q(20) => f.push(
                    "participationCapMultiple",
                    "participation_cap_too_low",
                    "The cap is the total return including the preference, so it must be above the liquidation multiple (and at most 20×).",
                    json!({"min": t.multiple, "max": 20}),
                ),
                _ => {}
            }
        } else {
            t.cap = None;
        }
        t.ratio = take(&mut f, "conversionRatio", is_ratio, "Enter a conversion ratio like 1.", prev.and_then(|p| p.conversion_ratio.clone()), Some("1"));
        if let Some(r) = t.ratio.as_ref().filter(|_| has("conversionRatio")) {
            if parse_decimal(r).is_some_and(|x| x <= Q::default()) || crate::http::dp(r) > 6 {
                f.push("conversionRatio", "out_of_range", "Enter a conversion ratio greater than 0 with at most 6 decimals.", json!({}));
            }
        }
    }
    if !f.errs.is_empty() {
        return Err(f.errs);
    }
    Ok(t)
}

async fn name_taken(conn: &mut sqlx::PgConnection, company: Uuid, name: &str, except: Option<Uuid>) -> ApiResult<bool> {
    Ok(sqlx::query_scalar!(r#"SELECT EXISTS (SELECT 1 FROM share_classes WHERE company_id = $1 AND lower(name) = lower($2) AND ($3::uuid IS NULL OR id <> $3)) AS "e!""#, company, name, except)
        .fetch_one(conn)
        .await?)
}

/// Inserts a class row (shared with seeding).
#[allow(clippy::too_many_arguments)]
pub async fn insert_class(conn: &mut sqlx::PgConnection, company: Uuid, kind: &str, t: &Terms, underlying: Option<Uuid>) -> ApiResult<Uuid> {
    let id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO share_classes (id, company_id, name, kind, underlying_class_id, authorized, original_issue_price, seniority,
                                    liquidation_multiple, participation, participation_cap_multiple, conversion_ratio)
         VALUES ($1, $2, $3, $4::text::share_class_kind, $5, $6, $7::text::numeric, $8, $9::text::numeric, $10::text::participation, $11::text::numeric, $12::text::numeric)",
        id,
        company,
        t.name,
        kind,
        underlying,
        t.authorized,
        t.oip,
        t.seniority,
        t.multiple,
        t.participation,
        t.cap,
        t.ratio
    )
    .execute(conn)
    .await?;
    Ok(id)
}

#[utoipa::path(post, path = "/companies/{companyId}/share-classes", tag = "Share classes", operation_id = "createShareClass",
    params(("companyId" = Uuid, Path,), ("If-Match" = String, Header,)), request_body = ShareClassCreate,
    responses((status = 201, body = ShareClass), (status = 404, body = Problem), (status = 412, body = Problem), (status = 422, body = Problem), (status = 428, body = Problem)))]
pub async fn create(State(st): State<AppState>, user: CurrentUser, Path(cid): Path<Uuid>, headers: HeaderMap, ApiJson(body): ApiJson<Value>) -> ApiResult<Response> {
    let mut tx = st.pool.begin().await?;
    let company = db::lock_company(&mut tx, cid).await?;
    require_ledger_version(&mut tx, &headers, &company).await?;
    let mut f = Fields::new(&body, "");
    let kind_s = f.enum_req("kind", &["common", "preferred", "option_pool"], "Choose a class kind.");
    if !f.errs.is_empty() {
        return Err(ApiError::validation(f.errs));
    }
    let kind = kind_s.as_deref().and_then(ClassKind::parse).ok_or_else(ApiError::internal)?;
    let t = parse_terms(&body, kind, None).map_err(ApiError::validation)?;
    let name = t.name.clone().unwrap_or_default();
    if name_taken(&mut tx, cid, &name, None).await? {
        return Err(ApiError::field("/name", "name_taken", format!("A class named “{name}” already exists. Use a different name."), json!({"name": name})));
    }
    let l = Ledger::load(&mut tx, company.clone()).await?;
    let mut underlying = None;
    let mut reserve = (0, today());
    if kind == ClassKind::OptionPool {
        let mut f = Fields::new(&body, "");
        underlying = f.uuid_req("underlyingClassId", "Choose the common class the options convert into.");
        if let Some(u) = underlying {
            match l.class(u) {
                None => f.push("underlyingClassId", "unknown_share_class", "That share class doesn't exist in this company.", json!({})),
                Some(c) if c.kind != "common" => f.push("underlyingClassId", "class_kind_mismatch", "Options convert into a common class.", json!({})),
                _ => {}
            }
        }
        reserve.0 = f.int_opt("initialReserve", 0, MAX_SAFE_INT, "Enter a whole number of shares, like 1,500,000.").unwrap_or(0);
        reserve.1 = f.date_opt("reserveDate", "Enter a date, like 2026-11-12.").unwrap_or_else(today);
        if !f.errs.is_empty() {
            return Err(ApiError::validation(f.errs));
        }
    }
    let id = insert_class(&mut tx, cid, kind.as_str(), &t, underlying).await?;
    if kind == ClassKind::OptionPool && reserve.0 > 0 {
        let l2 = Ledger::load(&mut tx, company.clone()).await?;
        let input = json!({"type": "authorize_pool", "effectiveDate": reserve.1.to_string(), "poolClassId": id, "quantity": reserve.0});
        let c = check(&Ctx::from_ledger(&l2, &[], today()), &input, "", Uuid::now_v7(), company.next_seq);
        if c.has_errors() || !c.invariant.is_empty() {
            let errs = c
                .errors
                .into_iter()
                .chain(c.invariant)
                .map(|mut e| {
                    e.pointer = match e.pointer.as_str() {
                        "/quantity" => "/initialReserve".into(),
                        "/effectiveDate" => "/reserveDate".into(),
                        p => p.to_string(),
                    };
                    e
                })
                .collect();
            return Err(ApiError::validation(errs));
        }
        let d = c.draft.ok_or_else(ApiError::internal)?;
        insert_draft(&mut tx, cid, &d, user.id, None, None).await?;
        db::bump(&mut tx, cid, true, 1).await?;
    } else {
        db::bump(&mut tx, cid, true, 0).await?;
    }
    let company = db::company(&mut tx, cid).await?;
    let l = Ledger::load(&mut tx, company).await?;
    let s = l.state(today())?;
    let row = l.class(id).ok_or_else(ApiError::internal)?;
    let dto = class_dto(&l, &s, row);
    let v = l.company.ledger_version;
    tx.commit().await?;
    Ok(json_with(StatusCode::CREATED, vec![etag(v)], dto))
}

#[utoipa::path(patch, path = "/companies/{companyId}/share-classes/{shareClassId}", tag = "Share classes", operation_id = "updateShareClass",
    params(("companyId" = Uuid, Path,), ("shareClassId" = Uuid, Path,), ("If-Match" = String, Header,)), request_body = ShareClassUpdate,
    responses((status = 200, body = ShareClass), (status = 404, body = Problem), (status = 412, body = Problem), (status = 422, body = Problem), (status = 428, body = Problem)))]
pub async fn update(State(st): State<AppState>, _u: CurrentUser, Path((cid, clid)): Path<(Uuid, Uuid)>, headers: HeaderMap, ApiJson(body): ApiJson<Value>) -> ApiResult<Response> {
    let mut tx = st.pool.begin().await?;
    let company = db::lock_company(&mut tx, cid).await?;
    let l = Ledger::load(&mut tx, company.clone()).await?;
    let cur = l.class(clid).ok_or_else(ApiError::not_found)?.clone();
    require_ledger_version(&mut tx, &headers, &company).await?;
    let keys = ["name", "authorized", "originalIssuePrice", "seniority", "liquidationMultiple", "participation", "participationCapMultiple", "conversionRatio"];
    if !body.as_object().is_some_and(|o| o.keys().any(|k| keys.contains(&k.as_str()))) {
        return Err(ApiError::field("", "required", "Change at least one term.", json!({})));
    }
    let kind = ClassKind::parse(&cur.kind).unwrap_or(ClassKind::Common);
    let mut t = parse_terms(&body, kind, Some(&cur)).map_err(ApiError::validation)?;
    let name = t.name.clone().unwrap_or(cur.name.clone());
    if name_taken(&mut tx, cid, &name, Some(clid)).await? {
        return Err(ApiError::field("/name", "name_taken", format!("A class named “{name}” already exists. Use a different name."), json!({"name": name})));
    }
    t.name = Some(name);
    // Replay with the new terms: lowering `authorized` below issued at any date is rejected.
    if kind != ClassKind::OptionPool {
        let mut defs = l.defs.clone();
        if let Some(d) = defs.iter_mut().find(|d| d.id == clid) {
            d.authorized = t.authorized;
        }
        if let Err(e) = ledger::replay(&defs, &l.engine_txs(), None) {
            if matches!(e.code, "exceeds_authorized" | "pool_exceeds_authorized") {
                let issued = l.state(today()).map(|s| s.issued_in(clid)).unwrap_or(0);
                return Err(ApiError::field("/authorized", "authorized_below_issued", format!("Authorized can't be lower than what is issued or reserved (transaction #{} on {} needs more).", e.seq, e.date), json!({"issued": issued, "seq": e.seq, "date": e.date.to_string()})));
            }
        }
    }
    sqlx::query!(
        "UPDATE share_classes SET name = $3, authorized = $4, original_issue_price = $5::text::numeric, seniority = $6,
             liquidation_multiple = $7::text::numeric, participation = $8::text::participation, participation_cap_multiple = $9::text::numeric,
             conversion_ratio = $10::text::numeric, updated_at = now()
         WHERE company_id = $1 AND id = $2",
        cid,
        clid,
        t.name,
        if kind == ClassKind::OptionPool { None } else { t.authorized },
        if kind == ClassKind::Preferred { t.oip.clone() } else { None },
        if kind == ClassKind::Preferred { t.seniority } else { None },
        if kind == ClassKind::Preferred { t.multiple.clone() } else { None },
        if kind == ClassKind::Preferred { t.participation.clone() } else { None },
        if kind == ClassKind::Preferred { t.cap.clone() } else { None },
        if kind == ClassKind::Preferred { t.ratio.clone() } else { None }
    )
    .execute(&mut *tx)
    .await?;
    let v = db::bump(&mut tx, cid, true, 0).await?;
    let company = db::company(&mut tx, cid).await?;
    let l = Ledger::load(&mut tx, company).await?;
    let s = l.state(today())?;
    let dto = class_dto(&l, &s, l.class(clid).ok_or_else(ApiError::internal)?);
    tx.commit().await?;
    Ok(json_with(StatusCode::OK, vec![etag(v)], dto))
}

#[utoipa::path(delete, path = "/companies/{companyId}/share-classes/{shareClassId}", tag = "Share classes", operation_id = "deleteShareClass",
    params(("companyId" = Uuid, Path,), ("shareClassId" = Uuid, Path,)),
    responses((status = 204, description = "Deleted."), (status = 404, body = Problem), (status = 409, body = Problem)))]
pub async fn delete(State(st): State<AppState>, _u: CurrentUser, Path((cid, clid)): Path<(Uuid, Uuid)>) -> ApiResult<StatusCode> {
    let mut tx = st.pool.begin().await?;
    db::lock_company(&mut tx, cid).await?;
    let exists = sqlx::query_scalar!(r#"SELECT EXISTS (SELECT 1 FROM share_classes WHERE company_id = $1 AND id = $2) AS "e!""#, cid, clid).fetch_one(&mut *tx).await?;
    if !exists {
        return Err(ApiError::not_found());
    }
    let n = sqlx::query_scalar!(
        r#"SELECT ((SELECT count(*) FROM transactions WHERE share_class_id = $1) + (SELECT count(*) FROM share_classes WHERE underlying_class_id = $1)) AS "n!""#,
        clid
    )
    .fetch_one(&mut *tx)
    .await?;
    if n > 0 {
        return Err(ApiError::conflict("class_in_use", format!("This class is used by {n} transaction(s) or pool(s) and can't be deleted.")).with("params", json!({"count": n})));
    }
    sqlx::query!("DELETE FROM share_classes WHERE company_id = $1 AND id = $2", cid, clid).execute(&mut *tx).await?;
    db::bump(&mut tx, cid, true, 0).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
