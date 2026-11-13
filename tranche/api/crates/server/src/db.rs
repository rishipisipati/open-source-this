//! Repository helpers shared by modules: company rows, classes, stakeholders, and the active
//! ledger converted into engine transactions.

use std::collections::{BTreeMap, HashMap};

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::Value;
use sqlx::PgConnection;
use tranche_engine::captable::{self, CapTable, Holder};
use tranche_engine::ledger::{self, ClassDef, ClassKind, Op, Participation, ReplayError, State, Tx};
use tranche_engine::num::{parse_decimal, Q};
use tranche_engine::vesting::{frequency_months, Terms};
use uuid::Uuid;

use crate::dto::{self, TxRef, UserRef};
use crate::error::{ApiError, ApiResult};

#[derive(Debug, Clone)]
pub struct CompanyRow {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub currency: String,
    pub incorporation_date: Option<NaiveDate>,
    pub ledger_version: i64,
    pub data_version: i64,
    pub next_seq: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub async fn company(conn: &mut PgConnection, id: Uuid) -> ApiResult<CompanyRow> {
    sqlx::query_as!(
        CompanyRow,
        r#"SELECT id, name, slug, currency::text AS "currency!", incorporation_date, ledger_version, data_version, next_seq, created_at, updated_at
           FROM companies WHERE id = $1"#,
        id
    )
    .fetch_optional(conn)
    .await?
    .ok_or_else(ApiError::not_found)
}

/// Locks the company row for a ledger write (serialises writes per company, ADR D3).
pub async fn lock_company(conn: &mut PgConnection, id: Uuid) -> ApiResult<CompanyRow> {
    sqlx::query_as!(
        CompanyRow,
        r#"SELECT id, name, slug, currency::text AS "currency!", incorporation_date, ledger_version, data_version, next_seq, created_at, updated_at
           FROM companies WHERE id = $1 FOR UPDATE"#,
        id
    )
    .fetch_optional(conn)
    .await?
    .ok_or_else(ApiError::not_found)
}

/// Bumps `ledger_version` (when `ledger`) and `data_version`, and advances `next_seq` by `seqs`.
pub async fn bump(conn: &mut PgConnection, id: Uuid, ledger: bool, seqs: i64) -> ApiResult<i64> {
    let v = sqlx::query_scalar!(
        "UPDATE companies SET ledger_version = ledger_version + CASE WHEN $2 THEN 1 ELSE 0 END,
             data_version = data_version + 1, next_seq = next_seq + $3, updated_at = now()
         WHERE id = $1 RETURNING ledger_version",
        id,
        ledger,
        seqs
    )
    .fetch_one(conn)
    .await?;
    Ok(v)
}

#[derive(Debug, Clone)]
pub struct ClassRow {
    pub id: Uuid,
    pub name: String,
    pub kind: String,
    pub underlying_class_id: Option<Uuid>,
    pub authorized: Option<i64>,
    pub original_issue_price: Option<String>,
    pub seniority: Option<i32>,
    pub liquidation_multiple: Option<String>,
    pub participation: Option<String>,
    pub participation_cap_multiple: Option<String>,
    pub conversion_ratio: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl ClassRow {
    pub fn def(&self) -> ClassDef {
        let d = |s: &Option<String>| s.as_deref().and_then(parse_decimal);
        ClassDef {
            id: self.id,
            name: self.name.clone(),
            kind: ClassKind::parse(&self.kind).unwrap_or(ClassKind::Common),
            underlying: self.underlying_class_id,
            authorized: self.authorized,
            oip: d(&self.original_issue_price),
            seniority: self.seniority,
            multiple: d(&self.liquidation_multiple),
            participation: self.participation.as_deref().and_then(Participation::parse),
            cap_multiple: d(&self.participation_cap_multiple),
            conversion_ratio: d(&self.conversion_ratio),
        }
    }
}

pub async fn classes(conn: &mut PgConnection, company: Uuid) -> ApiResult<Vec<ClassRow>> {
    Ok(sqlx::query_as!(
        ClassRow,
        r#"SELECT id, name, kind::text AS "kind!", underlying_class_id, authorized,
                  original_issue_price::text AS original_issue_price, seniority,
                  liquidation_multiple::text AS liquidation_multiple, participation::text AS participation,
                  participation_cap_multiple::text AS participation_cap_multiple, conversion_ratio::text AS conversion_ratio,
                  created_at, updated_at
           FROM share_classes WHERE company_id = $1 ORDER BY created_at, id"#,
        company
    )
    .fetch_all(conn)
    .await?)
}

#[derive(Debug, Clone)]
pub struct HolderRow {
    pub id: Uuid,
    pub name: String,
    pub kind: String,
    pub email: Option<String>,
    pub external_id: Option<String>,
}

pub async fn holders(conn: &mut PgConnection, company: Uuid) -> ApiResult<Vec<HolderRow>> {
    Ok(sqlx::query_as!(
        HolderRow,
        r#"SELECT id, name, kind::text AS "kind!", email::text AS email, external_id FROM stakeholders WHERE company_id = $1 ORDER BY lower(name), id"#,
        company
    )
    .fetch_all(conn)
    .await?)
}

/// A full transaction row as stored.
#[derive(Debug, Clone)]
pub struct TxRow {
    pub id: Uuid,
    pub seq: i64,
    pub effective_date: NaiveDate,
    pub tx_type: String,
    pub payload: Value,
    pub derived: Value,
    pub stakeholder_id: Option<Uuid>,
    pub counterparty_id: Option<Uuid>,
    pub share_class_id: Option<Uuid>,
    pub ref_tx_id: Option<Uuid>,
    pub certificate_id: Option<String>,
    pub note: Option<String>,
    pub status: String,
    pub replaces_tx_id: Option<Uuid>,
    pub replaced_by: Option<Uuid>,
    pub void_reason: Option<String>,
    pub voided_at: Option<DateTime<Utc>>,
    pub voided_by: Option<Uuid>,
    pub voided_by_name: Option<String>,
    pub import_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub created_by: Uuid,
    pub created_by_name: String,
}

impl TxRow {
    pub fn to_dto(&self) -> dto::Transaction {
        dto::Transaction {
            id: self.id,
            seq: self.seq,
            type_: self.tx_type.clone(),
            effective_date: self.effective_date,
            status: self.status.clone(),
            input: self.payload.clone(),
            derived: self.derived.clone(),
            created_at: self.created_at,
            created_by: UserRef { id: self.created_by, display_name: self.created_by_name.clone() },
            replaces_transaction_id: self.replaces_tx_id,
            replaced_by_transaction_id: self.replaced_by,
            voided_at: self.voided_at,
            voided_by: match (self.voided_by, &self.voided_by_name) {
                (Some(id), Some(n)) => Some(UserRef { id, display_name: n.clone() }),
                _ => None,
            },
            void_reason: self.void_reason.clone(),
            import_id: self.import_id,
        }
    }
    pub fn tx_ref(&self) -> TxRef {
        TxRef { transaction_id: self.id, seq: self.seq, type_: self.tx_type.clone(), effective_date: self.effective_date }
    }
}

/// Every transaction (active and voided) of a company, in (date, seq) order.
pub async fn all_txs(conn: &mut PgConnection, company: Uuid) -> ApiResult<Vec<TxRow>> {
    Ok(sqlx::query_as!(
        TxRow,
        r#"SELECT t.id, t.seq, t.effective_date, t.type::text AS "tx_type!", t.payload, t.derived,
                  t.stakeholder_id, t.counterparty_id, t.share_class_id, t.ref_tx_id, t.certificate_id, t.note,
                  t.status::text AS "status!", t.replaces_tx_id,
                  (SELECT r.id FROM transactions r WHERE r.replaces_tx_id = t.id ORDER BY r.seq LIMIT 1) AS replaced_by,
                  t.void_reason, t.voided_at, t.voided_by, vu.display_name AS "voided_by_name?",
                  t.import_id, t.created_at, t.created_by, cu.display_name AS created_by_name
           FROM transactions t
           JOIN users cu ON cu.id = t.created_by
           LEFT JOIN users vu ON vu.id = t.voided_by
           WHERE t.company_id = $1
           ORDER BY t.effective_date, t.seq"#,
        company
    )
    .fetch_all(conn)
    .await?)
}

pub async fn tx_by_id(conn: &mut PgConnection, company: Uuid, id: Uuid) -> ApiResult<TxRow> {
    sqlx::query_as!(
        TxRow,
        r#"SELECT t.id, t.seq, t.effective_date, t.type::text AS "tx_type!", t.payload, t.derived,
                  t.stakeholder_id, t.counterparty_id, t.share_class_id, t.ref_tx_id, t.certificate_id, t.note,
                  t.status::text AS "status!", t.replaces_tx_id,
                  (SELECT r.id FROM transactions r WHERE r.replaces_tx_id = t.id ORDER BY r.seq LIMIT 1) AS replaced_by,
                  t.void_reason, t.voided_at, t.voided_by, vu.display_name AS "voided_by_name?",
                  t.import_id, t.created_at, t.created_by, cu.display_name AS created_by_name
           FROM transactions t
           JOIN users cu ON cu.id = t.created_by
           LEFT JOIN users vu ON vu.id = t.voided_by
           WHERE t.company_id = $1 AND t.id = $2"#,
        company,
        id
    )
    .fetch_optional(conn)
    .await?
    .ok_or_else(ApiError::not_found)
}

fn s<'a>(p: &'a Value, k: &str) -> Option<&'a str> {
    p.get(k).and_then(Value::as_str)
}
fn u(p: &Value, k: &str) -> Option<Uuid> {
    s(p, k).and_then(|x| Uuid::parse_str(x).ok())
}
fn i(p: &Value, k: &str) -> Option<i64> {
    p.get(k).and_then(Value::as_i64)
}
fn d(p: &Value, k: &str) -> Option<NaiveDate> {
    s(p, k).and_then(|x| NaiveDate::parse_from_str(x, "%Y-%m-%d").ok())
}
fn q(p: &Value, k: &str) -> Option<Q> {
    s(p, k).and_then(parse_decimal)
}

/// Converts a stored (normalised) payload into an engine operation.
pub fn op_from_payload(tx_type: &str, p: &Value, derived: &Value) -> Option<Op> {
    Some(match tx_type {
        "issue_shares" => Op::IssueShares { holder: u(p, "stakeholderId")?, class: u(p, "shareClassId")?, quantity: i(p, "quantity")?, price: q(p, "pricePerShare") },
        "grant_options" => {
            let qty = i(p, "quantity")?;
            let start = d(p, "vestingStartDate")?;
            let date = d(p, "effectiveDate")?;
            Op::Grant {
                holder: u(p, "stakeholderId")?,
                pool: u(p, "poolClassId")?,
                quantity: qty,
                strike: q(p, "strikePrice")?,
                terms: Terms {
                    quantity: qty,
                    start,
                    months: i(p, "vestingMonths")? as u32,
                    cliff: i(p, "cliffMonths")? as u32,
                    frequency: frequency_months(s(p, "vestingFrequency")?)?,
                },
                expiration: d(p, "expirationDate").unwrap_or_else(|| tranche_engine::vesting::add_months(date, 120)),
            }
        }
        "exercise" => Op::Exercise { grant: u(p, "grantId")?, quantity: i(p, "quantity")? },
        "transfer" => Op::Transfer { from: u(p, "fromStakeholderId")?, to: u(p, "toStakeholderId")?, class: u(p, "shareClassId")?, quantity: i(p, "quantity")? },
        "cancel" => {
            if s(p, "target")? == "options" {
                Op::CancelOptions { grant: u(p, "grantId")?, quantity: i(p, "quantity")?, return_to_pool: p.get("returnToPool").and_then(Value::as_bool).unwrap_or(true) }
            } else {
                Op::CancelShares { holder: u(p, "stakeholderId")?, class: u(p, "shareClassId")?, quantity: i(p, "quantity")? }
            }
        }
        "issue_safe" => Op::IssueSafe { holder: u(p, "stakeholderId")?, principal: q(p, "principal")?, cap: q(p, "valuationCap"), discount: q(p, "discount") },
        "convert" => Op::Convert {
            safe: u(p, "safeId")?,
            class: u(p, "shareClassId")?,
            shares: derived.get("sharesIssued").and_then(Value::as_i64)?,
            price: derived.get("conversionPrice").and_then(Value::as_str).and_then(parse_decimal).or_else(|| q(p, "roundPricePerShare"))?,
        },
        "authorize_pool" => Op::AuthorizePool { pool: u(p, "poolClassId")?, quantity: i(p, "quantity")? },
        _ => return None,
    })
}

/// The company ledger loaded for computation.
pub struct Ledger {
    pub company: CompanyRow,
    pub classes: Vec<ClassRow>,
    pub defs: Vec<ClassDef>,
    pub holders: Vec<HolderRow>,
    /// All rows (active and voided), (date, seq) order.
    pub rows: Vec<TxRow>,
}

impl Ledger {
    pub async fn load(conn: &mut PgConnection, company: CompanyRow) -> ApiResult<Ledger> {
        let classes = classes(conn, company.id).await?;
        let defs = classes.iter().map(ClassRow::def).collect();
        let holders = holders(conn, company.id).await?;
        let rows = all_txs(conn, company.id).await?;
        Ok(Ledger { company, classes, defs, holders, rows })
    }

    pub async fn load_id(conn: &mut PgConnection, id: Uuid) -> ApiResult<Ledger> {
        let c = company(conn, id).await?;
        Self::load(conn, c).await
    }

    /// Every company's ledger, ordered by company name, in four queries (not 1 + 3 per company).
    pub async fn load_all(conn: &mut PgConnection) -> ApiResult<Vec<Ledger>> {
        let companies = sqlx::query_as!(
            CompanyRow,
            r#"SELECT id, name, slug, currency::text AS "currency!", incorporation_date, ledger_version, data_version, next_seq, created_at, updated_at
               FROM companies ORDER BY lower(name), id"#
        )
        .fetch_all(&mut *conn)
        .await?;
        if companies.is_empty() {
            return Ok(vec![]);
        }
        let ids: Vec<Uuid> = companies.iter().map(|c| c.id).collect();
        let mut classes: HashMap<Uuid, Vec<ClassRow>> = HashMap::new();
        for r in sqlx::query!(
            r#"SELECT company_id, id, name, kind::text AS "kind!", underlying_class_id, authorized,
                      original_issue_price::text AS original_issue_price, seniority,
                      liquidation_multiple::text AS liquidation_multiple, participation::text AS participation,
                      participation_cap_multiple::text AS participation_cap_multiple, conversion_ratio::text AS conversion_ratio,
                      created_at, updated_at
               FROM share_classes WHERE company_id = ANY($1) ORDER BY created_at, id"#,
            &ids
        )
        .fetch_all(&mut *conn)
        .await?
        {
            classes.entry(r.company_id).or_default().push(ClassRow {
                id: r.id,
                name: r.name,
                kind: r.kind,
                underlying_class_id: r.underlying_class_id,
                authorized: r.authorized,
                original_issue_price: r.original_issue_price,
                seniority: r.seniority,
                liquidation_multiple: r.liquidation_multiple,
                participation: r.participation,
                participation_cap_multiple: r.participation_cap_multiple,
                conversion_ratio: r.conversion_ratio,
                created_at: r.created_at,
                updated_at: r.updated_at,
            });
        }
        let mut holders: HashMap<Uuid, Vec<HolderRow>> = HashMap::new();
        for r in sqlx::query!(
            r#"SELECT company_id, id, name, kind::text AS "kind!", email::text AS email, external_id
               FROM stakeholders WHERE company_id = ANY($1) ORDER BY lower(name), id"#,
            &ids
        )
        .fetch_all(&mut *conn)
        .await?
        {
            holders.entry(r.company_id).or_default().push(HolderRow { id: r.id, name: r.name, kind: r.kind, email: r.email, external_id: r.external_id });
        }
        let mut rows: HashMap<Uuid, Vec<TxRow>> = HashMap::new();
        for r in sqlx::query!(
            r#"SELECT t.company_id, t.id, t.seq, t.effective_date, t.type::text AS "tx_type!", t.payload, t.derived,
                      t.stakeholder_id, t.counterparty_id, t.share_class_id, t.ref_tx_id, t.certificate_id, t.note,
                      t.status::text AS "status!", t.replaces_tx_id,
                      (SELECT r.id FROM transactions r WHERE r.replaces_tx_id = t.id ORDER BY r.seq LIMIT 1) AS replaced_by,
                      t.void_reason, t.voided_at, t.voided_by, vu.display_name AS "voided_by_name?",
                      t.import_id, t.created_at, t.created_by, cu.display_name AS created_by_name
               FROM transactions t
               JOIN users cu ON cu.id = t.created_by
               LEFT JOIN users vu ON vu.id = t.voided_by
               WHERE t.company_id = ANY($1)
               ORDER BY t.effective_date, t.seq"#,
            &ids
        )
        .fetch_all(&mut *conn)
        .await?
        {
            rows.entry(r.company_id).or_default().push(TxRow {
                id: r.id,
                seq: r.seq,
                effective_date: r.effective_date,
                tx_type: r.tx_type,
                payload: r.payload,
                derived: r.derived,
                stakeholder_id: r.stakeholder_id,
                counterparty_id: r.counterparty_id,
                share_class_id: r.share_class_id,
                ref_tx_id: r.ref_tx_id,
                certificate_id: r.certificate_id,
                note: r.note,
                status: r.status,
                replaces_tx_id: r.replaces_tx_id,
                replaced_by: r.replaced_by,
                void_reason: r.void_reason,
                voided_at: r.voided_at,
                voided_by: r.voided_by,
                voided_by_name: r.voided_by_name,
                import_id: r.import_id,
                created_at: r.created_at,
                created_by: r.created_by,
                created_by_name: r.created_by_name,
            });
        }
        Ok(companies
            .into_iter()
            .map(|company| {
                let classes = classes.remove(&company.id).unwrap_or_default();
                let defs = classes.iter().map(ClassRow::def).collect();
                let holders = holders.remove(&company.id).unwrap_or_default();
                let rows = rows.remove(&company.id).unwrap_or_default();
                Ledger { company, classes, defs, holders, rows }
            })
            .collect())
    }

    pub fn active(&self) -> impl Iterator<Item = &TxRow> {
        self.rows.iter().filter(|r| r.status == "active")
    }

    /// Active transactions as engine transactions.
    pub fn engine_txs(&self) -> Vec<Tx> {
        self.active()
            .filter_map(|r| op_from_payload(&r.tx_type, &r.payload, &r.derived).map(|op| Tx { id: r.id, seq: r.seq, date: r.effective_date, op }))
            .collect()
    }

    pub fn engine_holders(&self) -> Vec<Holder> {
        self.holders.iter().map(|h| Holder { id: h.id, name: h.name.clone(), kind: h.kind.clone() }).collect()
    }

    pub fn state(&self, as_of: NaiveDate) -> ApiResult<State> {
        ledger::replay(&self.defs, &self.engine_txs(), Some(as_of)).map_err(replay_internal)
    }

    pub fn project(&self, as_of: NaiveDate) -> ApiResult<(State, CapTable)> {
        let st = self.state(as_of)?;
        let ct = captable::build(&st, &self.defs, &self.engine_holders(), as_of);
        Ok((st, ct))
    }

    pub fn class(&self, id: Uuid) -> Option<&ClassRow> {
        self.classes.iter().find(|c| c.id == id)
    }
    pub fn holder(&self, id: Uuid) -> Option<&HolderRow> {
        self.holders.iter().find(|h| h.id == id)
    }
    pub fn holder_name(&self, id: Uuid) -> String {
        self.holder(id).map(|h| h.name.clone()).unwrap_or_else(|| "Unknown".into())
    }
    pub fn class_name(&self, id: Uuid) -> String {
        self.class(id).map(|c| c.name.clone()).unwrap_or_else(|| "Unknown".into())
    }
    pub fn row(&self, id: Uuid) -> Option<&TxRow> {
        self.rows.iter().find(|r| r.id == id)
    }

    /// Timeline of the scrubber: one event per distinct effective date of active transactions.
    pub fn timeline(&self) -> dto::Timeline {
        let mut by_date: BTreeMap<NaiveDate, (i64, Vec<String>)> = BTreeMap::new();
        for r in self.active() {
            let e = by_date.entry(r.effective_date).or_default();
            e.0 += 1;
            let label = match r.tx_type.as_str() {
                "issue_shares" => r.share_class_id.and_then(|c| self.class(c)).filter(|c| c.kind == "preferred").map(|c| format!("{} issued", c.name)),
                "issue_safe" => r.stakeholder_id.map(|h| format!("{} SAFE", self.holder_name(h))),
                "convert" => r.stakeholder_id.map(|h| format!("{} SAFE converted", self.holder_name(h))),
                _ => None,
            };
            if let Some(l) = label {
                if !e.1.contains(&l) {
                    e.1.push(l);
                }
            }
        }
        let mut cum = 0;
        let events: Vec<dto::TimelineEvent> = by_date
            .into_iter()
            .map(|(date, (count, labels))| {
                cum += count;
                dto::TimelineEvent { date, count, cumulative_count: cum, major_labels: labels }
            })
            .collect();
        dto::Timeline { first_tx_date: events.first().map(|e| e.date), events }
    }

    /// Money invested per holder (preferred purchases at a price and SAFE principal).
    pub fn invested(&self) -> HashMap<Uuid, Q> {
        let mut m: HashMap<Uuid, Q> = HashMap::new();
        for r in self.active() {
            match r.tx_type.as_str() {
                "issue_shares" => {
                    let pref = r.share_class_id.and_then(|c| self.class(c)).map(|c| c.kind == "preferred").unwrap_or(false);
                    if let (true, Some(h), Some(qty), Some(p)) = (pref, r.stakeholder_id, i(&r.payload, "quantity"), q(&r.payload, "pricePerShare")) {
                        *m.entry(h).or_default() += tranche_engine::num::q(qty) * p;
                    }
                }
                "issue_safe" => {
                    if let (Some(h), Some(p)) = (r.stakeholder_id, q(&r.payload, "principal")) {
                        *m.entry(h).or_default() += p;
                    }
                }
                _ => {}
            }
        }
        m
    }
}

/// A replay failure on data already in the ledger is an internal inconsistency.
pub fn replay_internal(e: ReplayError) -> ApiError {
    tracing::error!(seq = e.seq, code = e.code, "ledger replay failed on stored data");
    ApiError::internal()
}

pub fn today() -> NaiveDate {
    Utc::now().date_naive()
}
