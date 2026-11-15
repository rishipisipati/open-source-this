//! ADR R3 performance budget: projecting a 10,000-transaction ledger (stored JSON payloads →
//! engine replay → cap table) must take p95 < 30 ms in a release build.
//!
//! Ignored by default (timing is meaningless in a debug build or on a busy CI box). Run:
//!
//! ```sh
//! cargo test --release -p tranche --test perf -- --ignored --nocapture
//! ```
//!
//! No database is needed: the ledger is built in memory and projected through the same
//! `Ledger::project` the API uses on every read.

use std::time::{Duration, Instant};

use chrono::{NaiveDate, Utc};
use serde_json::{json, Value};
use tranche_server::db::{ClassRow, CompanyRow, HolderRow, Ledger, TxRow};
use uuid::Uuid;

const TX_COUNT: usize = 10_000;
const HOLDERS: usize = 500;
const ITERATIONS: usize = 200;
const P95_BUDGET: Duration = Duration::from_millis(30);

fn day(base: &str, offset: usize) -> NaiveDate {
    NaiveDate::parse_from_str(base, "%Y-%m-%d").unwrap() + chrono::Duration::days(offset as i64)
}

fn class(id: Uuid, name: &str, kind: &str, underlying: Option<Uuid>, authorized: Option<i64>) -> ClassRow {
    let pref = kind == "preferred";
    ClassRow {
        id,
        name: name.into(),
        kind: kind.into(),
        underlying_class_id: underlying,
        authorized,
        original_issue_price: pref.then(|| "1.000000".into()),
        seniority: pref.then_some(1),
        liquidation_multiple: pref.then(|| "1".into()),
        participation: pref.then(|| "none".into()),
        participation_cap_multiple: None,
        conversion_ratio: pref.then(|| "1".into()),
        created_at: Utc::now(),
        updated_at: Utc::now(),
    }
}

/// A 10k-row ledger: pool authorisation, 3,000 issuances (common and preferred), 3,000 grants,
/// 2,000 exercises and 1,999 transfers across 500 stakeholders.
fn ledger() -> Ledger {
    let user = Uuid::now_v7();
    let common = Uuid::now_v7();
    let pref = Uuid::now_v7();
    let pool = Uuid::now_v7();
    let classes = vec![
        class(common, "Common", "common", None, Some(1_000_000_000)),
        class(pref, "Series A Preferred", "preferred", None, Some(100_000_000)),
        class(pool, "2020 Plan", "option_pool", Some(common), None),
    ];
    let holders: Vec<HolderRow> = (0..HOLDERS).map(|i| HolderRow { id: Uuid::now_v7(), name: format!("Holder {i:03}"), kind: if i % 5 == 0 { "investor" } else { "employee" }.into(), email: None, external_id: None }).collect();
    let h = |i: usize| holders[i % HOLDERS].id;
    let mut rows: Vec<TxRow> = Vec::with_capacity(TX_COUNT);
    let mut push = |date: NaiveDate, tx_type: &str, payload: Value, derived: Value, stakeholder: Option<Uuid>, class_id: Option<Uuid>, ref_tx: Option<Uuid>| -> Uuid {
        let id = Uuid::now_v7();
        rows.push(TxRow {
            id,
            seq: rows.len() as i64 + 1,
            effective_date: date,
            tx_type: tx_type.into(),
            payload,
            derived,
            stakeholder_id: stakeholder,
            counterparty_id: None,
            share_class_id: class_id,
            ref_tx_id: ref_tx,
            certificate_id: None,
            note: None,
            status: "active".into(),
            replaces_tx_id: None,
            replaced_by: None,
            void_reason: None,
            voided_at: None,
            voided_by: None,
            voided_by_name: None,
            import_id: None,
            created_at: Utc::now(),
            created_by: user,
            created_by_name: "perf".into(),
        });
        id
    };
    push(day("2020-01-01", 0), "authorize_pool", json!({"poolClassId": pool, "quantity": 2_000_000}), json!({}), None, Some(pool), None);
    for i in 0..3_000 {
        // One preferred round per holder (the first 500 issuances), the rest common.
        let (cls, price) = if i < HOLDERS { (pref, "1.000000") } else { (common, "0.000100") };
        push(day("2020-01-01", i / 3), "issue_shares", json!({"stakeholderId": h(i), "shareClassId": cls, "quantity": 1_000, "pricePerShare": price}), json!({"amount": "1.00"}), Some(h(i)), Some(cls), None);
    }
    let mut grants = Vec::with_capacity(3_000);
    for i in 0..3_000 {
        let date = day("2020-06-01", i / 10);
        let g = push(
            date,
            "grant_options",
            json!({"stakeholderId": h(i), "poolClassId": pool, "quantity": 480, "strikePrice": "0.10", "effectiveDate": date.to_string(),
                   "vestingStartDate": date.to_string(), "vestingMonths": 48, "cliffMonths": 12, "vestingFrequency": "monthly"}),
            json!({}),
            Some(h(i)),
            Some(pool),
            None,
        );
        grants.push((g, h(i)));
    }
    for (i, (g, holder)) in grants.iter().take(2_000).enumerate() {
        push(day("2025-01-01", i / 20), "exercise", json!({"grantId": g, "quantity": 100}), json!({"amount": "10.00"}), Some(*holder), Some(common), Some(*g));
    }
    for i in 0..(TX_COUNT - 1 - 3_000 - 3_000 - 2_000) {
        let (from, to) = (h(i), h(i + 1));
        push(day("2024-01-01", i / 10), "transfer", json!({"fromStakeholderId": from, "toStakeholderId": to, "shareClassId": common, "quantity": 10}), json!({}), Some(from), Some(common), None);
    }
    rows.sort_by_key(|r| (r.effective_date, r.seq));
    let company = CompanyRow {
        id: Uuid::now_v7(),
        name: "Perf Co".into(),
        slug: "perf-co".into(),
        currency: "USD".into(),
        incorporation_date: Some(day("2019-12-01", 0)),
        ledger_version: TX_COUNT as i64,
        data_version: TX_COUNT as i64,
        next_seq: TX_COUNT as i64 + 1,
        created_at: Utc::now(),
        updated_at: Utc::now(),
    };
    let defs = classes.iter().map(ClassRow::def).collect();
    Ledger { company, classes, defs, holders, rows }
}

#[test]
#[ignore = "performance budget; run with --release -- --ignored"]
fn projection_of_10k_transactions_p95_under_30ms() {
    let l = ledger();
    assert_eq!(l.rows.len(), TX_COUNT);
    let as_of = day("2026-06-30", 0);
    // Sanity: the ledger replays cleanly and every row is projected.
    assert_eq!(l.engine_txs().len(), TX_COUNT, "every payload converts to an engine operation");
    if let Err(e) = tranche_engine::ledger::replay(&l.defs, &l.engine_txs(), Some(as_of)) {
        panic!("the synthetic ledger must replay cleanly: {e:?}");
    }
    let (_, ct) = l.project(as_of).expect("the synthetic ledger replays without invariant errors");
    assert!(ct.fd > 0);
    for _ in 0..10 {
        l.project(as_of).expect("warm-up");
    }
    let mut times: Vec<Duration> = (0..ITERATIONS)
        .map(|_| {
            let t = Instant::now();
            let r = l.project(as_of);
            let e = t.elapsed();
            assert!(r.is_ok());
            e
        })
        .collect();
    times.sort();
    let pct = |p: f64| times[((times.len() as f64 * p).ceil() as usize).saturating_sub(1).min(times.len() - 1)];
    let (p50, p95, max) = (pct(0.50), pct(0.95), times[times.len() - 1]);
    println!("projection of {TX_COUNT} transactions over {ITERATIONS} runs: p50 {p50:.2?}, p95 {p95:.2?}, max {max:.2?} (budget p95 < {P95_BUDGET:?})");
    if cfg!(debug_assertions) {
        println!("debug build: budget not enforced; run with --release");
    } else {
        assert!(p95 < P95_BUDGET, "projection p95 {p95:?} exceeds the ADR R3 budget of {P95_BUDGET:?}");
    }
}
