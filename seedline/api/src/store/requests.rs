//! sample_requests reads/writes for the inbox, decisions and replay.

use chrono::{DateTime, Utc};
use sqlx::PgConnection;

use crate::domain::rules::{Snapshot, Verdict};

#[derive(Debug, Clone)]
pub struct RequestRow {
    pub id: i64,
    pub requested_at: DateTime<Utc>,
    pub status: String,
    pub creator_id: i64,
    pub handle: String,
    pub display_name: String,
    pub tier: String,
    pub product_id: i64,
    pub sku: String,
    pub product_name: String,
    pub category: String,
    pub snapshot: Snapshot,
    pub cogs_cents: i64,
    pub shipping_cents: i64,
    pub verdict_trace: Option<Verdict>,
    pub decided_at: Option<DateTime<Utc>>,
    pub decided_by_rule_version: Option<i32>,
    pub decider_name: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct RequestFilter {
    pub status: Option<String>,
    pub tier: Option<String>,
    pub category: Option<String>,
    /// Already wrapped as an ILIKE pattern.
    pub q_pattern: Option<String>,
}

pub fn like_pattern(q: &str) -> String {
    let escaped = q.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
    format!("%{escaped}%")
}

/// Keyset page (newest first). `id` restricts to one row; `limit` None = no limit.
pub async fn list(
    conn: &mut PgConnection,
    f: &RequestFilter,
    cursor: Option<(DateTime<Utc>, i64)>,
    limit: Option<i64>,
    id: Option<i64>,
) -> sqlx::Result<Vec<RequestRow>> {
    let (ct, cid) = cursor.map_or((None, None), |(t, i)| (Some(t), Some(i)));
    let rows = sqlx::query!(
        r#"SELECT r.id, r.requested_at, r.status, r.creator_id, c.handle, c.display_name, c.tier AS "tier!",
                  r.product_id, p.sku, p.name AS product_name, p.category,
                  r.snap_followers, r.snap_avg_views, r.snap_gmv_30d_cents, r.snap_posting_rate_bps, r.snap_open_samples,
                  r.snap_category_match, r.snap_est_roi_bps, r.snap_product_price_cents, r.snap_product_stock,
                  r.cogs_cents, r.shipping_cents, r.verdict_trace, r.decided_at, r.decided_by_rule_version,
                  u.display_name AS "decider_name?"
           FROM sample_requests r
           JOIN creators c ON c.id = r.creator_id
           JOIN products p ON p.id = r.product_id
           LEFT JOIN users u ON u.id = r.decided_by_user_id
           WHERE ($1::text IS NULL OR r.status = $1)
             AND ($2::text IS NULL OR c.tier = $2)
             AND ($3::text IS NULL OR p.category = $3)
             AND ($4::text IS NULL OR c.handle ILIKE $4 OR c.display_name ILIKE $4 OR p.name ILIKE $4)
             AND ($5::timestamptz IS NULL OR (r.requested_at, r.id) < ($5, $6::int8))
             AND ($7::int8 IS NULL OR r.id = $7)
           ORDER BY r.requested_at DESC, r.id DESC
           LIMIT $8"#,
        f.status,
        f.tier,
        f.category,
        f.q_pattern,
        ct,
        cid,
        id,
        limit
    )
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| RequestRow {
            id: r.id,
            requested_at: r.requested_at,
            status: r.status,
            creator_id: r.creator_id,
            handle: r.handle,
            display_name: r.display_name,
            tier: r.tier,
            product_id: r.product_id,
            sku: r.sku,
            product_name: r.product_name,
            category: r.category,
            snapshot: Snapshot {
                followers: r.snap_followers,
                avg_views: r.snap_avg_views,
                gmv_30d_cents: r.snap_gmv_30d_cents,
                posting_rate_bps: r.snap_posting_rate_bps,
                open_samples: r.snap_open_samples,
                category_match: r.snap_category_match,
                est_roi_bps: r.snap_est_roi_bps,
                product_price_cents: r.snap_product_price_cents,
                product_stock: r.snap_product_stock,
            },
            cogs_cents: r.cogs_cents,
            shipping_cents: r.shipping_cents,
            verdict_trace: r.verdict_trace.and_then(|v| serde_json::from_value(v).ok()),
            decided_at: r.decided_at,
            decided_by_rule_version: r.decided_by_rule_version,
            decider_name: r.decider_name,
        })
        .collect())
}

pub async fn count(conn: &mut PgConnection, f: &RequestFilter) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!"
           FROM sample_requests r
           JOIN creators c ON c.id = r.creator_id
           JOIN products p ON p.id = r.product_id
           WHERE ($1::text IS NULL OR r.status = $1)
             AND ($2::text IS NULL OR c.tier = $2)
             AND ($3::text IS NULL OR p.category = $3)
             AND ($4::text IS NULL OR c.handle ILIKE $4 OR c.display_name ILIKE $4 OR p.name ILIKE $4)"#,
        f.status,
        f.tier,
        f.category,
        f.q_pattern
    )
    .fetch_one(conn)
    .await
}

pub async fn pending_count(conn: &mut PgConnection) -> sqlx::Result<i64> {
    sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM sample_requests WHERE status = 'pending'"#).fetch_one(conn).await
}

pub struct LockedRequest {
    pub status: String,
    pub product_id: i64,
    pub creator_id: i64,
    pub requested_at: DateTime<Utc>,
}

pub async fn lock(conn: &mut PgConnection, id: i64) -> sqlx::Result<Option<LockedRequest>> {
    sqlx::query_as!(
        LockedRequest,
        "SELECT status, product_id, creator_id, requested_at FROM sample_requests WHERE id = $1 FOR UPDATE",
        id
    )
    .fetch_optional(conn)
    .await
}

/// Reserve one unit of stock; false when none is left.
pub async fn take_stock(conn: &mut PgConnection, product_id: i64) -> sqlx::Result<bool> {
    let r = sqlx::query!("UPDATE products SET sample_stock = sample_stock - 1 WHERE id = $1 AND sample_stock > 0", product_id)
        .execute(conn)
        .await?;
    Ok(r.rows_affected() == 1)
}

pub async fn return_stock(conn: &mut PgConnection, product_id: i64) -> sqlx::Result<()> {
    sqlx::query!("UPDATE products SET sample_stock = sample_stock + 1 WHERE id = $1", product_id).execute(conn).await?;
    Ok(())
}

/// pending -> approved/rejected by a user. Returns false if the row was not pending.
pub async fn decide_by_user(
    conn: &mut PgConnection,
    id: i64,
    status: &str,
    user_id: i64,
    at: DateTime<Utc>,
    trace: &serde_json::Value,
) -> sqlx::Result<bool> {
    let r = sqlx::query!(
        "UPDATE sample_requests
         SET status = $2, decided_at = GREATEST($4, requested_at), decided_by_user_id = $3,
             decided_by_rule_version = NULL, verdict_trace = $5
         WHERE id = $1 AND status = 'pending'",
        id,
        status,
        user_id,
        at,
        trace
    )
    .execute(conn)
    .await?;
    Ok(r.rows_affected() == 1)
}

/// approved/rejected -> pending (Undo). Returns false if the row was not in `from`.
pub async fn revert(conn: &mut PgConnection, id: i64, from: &str) -> sqlx::Result<bool> {
    let r = sqlx::query!(
        "UPDATE sample_requests
         SET status = 'pending', decided_at = NULL, decided_by_user_id = NULL, decided_by_rule_version = NULL,
             verdict_trace = NULL
         WHERE id = $1 AND status = $2 AND status IN ('approved', 'rejected')",
        id,
        from
    )
    .execute(conn)
    .await?;
    Ok(r.rows_affected() == 1)
}

#[derive(Debug, Clone)]
pub struct ReplayDbRow {
    pub id: i64,
    pub requested_at: DateTime<Utc>,
    pub status: String,
    pub creator_id: i64,
    pub handle: String,
    pub display_name: String,
    pub tier: String,
    pub product_id: i64,
    pub sku: String,
    pub product_name: String,
    pub category: String,
    pub snapshot: Snapshot,
    pub sample_cost_cents: i64,
    pub commission_bps: i32,
    pub shipped_at: Option<DateTime<Utc>>,
    pub videos: i32,
    pub gmv_cents: i64,
    pub commission_cents: i64,
}

/// The replay window in one query: snapshots plus realized outcome per request.
pub async fn replay_window(conn: &mut PgConnection, from: DateTime<Utc>, to: DateTime<Utc>) -> sqlx::Result<Vec<ReplayDbRow>> {
    let rows = sqlx::query!(
        r#"SELECT r.id, r.requested_at, r.status, r.creator_id, c.handle, c.display_name, c.tier AS "tier!",
                  r.product_id, p.sku, p.name AS product_name, p.category, p.commission_bps,
                  r.snap_followers, r.snap_avg_views, r.snap_gmv_30d_cents, r.snap_posting_rate_bps, r.snap_open_samples,
                  r.snap_category_match, r.snap_est_roi_bps, r.snap_product_price_cents, r.snap_product_stock,
                  r.cogs_cents + r.shipping_cents AS "cost!", r.shipped_at,
                  COALESCE(v.n, 0)::int4 AS "videos!", COALESCE(o.gmv, 0)::int8 AS "gmv!", COALESCE(o.comm, 0)::int8 AS "comm!"
           FROM sample_requests r
           JOIN creators c ON c.id = r.creator_id
           JOIN products p ON p.id = r.product_id
           LEFT JOIN LATERAL (SELECT count(*) AS n FROM videos v WHERE v.sample_request_id = r.id) v ON true
           LEFT JOIN LATERAL (
               SELECT sum(o.gmv_cents) AS gmv, sum(o.commission_cents) AS comm
               FROM orders o WHERE o.sample_request_id = r.id AND o.attributed
           ) o ON true
           WHERE r.requested_at >= $1 AND r.requested_at < $2
           ORDER BY r.requested_at, r.id"#,
        from,
        to
    )
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| ReplayDbRow {
            id: r.id,
            requested_at: r.requested_at,
            status: r.status,
            creator_id: r.creator_id,
            handle: r.handle,
            display_name: r.display_name,
            tier: r.tier,
            product_id: r.product_id,
            sku: r.sku,
            product_name: r.product_name,
            category: r.category,
            snapshot: Snapshot {
                followers: r.snap_followers,
                avg_views: r.snap_avg_views,
                gmv_30d_cents: r.snap_gmv_30d_cents,
                posting_rate_bps: r.snap_posting_rate_bps,
                open_samples: r.snap_open_samples,
                category_match: r.snap_category_match,
                est_roi_bps: r.snap_est_roi_bps,
                product_price_cents: r.snap_product_price_cents,
                product_stock: r.snap_product_stock,
            },
            sample_cost_cents: r.cost,
            commission_bps: r.commission_bps,
            shipped_at: r.shipped_at,
            videos: r.videos,
            gmv_cents: r.gmv,
            commission_cents: r.comm,
        })
        .collect())
}
