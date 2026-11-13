//! Demo data: the fictional "Northwind Robotics" (Series Seed, converted seed SAFE, outstanding
//! post-money SAFE, 12 employees with grants) and the pre-seed "Larkspur Bio". Every row goes
//! through the same validated write path as the API.

use serde_json::{json, Value};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::check::{check, Ctx};
use crate::classes::{insert_class, Terms};
use crate::companies::{insert_company, NewCompany};
use crate::db::{self, today, Ledger};
use crate::error::{ApiError, ApiResult};
use crate::ledger::insert_draft;
use crate::modeling::{compute, insert_scenario, inputs_from_dto, result_dto};
use crate::stakeholders::insert as insert_holder;

pub const NORTHWIND: &str = "Northwind Robotics";
pub const LARKSPUR: &str = "Larkspur Bio";

async fn add(conn: &mut PgConnection, cid: Uuid, user: Uuid, input: Value) -> ApiResult<Uuid> {
    let company = db::lock_company(conn, cid).await?;
    let l = Ledger::load(conn, company.clone()).await?;
    let c = check(&Ctx::from_ledger(&l, &[], today()), &input, "", Uuid::now_v7(), company.next_seq);
    if c.has_errors() || !c.invariant.is_empty() {
        tracing::error!(?input, errors = ?c.errors, invariant = ?c.invariant, "demo seed row rejected");
        return Err(ApiError::internal());
    }
    let d = c.draft.ok_or_else(ApiError::internal)?;
    insert_draft(conn, cid, &d, user, None, None).await?;
    db::bump(conn, cid, true, 1).await?;
    Ok(d.tx.id)
}

#[allow(clippy::too_many_arguments)]
fn grant(date: &str, holder: Uuid, pool: Uuid, qty: i64, strike: &str, months: i64, cliff: i64, opt: &str, note: &str) -> Value {
    json!({
        "type": "grant_options", "effectiveDate": date, "stakeholderId": holder, "poolClassId": pool, "quantity": qty,
        "optionType": opt, "strikePrice": strike, "vestingStartDate": date, "vestingMonths": months, "cliffMonths": cliff,
        "vestingFrequency": "monthly", "note": note
    })
}

fn issue(date: &str, holder: Uuid, class: Uuid, qty: i64, price: &str, cert: &str, note: &str) -> Value {
    json!({"type": "issue_shares", "effectiveDate": date, "stakeholderId": holder, "shareClassId": class, "quantity": qty, "pricePerShare": price, "certificateId": cert, "note": note})
}

fn first_class(l: &Ledger, kind: &str) -> ApiResult<Uuid> {
    l.classes.iter().find(|c| c.kind == kind).map(|c| c.id).ok_or_else(ApiError::internal)
}

async fn northwind(conn: &mut PgConnection, user: Uuid) -> ApiResult<Uuid> {
    let nc = NewCompany {
        name: NORTHWIND.into(),
        currency: "USD".into(),
        incorporation_date: chrono::NaiveDate::from_ymd_opt(2023, 1, 17),
        common_authorized: Some(15_000_000),
        pool: Some(("2023 Equity Incentive Plan".into(), 0)),
    };
    let cid = insert_company(conn, &nc, user).await?;
    let l = Ledger::load_id(conn, cid).await?;
    let common = first_class(&l, "common")?;
    let pool = first_class(&l, "option_pool")?;

    let h = |name: &'static str, kind: &'static str, email: &'static str, ext: Option<&'static str>| (name, kind, email, ext);
    let people = [
        h("Maya Okafor", "founder", "maya@northwind.example", None),
        h("Daniel Reyes", "founder", "daniel@northwind.example", None),
        h("Priya Nair", "employee", "priya.nair@northwind.example", Some("EMP-0003")),
        h("Dr. Ines Carvalho", "advisor", "ines@carvalho-advisory.example", None),
        h("Tomás Alvarez", "employee", "tomas@northwind.example", Some("EMP-0004")),
        h("Grace Kim", "employee", "grace@northwind.example", Some("EMP-0005")),
        h("Samuel Okoye", "employee", "samuel@northwind.example", Some("EMP-0006")),
        h("Elena Petrova", "employee", "elena@northwind.example", Some("EMP-0007")),
        h("Hannah Fischer", "employee", "hannah@northwind.example", Some("EMP-0008")),
        h("Wei Chen", "employee", "wei@northwind.example", Some("EMP-0009")),
        h("Lucas Moreau", "employee", "lucas@northwind.example", Some("EMP-0010")),
        h("Aisha Bello", "employee", "aisha@northwind.example", Some("EMP-0011")),
        h("Jonas Berg", "employee", "jonas@northwind.example", Some("EMP-0012")),
        h("Sofia Rossi", "employee", "sofia@northwind.example", Some("EMP-0013")),
        h("Noah Williams", "employee", "noah@northwind.example", Some("EMP-0014")),
        h("Harbor Lane Ventures", "investor", "deals@harborlane.example", None),
        h("Kestrel Angels LLC", "investor", "ops@kestrelangels.example", None),
        h("Bluefin Capital", "investor", "platform@bluefin.example", None),
    ];
    let mut ids = std::collections::HashMap::new();
    for (name, kind, email, ext) in people {
        ids.insert(name, insert_holder(conn, cid, name, kind, Some(email), ext).await?);
    }
    let id = |n: &str| ids.get(n).copied().ok_or_else(ApiError::internal);

    add(conn, cid, user, issue("2023-02-01", id("Maya Okafor")?, common, 4_000_000, "0.0001", "CS-001", "Founder stock purchase")).await?;
    add(conn, cid, user, issue("2023-02-01", id("Daniel Reyes")?, common, 3_000_000, "0.0001", "CS-002", "Founder stock purchase")).await?;
    add(conn, cid, user, json!({"type": "authorize_pool", "effectiveDate": "2023-03-15", "poolClassId": pool, "quantity": 1_500_000, "documentRef": "Board consent 2023-03-10", "note": "2023 Equity Incentive Plan adopted"})).await?;
    let priya = add(conn, cid, user, grant("2023-04-01", id("Priya Nair")?, pool, 150_000, "0.12", 48, 12, "iso", "Founding engineer")).await?;
    add(conn, cid, user, grant("2023-05-01", id("Dr. Ines Carvalho")?, pool, 40_000, "0.12", 24, 0, "nso", "Scientific advisory board")).await?;
    add(conn, cid, user, grant("2023-06-01", id("Tomás Alvarez")?, pool, 120_000, "0.12", 48, 12, "iso", "Head of hardware")).await?;
    add(conn, cid, user, grant("2023-09-15", id("Grace Kim")?, pool, 90_000, "0.12", 48, 12, "iso", "Controls engineer")).await?;
    add(conn, cid, user, grant("2024-01-15", id("Samuel Okoye")?, pool, 80_000, "0.42", 48, 12, "iso", "Perception lead")).await?;
    let kestrel = add(conn, cid, user, json!({"type": "issue_safe", "effectiveDate": "2024-02-20", "stakeholderId": id("Kestrel Angels LLC")?, "principal": "500000.00", "valuationCap": "12000000.00", "discount": "0.2", "note": "Seed SAFE (post-money)"})).await?;
    add(conn, cid, user, grant("2024-03-01", id("Elena Petrova")?, pool, 48_000, "0.42", 48, 12, "iso", "Product designer")).await?;
    let hannah = add(conn, cid, user, grant("2024-06-03", id("Hannah Fischer")?, pool, 60_000, "0.42", 48, 12, "iso", "Embedded engineer")).await?;
    add(conn, cid, user, grant("2024-09-09", id("Wei Chen")?, pool, 50_000, "0.42", 48, 12, "iso", "Field robotics")).await?;
    add(conn, cid, user, grant("2025-01-06", id("Lucas Moreau")?, pool, 45_000, "0.42", 48, 12, "iso", "Operations")).await?;

    let seed_class = insert_class(
        conn,
        cid,
        "preferred",
        &Terms {
            name: Some("Series Seed Preferred".into()),
            authorized: Some(2_000_000),
            oip: Some("1.60".into()),
            seniority: Some(1),
            multiple: Some("1".into()),
            participation: Some("none".into()),
            cap: None,
            ratio: Some("1".into()),
        },
        None,
    )
    .await?;
    db::bump(conn, cid, true, 0).await?;
    add(conn, cid, user, json!({"type": "issue_shares", "effectiveDate": "2025-03-14", "stakeholderId": id("Harbor Lane Ventures")?, "shareClassId": seed_class, "quantity": 1_250_000, "pricePerShare": "1.60", "certificateId": "PS-001", "documentRef": "SS-CLOSING-2025", "note": "Series Seed lead"})).await?;
    add(conn, cid, user, json!({"type": "convert", "effectiveDate": "2025-03-14", "safeId": kestrel, "shareClassId": seed_class, "roundPricePerShare": "1.60", "companyCapitalization": 8_869_565, "documentRef": "SS-CLOSING-2025", "note": "Converted at Series Seed closing"})).await?;
    add(conn, cid, user, grant("2025-04-01", id("Aisha Bello")?, pool, 40_000, "0.65", 48, 12, "iso", "Supply chain")).await?;
    add(conn, cid, user, grant("2025-07-14", id("Jonas Berg")?, pool, 35_000, "0.65", 48, 12, "iso", "Firmware")).await?;
    add(conn, cid, user, grant("2025-10-01", id("Sofia Rossi")?, pool, 30_000, "0.65", 48, 12, "iso", "Customer success")).await?;
    add(conn, cid, user, json!({"type": "cancel", "effectiveDate": "2025-10-03", "target": "options", "grantId": hannah, "quantity": 40_000, "returnToPool": true, "reason": "termination", "note": "Unvested options forfeited on departure"})).await?;
    add(conn, cid, user, json!({"type": "exercise", "effectiveDate": "2025-11-03", "grantId": priya, "quantity": 20_000, "note": "Early liquidity exercise"})).await?;
    add(conn, cid, user, grant("2026-02-02", id("Noah Williams")?, pool, 25_000, "0.65", 48, 12, "iso", "Sales engineer")).await?;
    add(conn, cid, user, json!({"type": "issue_safe", "effectiveDate": "2026-06-02", "stakeholderId": id("Bluefin Capital")?, "principal": "1000000.00", "valuationCap": "20000000.00", "note": "Bridge SAFE (post-money)"})).await?;

    // A saved Series A scenario.
    let l = Ledger::load_id(conn, cid).await?;
    let as_of = today();
    let bluefin_safe = l.active().filter(|r| r.tx_type == "issue_safe" && r.stakeholder_id == ids.get("Bluefin Capital").copied()).map(|r| r.id).next();
    let inputs = crate::dto::RoundInputs {
        pre_money: "24000000.00".into(),
        investors: vec![crate::dto::RoundInvestorInput { row_id: "lead".into(), stakeholder_id: None, name: "Granite Peak Partners".into(), amount: "6000000.00".into() }],
        new_class: crate::dto::RoundNewClass {
            name: "Series A Preferred".into(),
            seniority_mode: "senior".into(),
            liquidation_multiple: "1".into(),
            participation: "none".into(),
            participation_cap_multiple: None,
            conversion_ratio: "1".into(),
        },
        pool: crate::dto::RoundPool { mode: "pre".into(), sizing: "target".into(), target_available: Some("0.10".into()), exact_shares: None, pool_class_id: Some(pool) },
        safes: bluefin_safe.map(|s| vec![crate::dto::RoundSafeInclude { safe_id: s, include: true }]).unwrap_or_default(),
    };
    let parsed = inputs_from_dto(&inputs).ok_or_else(ApiError::internal)?;
    let result = compute(&l, as_of, &parsed).ok().map(|r| result_dto(&r));
    insert_scenario(conn, &l, "Series A — lead $6M", as_of, &inputs, result.as_ref(), user).await?;
    Ok(cid)
}

async fn larkspur(conn: &mut PgConnection, user: Uuid) -> ApiResult<Uuid> {
    let nc = NewCompany {
        name: LARKSPUR.into(),
        currency: "USD".into(),
        incorporation_date: chrono::NaiveDate::from_ymd_opt(2025, 2, 10),
        common_authorized: Some(10_000_000),
        pool: Some(("2025 Stock Plan".into(), 1_000_000)),
    };
    let cid = insert_company(conn, &nc, user).await?;
    let l = Ledger::load_id(conn, cid).await?;
    let common = first_class(&l, "common")?;
    let pool = first_class(&l, "option_pool")?;
    let amara = insert_holder(conn, cid, "Dr. Amara Lindqvist", "founder", Some("amara@larkspur.example"), None).await?;
    let theo = insert_holder(conn, cid, "Theo Nakamura", "founder", Some("theo@larkspur.example"), None).await?;
    let rosa = insert_holder(conn, cid, "Rosa Delgado", "employee", Some("rosa@larkspur.example"), Some("LB-001")).await?;
    let kenji = insert_holder(conn, cid, "Kenji Watanabe", "employee", Some("kenji@larkspur.example"), Some("LB-002")).await?;
    let meadow = insert_holder(conn, cid, "Meadowlark Fund", "investor", Some("ir@meadowlark.example"), None).await?;
    let juniper = insert_holder(conn, cid, "Juniper Angels", "investor", None, None).await?;
    add(conn, cid, user, issue("2025-02-15", amara, common, 5_000_000, "0.00001", "LB-CS-1", "Founder stock purchase")).await?;
    add(conn, cid, user, issue("2025-02-15", theo, common, 3_500_000, "0.00001", "LB-CS-2", "Founder stock purchase")).await?;
    add(conn, cid, user, grant("2025-06-01", rosa, pool, 60_000, "0.05", 48, 12, "iso", "Research scientist")).await?;
    add(conn, cid, user, json!({"type": "issue_safe", "effectiveDate": "2025-08-20", "stakeholderId": meadow, "principal": "750000.00", "valuationCap": "8000000.00", "note": "Pre-seed SAFE"})).await?;
    add(conn, cid, user, grant("2025-09-15", kenji, pool, 40_000, "0.05", 48, 12, "iso", "Lab operations")).await?;
    add(conn, cid, user, json!({"type": "issue_safe", "effectiveDate": "2026-01-12", "stakeholderId": juniper, "principal": "250000.00", "valuationCap": "10000000.00", "discount": "0.15", "note": "Pre-seed extension"})).await?;
    Ok(cid)
}

/// Loads both demo companies (409 `demo_exists` when either name is taken).
pub async fn load_demo(conn: &mut PgConnection, user: Uuid) -> ApiResult<Vec<Uuid>> {
    let exists = sqlx::query_scalar!(r#"SELECT EXISTS (SELECT 1 FROM companies WHERE lower(name) IN (lower($1), lower($2))) AS "e!""#, NORTHWIND, LARKSPUR).fetch_one(&mut *conn).await?;
    if exists {
        return Err(ApiError::conflict("demo_exists", "The demo companies already exist. Delete them first to reload."));
    }
    let a = northwind(conn, user).await?;
    let b = larkspur(conn, user).await?;
    tracing::info!("demo companies loaded");
    Ok(vec![a, b])
}

/// `tranche seed` / `TRANCHE_SEED_DEMO`: loads the demo when the workspace has no companies.
pub async fn seed_if_empty(pool: &PgPool) -> Result<bool, String> {
    let any = sqlx::query_scalar!(r#"SELECT EXISTS (SELECT 1 FROM companies) AS "e!""#).fetch_one(pool).await.map_err(|e| e.to_string())?;
    if any {
        return Ok(false);
    }
    let admin = sqlx::query_scalar!("SELECT id FROM users WHERE role = 'admin' AND disabled_at IS NULL ORDER BY created_at LIMIT 1")
        .fetch_optional(pool)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("no admin user: set TRANCHE_ADMIN_USERNAME / TRANCHE_ADMIN_PASSWORD_HASH or run `tranche user add … --role admin` first")?;
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    load_demo(&mut tx, admin).await.map_err(|e| format!("seeding failed: {}", e.code))?;
    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(true)
}
