//! Stakeholders (F7, F8).

use std::collections::BTreeMap;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::PgConnection;
use tranche_engine::num::{fmt_money, fmt_price, parse_decimal, q, Q};
use uuid::Uuid;

use crate::auth::CurrentUser;
use crate::db::{self, today, Ledger};
use crate::dto::*;
use crate::error::{ApiError, ApiResult};
use crate::http::{decode_cursor, encode_cursor, json_with, ApiJson, Fields};
use crate::AppState;

struct Row {
    id: Uuid,
    name: String,
    kind: String,
    email: Option<String>,
    external_id: Option<String>,
    created_at: chrono::DateTime<chrono::Utc>,
    updated_at: chrono::DateTime<chrono::Utc>,
    has_tx: bool,
    last_activity: Option<chrono::NaiveDate>,
}

impl Row {
    fn dto(self) -> Stakeholder {
        Stakeholder {
            id: self.id,
            name: self.name,
            kind: self.kind,
            email: self.email,
            external_id: self.external_id,
            has_transactions: self.has_tx,
            last_activity_date: self.last_activity,
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

async fn one(conn: &mut PgConnection, company: Uuid, id: Uuid) -> ApiResult<Stakeholder> {
    let r = sqlx::query_as!(
        Row,
        r#"SELECT s.id, s.name, s.kind::text AS "kind!", s.email::text AS email, s.external_id, s.created_at, s.updated_at,
                  EXISTS (SELECT 1 FROM transactions t WHERE t.stakeholder_id = s.id OR t.counterparty_id = s.id) AS "has_tx!",
                  (SELECT max(t.effective_date) FROM transactions t WHERE (t.stakeholder_id = s.id OR t.counterparty_id = s.id) AND t.status = 'active') AS last_activity
           FROM stakeholders s WHERE s.company_id = $1 AND s.id = $2"#,
        company,
        id
    )
    .fetch_optional(conn)
    .await?
    .ok_or_else(ApiError::not_found)?;
    Ok(r.dto())
}

#[derive(Debug, Deserialize, Default)]
pub struct ListQuery {
    pub kind: Option<String>,
    pub q: Option<String>,
    pub limit: Option<String>,
    pub cursor: Option<String>,
}

#[utoipa::path(get, path = "/companies/{companyId}/stakeholders", tag = "Stakeholders", operation_id = "listStakeholders",
    params(("companyId" = Uuid, Path,), ("kind" = Option<String>, Query,), ("q" = Option<String>, Query,), ("limit" = Option<i64>, Query,), ("cursor" = Option<String>, Query,)),
    responses((status = 200, body = StakeholderPage), (status = 400, body = Problem), (status = 404, body = Problem)))]
pub async fn list(State(st): State<AppState>, _u: CurrentUser, Path(cid): Path<Uuid>, Query(qs): Query<ListQuery>) -> ApiResult<axum::Json<StakeholderPage>> {
    let kind = qs.kind.filter(|k| !k.is_empty());
    if let Some(k) = &kind {
        if !StakeholderKind::ALL.contains(&k.as_str()) {
            return Err(ApiError::bad_request("Unknown stakeholder kind."));
        }
    }
    let qv = qs.q.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    if qv.as_ref().is_some_and(|s| s.chars().count() > 160) {
        return Err(ApiError::bad_request("`q` is limited to 160 characters."));
    }
    let pattern = qv.as_ref().map(|s| format!("%{}%", s.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")));
    let limit = match qs.limit.as_deref() {
        None | Some("") => 500,
        Some(s) => s.parse::<i64>().ok().filter(|n| (1..=500).contains(n)).ok_or_else(|| ApiError::bad_request("`limit` must be between 1 and 500."))?,
    };
    let fp = format!("{kind:?}|{qv:?}");
    let (kname, kid) = match qs.cursor.as_deref().filter(|c| !c.is_empty()) {
        None => (None, None),
        Some(c) => {
            let k = decode_cursor(c, &fp)?;
            let n = k.get(0).and_then(Value::as_str).map(str::to_string);
            let i = k.get(1).and_then(Value::as_str).and_then(|s| Uuid::parse_str(s).ok());
            if n.is_none() || i.is_none() {
                return Err(ApiError::new(StatusCode::BAD_REQUEST, "cursor_invalid").detail("Malformed cursor."));
            }
            (n, i)
        }
    };
    let mut conn = st.pool.acquire().await?;
    db::company(&mut conn, cid).await?;
    let rows = sqlx::query_as!(
        Row,
        r#"SELECT s.id, s.name, s.kind::text AS "kind!", s.email::text AS email, s.external_id, s.created_at, s.updated_at,
                  EXISTS (SELECT 1 FROM transactions t WHERE t.stakeholder_id = s.id OR t.counterparty_id = s.id) AS "has_tx!",
                  (SELECT max(t.effective_date) FROM transactions t WHERE (t.stakeholder_id = s.id OR t.counterparty_id = s.id) AND t.status = 'active') AS last_activity
           FROM stakeholders s
           WHERE s.company_id = $1
             AND ($2::text IS NULL OR s.kind::text = $2)
             AND ($3::text IS NULL OR s.name ILIKE $3 OR s.email::text ILIKE $3 OR s.external_id ILIKE $3)
             AND ($4::text IS NULL OR (lower(s.name), s.id) > ($4, $5::uuid))
           ORDER BY lower(s.name), s.id
           LIMIT $6"#,
        cid,
        kind,
        pattern,
        kname,
        kid,
        limit + 1
    )
    .fetch_all(&mut *conn)
    .await?;
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM stakeholders s WHERE s.company_id = $1 AND ($2::text IS NULL OR s.kind::text = $2)
             AND ($3::text IS NULL OR s.name ILIKE $3 OR s.email::text ILIKE $3 OR s.external_id ILIKE $3)"#,
        cid,
        kind,
        pattern
    )
    .fetch_one(&mut *conn)
    .await?;
    let mut items: Vec<Stakeholder> = rows.into_iter().map(Row::dto).collect();
    let next = if items.len() as i64 > limit {
        items.truncate(limit as usize);
        items.last().map(|s| encode_cursor(json!([s.name.to_lowercase(), s.id.to_string()]), &fp))
    } else {
        None
    };
    Ok(axum::Json(StakeholderPage { items, next_cursor: next, total }))
}

struct Parsed {
    name: Option<String>,
    kind: Option<String>,
    email: Option<Option<String>>,
    external_id: Option<Option<String>>,
}

fn parse(body: &Value, partial: bool) -> Result<Parsed, Vec<FieldError>> {
    let mut f = Fields::new(body, "");
    let name = if !partial || body.get("name").is_some() { f.str_req("name", 160, "Enter a name.", "Keep the name under 160 characters.") } else { None };
    let kind = if !partial || body.get("kind").is_some() { f.enum_req("kind", &StakeholderKind::ALL, "Choose a stakeholder type.") } else { None };
    let email = if body.get("email").is_some() {
        let e = f.str_opt("email", 254, "Keep the email under 254 characters.");
        if let Some(e) = &e {
            let ok = e.split_once('@').map(|(a, b)| !a.is_empty() && b.contains('.') && !b.starts_with('.') && !e.contains(' ')).unwrap_or(false);
            if !ok {
                f.push("email", "invalid_format", "Enter an email like name@example.com.", json!({}));
            }
        }
        Some(e)
    } else {
        None
    };
    let external_id = if body.get("externalId").is_some() { Some(f.str_opt("externalId", 64, "Keep the external ID under 64 characters.")) } else { None };
    if !f.errs.is_empty() {
        return Err(f.errs);
    }
    Ok(Parsed { name, kind, email, external_id })
}

async fn check_external_id(conn: &mut PgConnection, company: Uuid, ext: &Option<String>, except: Option<Uuid>) -> ApiResult<()> {
    if let Some(e) = ext {
        let other = sqlx::query!("SELECT name FROM stakeholders WHERE company_id = $1 AND external_id = $2 AND ($3::uuid IS NULL OR id <> $3)", company, e, except).fetch_optional(conn).await?;
        if let Some(o) = other {
            return Err(ApiError::field("/externalId", "external_id_taken", format!("External ID {e} is already used by {}.", o.name), json!({"id": e, "name": o.name})));
        }
    }
    Ok(())
}

/// Inserts a stakeholder (shared with seeding and import).
pub async fn insert(conn: &mut PgConnection, company: Uuid, name: &str, kind: &str, email: Option<&str>, external_id: Option<&str>) -> ApiResult<Uuid> {
    let id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO stakeholders (id, company_id, name, kind, email, external_id) VALUES ($1, $2, $3, $4::text::stakeholder_kind, $5::text, $6)",
        id,
        company,
        name,
        kind,
        email,
        external_id
    )
    .execute(conn)
    .await?;
    Ok(id)
}

#[utoipa::path(post, path = "/companies/{companyId}/stakeholders", tag = "Stakeholders", operation_id = "createStakeholder",
    params(("companyId" = Uuid, Path,)), request_body = StakeholderInput,
    responses((status = 201, body = Stakeholder), (status = 404, body = Problem), (status = 422, body = Problem)))]
pub async fn create(State(st): State<AppState>, _u: CurrentUser, Path(cid): Path<Uuid>, ApiJson(body): ApiJson<Value>) -> ApiResult<Response> {
    let mut tx = st.pool.begin().await?;
    db::lock_company(&mut tx, cid).await?;
    let p = parse(&body, false).map_err(ApiError::validation)?;
    let ext = p.external_id.flatten();
    check_external_id(&mut tx, cid, &ext, None).await?;
    let (Some(name), Some(kind)) = (p.name, p.kind) else { return Err(ApiError::internal()) };
    let id = insert(&mut tx, cid, &name, &kind, p.email.flatten().as_deref(), ext.as_deref()).await?;
    db::bump(&mut tx, cid, false, 0).await?;
    let dto = one(&mut tx, cid, id).await?;
    tx.commit().await?;
    Ok(json_with(StatusCode::CREATED, vec![], dto))
}

#[utoipa::path(get, path = "/companies/{companyId}/stakeholders/{stakeholderId}", tag = "Stakeholders", operation_id = "getStakeholder",
    params(("companyId" = Uuid, Path,), ("stakeholderId" = Uuid, Path,)),
    responses((status = 200, body = StakeholderDetail), (status = 404, body = Problem)))]
pub async fn get(State(st): State<AppState>, _u: CurrentUser, Path((cid, sid)): Path<(Uuid, Uuid)>) -> ApiResult<axum::Json<StakeholderDetail>> {
    let mut conn = st.pool.acquire().await?;
    let s = one(&mut conn, cid, sid).await?;
    let l = Ledger::load_id(&mut conn, cid).await?;
    Ok(axum::Json(detail(&l, s)?))
}

/// Holdings with lots and the illustrative value (shared with explain).
pub fn detail(l: &Ledger, s: Stakeholder) -> ApiResult<StakeholderDetail> {
    let as_of = today();
    let (st, ct) = l.project(as_of)?;
    let row = ct.holders.iter().find(|h| h.id == s.id);
    let illustrative = match (&st.last_priced, row) {
        (Some(p), Some(r)) => Some(IllustrativeValue {
            amount: fmt_money(&(q(r.fd) * &p.price)),
            price_per_share: fmt_price(&p.price),
            source: format!("{}, {}", l.class_name(p.class), p.date.format("%-d %b %Y")),
        }),
        _ => None,
    };
    let price = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).and_then(parse_decimal);
    let mut lots: BTreeMap<Uuid, Vec<Lot>> = BTreeMap::new();
    let mut basis: BTreeMap<Uuid, Q> = BTreeMap::new();
    for r in l.active().filter(|r| r.effective_date <= as_of) {
        let p = &r.payload;
        let qty = p.get("quantity").and_then(Value::as_i64).unwrap_or(0);
        let amount = r.derived.get("amount").and_then(Value::as_str).and_then(parse_decimal);
        let (class, n, pps, incoming) = match r.tx_type.as_str() {
            "issue_shares" if r.stakeholder_id == Some(s.id) => (r.share_class_id, qty, price(p, "pricePerShare"), true),
            "exercise" if r.stakeholder_id == Some(s.id) => {
                let strike = r.ref_tx_id.and_then(|g| l.row(g)).and_then(|g| price(&g.payload, "strikePrice"));
                (r.share_class_id, qty, strike, true)
            }
            "convert" if r.stakeholder_id == Some(s.id) => (r.share_class_id, r.derived.get("sharesIssued").and_then(Value::as_i64).unwrap_or(0), price(&r.derived, "conversionPrice"), true),
            "transfer" if r.counterparty_id == Some(s.id) => (r.share_class_id, qty, price(p, "pricePerShare"), true),
            "transfer" if r.stakeholder_id == Some(s.id) => (r.share_class_id, -qty, price(p, "pricePerShare"), false),
            "cancel" if r.stakeholder_id == Some(s.id) && p.get("target").and_then(Value::as_str) == Some("shares") => (r.share_class_id, -qty, price(p, "repurchasePricePerShare"), false),
            _ => continue,
        };
        let Some(class) = class else { continue };
        lots.entry(class).or_default().push(Lot { transaction_id: r.id, seq: r.seq, date: r.effective_date, type_: r.tx_type.clone(), quantity: n, price_per_share: pps.as_ref().map(fmt_price) });
        if incoming {
            let cost = if r.tx_type == "convert" { amount } else { amount.or_else(|| pps.map(|x| x * q(n))) };
            *basis.entry(class).or_default() += cost.unwrap_or_default();
        }
    }
    let holdings = row
        .map(|r| {
            r.holdings
                .iter()
                .map(|h| DetailHolding {
                    share_class: NamedRef { id: h.class, name: l.class_name(h.class) },
                    shares: h.shares,
                    cost_basis: fmt_money(&basis.get(&h.class).cloned().unwrap_or_default()),
                    lots: lots.remove(&h.class).unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(StakeholderDetail { stakeholder: s, illustrative_value: illustrative, holdings })
}

#[utoipa::path(patch, path = "/companies/{companyId}/stakeholders/{stakeholderId}", tag = "Stakeholders", operation_id = "updateStakeholder",
    params(("companyId" = Uuid, Path,), ("stakeholderId" = Uuid, Path,)), request_body = StakeholderUpdate,
    responses((status = 200, body = Stakeholder), (status = 404, body = Problem), (status = 422, body = Problem)))]
pub async fn update(State(st): State<AppState>, _u: CurrentUser, Path((cid, sid)): Path<(Uuid, Uuid)>, ApiJson(body): ApiJson<Value>) -> ApiResult<axum::Json<Stakeholder>> {
    let mut tx = st.pool.begin().await?;
    db::lock_company(&mut tx, cid).await?;
    let cur = one(&mut tx, cid, sid).await?;
    let obj = body.as_object().ok_or_else(|| ApiError::bad_request("Send a JSON object."))?;
    if !obj.keys().any(|k| ["name", "kind", "email", "externalId"].contains(&k.as_str())) {
        return Err(ApiError::field("", "required", "Change at least one field.", json!({})));
    }
    let p = parse(&body, true).map_err(ApiError::validation)?;
    if let Some(ext) = &p.external_id {
        check_external_id(&mut tx, cid, ext, Some(sid)).await?;
    }
    let name = p.name.unwrap_or(cur.name);
    let kind = p.kind.unwrap_or(cur.kind);
    let email = p.email.unwrap_or(cur.email);
    let ext = p.external_id.unwrap_or(cur.external_id);
    sqlx::query!(
        "UPDATE stakeholders SET name = $3, kind = $4::text::stakeholder_kind, email = $5::text, external_id = $6, updated_at = now() WHERE company_id = $1 AND id = $2",
        cid,
        sid,
        name,
        kind,
        email,
        ext
    )
    .execute(&mut *tx)
    .await?;
    db::bump(&mut tx, cid, false, 0).await?;
    let dto = one(&mut tx, cid, sid).await?;
    tx.commit().await?;
    Ok(axum::Json(dto))
}

#[utoipa::path(delete, path = "/companies/{companyId}/stakeholders/{stakeholderId}", tag = "Stakeholders", operation_id = "deleteStakeholder",
    params(("companyId" = Uuid, Path,), ("stakeholderId" = Uuid, Path,)),
    responses((status = 204, description = "Deleted."), (status = 404, body = Problem), (status = 409, body = Problem)))]
pub async fn delete(State(st): State<AppState>, _u: CurrentUser, Path((cid, sid)): Path<(Uuid, Uuid)>) -> ApiResult<StatusCode> {
    let mut tx = st.pool.begin().await?;
    db::lock_company(&mut tx, cid).await?;
    let s = one(&mut tx, cid, sid).await?;
    if s.has_transactions {
        return Err(ApiError::conflict("stakeholder_has_transactions", format!("{} has ledger history and can't be deleted.", s.name)));
    }
    sqlx::query!("DELETE FROM stakeholders WHERE company_id = $1 AND id = $2", cid, sid).execute(&mut *tx).await?;
    db::bump(&mut tx, cid, false, 0).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
