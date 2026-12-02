//! Creator CRM reads (creator_metrics view) and profile edits.

use chrono::{DateTime, Utc};
use sqlx::PgConnection;

#[derive(Debug, Clone)]
pub struct CreatorRowDb {
    pub id: i64,
    pub handle: String,
    pub display_name: String,
    pub tier: String,
    pub stage: String,
    pub followers: i64,
    pub avg_views: i64,
    pub categories: Vec<String>,
    pub tags: Vec<String>,
    pub notes: String,
    pub last_activity_at: Option<DateTime<Utc>>,
    pub posting_rate_bps: Option<i32>,
    pub gmv_30d_cents: i64,
    pub sample_cogs_cents: i64,
    pub shipping_cents: i64,
    pub commission_cents: i64,
    pub cost_cents: i64,
    pub attributed_gmv_cents: i64,
    pub open_samples: i64,
    pub roi_bps: Option<i32>,
}

#[derive(Debug, Clone, Default)]
pub struct CreatorFilter {
    pub tiers: Vec<String>,
    pub stages: Vec<String>,
    pub categories: Vec<String>,
    pub roi_min_bps: Option<i32>,
    pub roi_max_bps: Option<i32>,
    pub q_pattern: Option<String>,
    pub id: Option<i64>,
}

/// All creators matching the filter (sorting and paging happen in the handler).
pub async fn list(conn: &mut PgConnection, f: &CreatorFilter) -> sqlx::Result<Vec<CreatorRowDb>> {
    sqlx::query_as!(
        CreatorRowDb,
        r#"SELECT c.id, c.handle, c.display_name, c.tier AS "tier!", c.stage, c.followers, c.avg_views, c.categories,
                  c.tags, c.notes, c.last_activity_at, m.posting_rate_bps, m.gmv_30d_cents AS "gmv_30d_cents!",
                  m.sample_cogs_cents AS "sample_cogs_cents!", m.shipping_cents AS "shipping_cents!",
                  m.commission_cents AS "commission_cents!", m.cost_cents AS "cost_cents!",
                  m.attributed_gmv_cents AS "attributed_gmv_cents!", m.open_samples AS "open_samples!", m.roi_bps
           FROM creators c JOIN creator_metrics m ON m.creator_id = c.id
           WHERE (cardinality($1::text[]) = 0 OR c.tier = ANY($1))
             AND (cardinality($2::text[]) = 0 OR c.stage = ANY($2))
             AND (cardinality($3::text[]) = 0 OR c.categories && $3)
             AND ($4::int4 IS NULL OR m.roi_bps >= $4)
             AND ($5::int4 IS NULL OR m.roi_bps <= $5)
             AND ($6::text IS NULL OR c.handle ILIKE $6 OR c.display_name ILIKE $6)
             AND ($7::int8 IS NULL OR c.id = $7)
           ORDER BY c.id"#,
        &f.tiers,
        &f.stages,
        &f.categories,
        f.roi_min_bps,
        f.roi_max_bps,
        f.q_pattern,
        f.id
    )
    .fetch_all(conn)
    .await
}

pub struct TimelineRow {
    pub stage: String,
    pub at: DateTime<Utc>,
    pub actor_label: String,
}

pub async fn timeline(conn: &mut PgConnection, id: i64) -> sqlx::Result<Vec<TimelineRow>> {
    sqlx::query_as!(
        TimelineRow,
        "SELECT stage, at, actor_label FROM creator_stage_events WHERE creator_id = $1 ORDER BY at, id",
        id
    )
    .fetch_all(conn)
    .await
}

pub struct CreatorRequestRow {
    pub id: i64,
    pub product_name: String,
    pub requested_at: DateTime<Utc>,
    pub status: String,
    pub attributed_gmv_cents: i64,
    pub shipped_at: Option<DateTime<Utc>>,
    pub cost_cents: i64,
}

pub async fn requests(conn: &mut PgConnection, id: i64) -> sqlx::Result<Vec<CreatorRequestRow>> {
    sqlx::query_as!(
        CreatorRequestRow,
        r#"SELECT r.id, p.name AS product_name, r.requested_at, r.status,
                  COALESCE((SELECT sum(o.gmv_cents) FROM orders o WHERE o.sample_request_id = r.id AND o.attributed), 0)::int8
                      AS "attributed_gmv_cents!",
                  r.shipped_at, r.cogs_cents + r.shipping_cents AS "cost_cents!"
           FROM sample_requests r JOIN products p ON p.id = r.product_id
           WHERE r.creator_id = $1 ORDER BY r.requested_at DESC, r.id DESC"#,
        id
    )
    .fetch_all(conn)
    .await
}

pub struct CreatorVideoRow {
    pub id: i64,
    pub product_name: String,
    pub posted_at: DateTime<Utc>,
    pub views: i64,
    pub orders: i64,
    pub gmv_cents: i64,
}

pub async fn videos(conn: &mut PgConnection, id: i64) -> sqlx::Result<Vec<CreatorVideoRow>> {
    sqlx::query_as!(
        CreatorVideoRow,
        r#"SELECT v.id, p.name AS product_name, v.posted_at, v.views,
                  (SELECT count(*) FROM orders o WHERE o.video_id = v.id) AS "orders!",
                  COALESCE((SELECT sum(o.gmv_cents) FROM orders o WHERE o.video_id = v.id), 0)::int8 AS "gmv_cents!"
           FROM videos v JOIN products p ON p.id = v.product_id
           WHERE v.creator_id = $1 ORDER BY v.posted_at DESC, v.id DESC"#,
        id
    )
    .fetch_all(conn)
    .await
}

pub struct AttributedOrder {
    pub ordered_at: DateTime<Utc>,
    pub gmv_cents: i64,
    pub commission_cents: i64,
}

pub async fn attributed_orders(conn: &mut PgConnection, id: i64) -> sqlx::Result<Vec<AttributedOrder>> {
    sqlx::query_as!(
        AttributedOrder,
        "SELECT ordered_at, gmv_cents, commission_cents FROM orders WHERE creator_id = $1 AND attributed ORDER BY ordered_at, id",
        id
    )
    .fetch_all(conn)
    .await
}

pub struct OrderRow {
    pub id: i64,
    pub ordered_at: DateTime<Utc>,
    pub video_id: i64,
    pub product_name: String,
    pub qty: i32,
    pub gmv_cents: i64,
    pub commission_cents: i64,
    pub attributed: bool,
}

pub async fn orders(
    conn: &mut PgConnection,
    id: i64,
    cursor: Option<(DateTime<Utc>, i64)>,
    limit: i64,
) -> sqlx::Result<Vec<OrderRow>> {
    let (ct, cid) = cursor.map_or((None, None), |(t, i)| (Some(t), Some(i)));
    sqlx::query_as!(
        OrderRow,
        "SELECT o.id, o.ordered_at, o.video_id, p.name AS product_name, o.qty, o.gmv_cents, o.commission_cents, o.attributed
         FROM orders o JOIN products p ON p.id = o.product_id
         WHERE o.creator_id = $1 AND ($2::timestamptz IS NULL OR (o.ordered_at, o.id) < ($2, $3::int8))
         ORDER BY o.ordered_at DESC, o.id DESC LIMIT $4",
        id,
        ct,
        cid,
        limit
    )
    .fetch_all(conn)
    .await
}

pub async fn exists(conn: &mut PgConnection, id: i64) -> sqlx::Result<bool> {
    sqlx::query_scalar!(r#"SELECT EXISTS (SELECT 1 FROM creators WHERE id = $1) AS "e!""#, id).fetch_one(conn).await
}

pub async fn lock_stage(conn: &mut PgConnection, id: i64) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar!("SELECT stage FROM creators WHERE id = $1 FOR UPDATE", id).fetch_optional(conn).await
}

pub async fn update_profile(conn: &mut PgConnection, id: i64, notes: Option<&str>, tags: Option<&[String]>) -> sqlx::Result<()> {
    sqlx::query!("UPDATE creators SET notes = COALESCE($2, notes), tags = COALESCE($3, tags) WHERE id = $1", id, notes, tags)
        .execute(conn)
        .await?;
    Ok(())
}

/// SQL mirror of the rounding rule (used by tests to assert Rust == SQL).
pub async fn sql_ratio_bps(conn: &mut PgConnection, num: i64, den: i64) -> sqlx::Result<Option<i32>> {
    sqlx::query_scalar!("SELECT ratio_bps($1, $2)", num, den).fetch_one(conn).await
}
