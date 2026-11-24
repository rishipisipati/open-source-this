//! Rack prices, best-buy candidates, and price snapshots of planned loads.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use sqlx::PgConnection;
use std::collections::BTreeMap;

use crate::domain::buy::{self, Candidate, PriceInfo};
use crate::domain::geo::{route_freight, LatLon};
use crate::domain::PlanSettings;
use crate::error::AppResult;
use crate::model::{BuyOption, PricePoint, PriceSeries, RackPrice, SupplierRef, TerminalRef};

#[derive(Debug, Clone)]
pub struct CandRow {
    pub contract_id: i64,
    pub terminal: TerminalRef,
    pub terminal_pos: LatLon,
    pub supplier: SupplierRef,
    pub allocation_gal: i32,
    pub used_gal: i64,
    pub price: Option<PriceInfo>,
}

/// Contracts valid on `day` for `product_id`, with the latest price at or before `day`
/// and gallons already on loads (excluding `exclude_load`).
pub async fn candidates(
    conn: &mut PgConnection,
    product_id: i64,
    day: NaiveDate,
    exclude_load: Option<i64>,
) -> AppResult<Vec<CandRow>> {
    let rows = sqlx::query!(
        r#"SELECT c.id, c.terminal_id, t.code, t.name AS terminal_name, t.city,
                  t.lat::float8 AS "lat!", t.lon::float8 AS "lon!",
                  c.supplier_id, su.name AS supplier_name, c.allocation_gal,
                  COALESCE((SELECT SUM(l.gallons) FROM loads l WHERE l.contract_id = c.id AND l.id <> $3), 0)::int8
                      AS "used!",
                  rp.id AS "price_id?", rp.price_micros AS "price_micros?", rp.price_date AS "price_date?"
           FROM contracts c
           JOIN terminals t ON t.id = c.terminal_id
           JOIN suppliers su ON su.id = c.supplier_id
           LEFT JOIN LATERAL (
               SELECT r.id, r.price_micros, r.price_date FROM rack_prices r
               WHERE r.terminal_id = c.terminal_id AND r.supplier_id = c.supplier_id
                 AND r.product_id = c.product_id AND r.price_date <= $2
               ORDER BY r.price_date DESC LIMIT 1) rp ON true
           WHERE c.product_id = $1 AND $2 BETWEEN c.period_start AND c.period_end
           ORDER BY t.code, su.name"#,
        product_id,
        day,
        exclude_load.unwrap_or(0)
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| CandRow {
            contract_id: r.id,
            terminal: TerminalRef { id: r.terminal_id, code: r.code, name: r.terminal_name, city: r.city },
            terminal_pos: LatLon { lat: r.lat, lon: r.lon },
            supplier: SupplierRef { id: r.supplier_id, name: r.supplier_name },
            allocation_gal: r.allocation_gal,
            used_gal: r.used,
            price: match (r.price_id, r.price_micros, r.price_date) {
                (Some(id), Some(micros), Some(d)) => Some(PriceInfo { id, micros, is_today: d == day }),
                _ => None,
            },
        })
        .collect())
}

/// Rank candidates for delivery to `stops` (first stop = destination site).
pub fn rank_for(cands: &[CandRow], stops: &[LatLon], tax: i64, gallons: i32, s: &PlanSettings) -> Vec<BuyOption> {
    let domain: Vec<Candidate> = cands
        .iter()
        .map(|c| {
            let (why, freight) = route_freight(c.terminal_pos, stops, s);
            Candidate {
                terminal: c.terminal.clone(),
                supplier: c.supplier.clone(),
                contract_id: c.contract_id,
                price: c.price,
                allocation_gal: c.allocation_gal,
                used_gal: c.used_gal,
                freight: why,
                freight_micros: freight,
            }
        })
        .collect();
    buy::rank(domain, tax, gallons)
}

/// Latest price at or before `day` for one source.
pub async fn price_for(
    conn: &mut PgConnection,
    terminal_id: i64,
    supplier_id: i64,
    product_id: i64,
    day: NaiveDate,
) -> AppResult<Option<PriceInfo>> {
    let r = sqlx::query!(
        "SELECT id, price_micros, price_date FROM rack_prices
         WHERE terminal_id = $1 AND supplier_id = $2 AND product_id = $3 AND price_date <= $4
         ORDER BY price_date DESC LIMIT 1",
        terminal_id,
        supplier_id,
        product_id,
        day
    )
    .fetch_optional(&mut *conn)
    .await?;
    Ok(r.map(|r| PriceInfo { id: r.id, micros: r.price_micros, is_today: r.price_date == day }))
}

pub async fn prices_on(conn: &mut PgConnection, day: NaiveDate, product_id: Option<i64>) -> AppResult<Vec<RackPrice>> {
    let rows = sqlx::query!(
        "SELECT id, price_date, terminal_id, supplier_id, product_id, price_micros, updated_at
         FROM rack_prices WHERE price_date = $1 AND ($2::int8 IS NULL OR product_id = $2)
         ORDER BY terminal_id, supplier_id, product_id",
        day,
        product_id
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| RackPrice {
            id: r.id,
            date: r.price_date,
            terminal_id: r.terminal_id,
            supplier_id: r.supplier_id,
            product_id: r.product_id,
            price_micros: r.price_micros,
            updated_at: r.updated_at,
        })
        .collect())
}

pub async fn history(
    conn: &mut PgConnection,
    product_id: i64,
    from: NaiveDate,
    to: NaiveDate,
) -> AppResult<Vec<PriceSeries>> {
    let rows = sqlx::query!(
        "SELECT terminal_id, supplier_id, price_date, price_micros FROM rack_prices
         WHERE product_id = $1 AND price_date BETWEEN $2 AND $3
         ORDER BY terminal_id, supplier_id, price_date",
        product_id,
        from,
        to
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut by: BTreeMap<(i64, i64), Vec<PricePoint>> = BTreeMap::new();
    for r in rows {
        by.entry((r.terminal_id, r.supplier_id))
            .or_default()
            .push(PricePoint { date: r.price_date, price_micros: r.price_micros });
    }
    Ok(by
        .into_iter()
        .map(|((terminal_id, supplier_id), points)| PriceSeries { terminal_id, supplier_id, points })
        .collect())
}

pub async fn update_price(conn: &mut PgConnection, id: i64, micros: i64) -> AppResult<Option<RackPrice>> {
    let r = sqlx::query!(
        "UPDATE rack_prices SET price_micros = $2, updated_at = now() WHERE id = $1
         RETURNING id, price_date, terminal_id, supplier_id, product_id, price_micros, updated_at",
        id,
        micros
    )
    .fetch_optional(&mut *conn)
    .await?;
    Ok(r.map(|r| RackPrice {
        id: r.id,
        date: r.price_date,
        terminal_id: r.terminal_id,
        supplier_id: r.supplier_id,
        product_id: r.product_id,
        price_micros: r.price_micros,
        updated_at: r.updated_at,
    }))
}

/// Re-price planned loads from the latest rack price at or before `day` (snapshots are
/// recomputed while planned and frozen from dispatch on). Bumps `version` of changed loads.
pub async fn reprice_planned(conn: &mut PgConnection, day: NaiveDate) -> AppResult<u64> {
    let r = sqlx::query!(
        r#"UPDATE loads l
           SET rack_micros = p.price,
               landed_micros = p.price + l.freight_micros + l.tax_micros,
               total_cents = round(p.price::numeric * l.gallons / 10000)::int8
                           + round(l.freight_micros::numeric * l.gallons / 10000)::int8
                           + round(l.tax_micros::numeric * l.gallons / 10000)::int8,
               version = l.version + 1,
               updated_at = now()
           FROM (
               SELECT l2.id,
                      (SELECT r.price_micros FROM rack_prices r
                       WHERE r.terminal_id = l2.terminal_id AND r.supplier_id = l2.supplier_id
                         AND r.product_id = l2.product_id AND r.price_date <= $1
                       ORDER BY r.price_date DESC LIMIT 1) AS price
               FROM loads l2 WHERE l2.status = 'planned') p
           WHERE p.id = l.id AND p.price IS NOT NULL AND l.rack_micros <> p.price"#,
        day
    )
    .execute(&mut *conn)
    .await?;
    Ok(r.rows_affected())
}

/// The sim day's date range for history (oldest first, inclusive).
pub fn history_range(now: DateTime<Utc>, days: i64) -> (NaiveDate, NaiveDate) {
    let to = now.date_naive();
    (to - Duration::days(days - 1), to)
}
