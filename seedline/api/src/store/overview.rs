//! Aggregates for the Overview screen and the product catalog.

use chrono::{DateTime, Utc};
use sqlx::PgConnection;

pub struct DayOrders {
    pub day: i32,
    pub gmv: i64,
    pub attributed_gmv: i64,
    pub attributed_commission: i64,
}

pub async fn orders_by_day(
    conn: &mut PgConnection,
    epoch: DateTime<Utc>,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> sqlx::Result<Vec<DayOrders>> {
    sqlx::query_as!(
        DayOrders,
        r#"SELECT floor(extract(epoch FROM (o.ordered_at - $1)) / 86400)::int4 AS "day!",
                  sum(o.gmv_cents)::int8 AS "gmv!",
                  COALESCE(sum(o.gmv_cents) FILTER (WHERE o.attributed), 0)::int8 AS "attributed_gmv!",
                  COALESCE(sum(o.commission_cents) FILTER (WHERE o.attributed), 0)::int8 AS "attributed_commission!"
           FROM orders o WHERE o.ordered_at >= $2 AND o.ordered_at < $3
           GROUP BY 1 ORDER BY 1"#,
        epoch,
        from,
        to
    )
    .fetch_all(conn)
    .await
}

pub struct ShipDay {
    pub ship_day: i32,
    pub first_video_day: Option<i32>,
    pub cost: i64,
}

pub async fn ships_since(conn: &mut PgConnection, epoch: DateTime<Utc>, from: DateTime<Utc>) -> sqlx::Result<Vec<ShipDay>> {
    sqlx::query_as!(
        ShipDay,
        r#"SELECT floor(extract(epoch FROM (r.shipped_at - $1)) / 86400)::int4 AS "ship_day!",
                  (SELECT floor(extract(epoch FROM (min(v.posted_at) - $1)) / 86400)::int4 FROM videos v WHERE v.sample_request_id = r.id)
                      AS first_video_day,
                  r.cogs_cents + r.shipping_cents AS "cost!"
           FROM sample_requests r WHERE r.status = 'shipped' AND r.shipped_at >= $2"#,
        epoch,
        from
    )
    .fetch_all(conn)
    .await
}

pub struct StageCount {
    pub stage: String,
    pub n: i64,
}

pub async fn funnel_counts(conn: &mut PgConnection) -> sqlx::Result<Vec<StageCount>> {
    sqlx::query_as!(StageCount, r#"SELECT stage, count(DISTINCT creator_id) AS "n!" FROM creator_stage_events GROUP BY stage"#)
        .fetch_all(conn)
        .await
}

pub struct RoiRow {
    pub id: i64,
    pub handle: String,
    pub display_name: String,
    pub tier: String,
    pub cost_cents: i64,
    pub attributed_gmv_cents: i64,
    pub roi_bps: Option<i32>,
}

/// Creators with cost > 0 ranked by ROI (`best` = descending), 5 rows.
pub async fn roi_ranked(conn: &mut PgConnection, best: bool) -> sqlx::Result<Vec<RoiRow>> {
    sqlx::query_as!(
        RoiRow,
        r#"SELECT c.id, c.handle, c.display_name, c.tier AS "tier!", m.cost_cents AS "cost_cents!",
                  m.attributed_gmv_cents AS "attributed_gmv_cents!", m.roi_bps
           FROM creators c JOIN creator_metrics m ON m.creator_id = c.id
           WHERE m.cost_cents > 0
           ORDER BY CASE WHEN $1 THEN m.roi_bps END DESC, CASE WHEN $1 THEN NULL ELSE m.roi_bps END ASC,
                    m.cost_cents DESC, c.id
           LIMIT 5"#,
        best
    )
    .fetch_all(conn)
    .await
}

pub struct ProductRow {
    pub id: i64,
    pub sku: String,
    pub name: String,
    pub category: String,
    pub price_cents: i64,
    pub cogs_cents: i64,
    pub shipping_cents: i64,
    pub commission_bps: i32,
    pub sample_stock: i32,
}

pub async fn products(conn: &mut PgConnection, id: Option<i64>) -> sqlx::Result<Vec<ProductRow>> {
    sqlx::query_as!(
        ProductRow,
        "SELECT id, sku, name, category, price_cents, cogs_cents, shipping_cents, commission_bps, sample_stock
         FROM products WHERE ($1::int8 IS NULL OR id = $1) ORDER BY category, name, id",
        id
    )
    .fetch_all(conn)
    .await
}

/// Seed: bulk insert the catalog.
#[allow(clippy::too_many_arguments)]
pub async fn insert_products(
    conn: &mut PgConnection,
    skus: &[String],
    names: &[String],
    categories: &[String],
    prices: &[i64],
    cogs: &[i64],
    shipping: &[i64],
    commission: &[i32],
    stock: &[i32],
) -> sqlx::Result<()> {
    sqlx::query!(
        "INSERT INTO products (sku, name, category, price_cents, cogs_cents, shipping_cents, commission_bps, sample_stock)
         SELECT * FROM UNNEST($1::text[], $2::text[], $3::text[], $4::int8[], $5::int8[], $6::int8[], $7::int4[], $8::int4[])",
        skus,
        names,
        categories,
        prices,
        cogs,
        shipping,
        commission,
        stock
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Seed: bulk insert creators (categories comma-joined) and return ids in insert order.
pub async fn insert_creators(
    conn: &mut PgConnection,
    handles: &[String],
    names: &[String],
    followers: &[i64],
    avg_views: &[i64],
    categories: &[String],
) -> sqlx::Result<Vec<i64>> {
    sqlx::query_scalar!(
        "INSERT INTO creators (handle, display_name, followers, avg_views, categories, stage)
         SELECT t.h, t.n, t.f, t.v, string_to_array(t.c, ','), 'prospect'
         FROM UNNEST($1::text[], $2::text[], $3::int8[], $4::int8[], $5::text[]) WITH ORDINALITY AS t(h, n, f, v, c, ord)
         ORDER BY t.ord
         RETURNING id",
        handles,
        names,
        followers,
        avg_views,
        categories
    )
    .fetch_all(conn)
    .await
}

pub async fn is_empty(conn: &mut PgConnection) -> sqlx::Result<bool> {
    sqlx::query_scalar!(r#"SELECT NOT EXISTS (SELECT 1 FROM products) AND NOT EXISTS (SELECT 1 FROM sim_state) AS "e!""#)
        .fetch_one(conn)
        .await
}
