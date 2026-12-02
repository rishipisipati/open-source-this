//! Simulator state and the bulk reads/writes used by one advance tick.

use chrono::{DateTime, Utc};
use sqlx::PgConnection;

use crate::domain::stage::Stage;

#[derive(Debug, Clone)]
pub struct SimState {
    pub seed: i64,
    pub epoch: DateTime<Utc>,
    pub current_day: i32,
    pub shop_name: String,
}

pub async fn state(conn: &mut PgConnection) -> sqlx::Result<Option<SimState>> {
    sqlx::query_as!(SimState, "SELECT seed, epoch, current_day, shop_name FROM sim_state WHERE id = 1").fetch_optional(conn).await
}

/// Row lock for the duration of the tick; a concurrent advance gets 55P03 (mapped to 409).
pub async fn lock_state(conn: &mut PgConnection) -> sqlx::Result<Option<SimState>> {
    sqlx::query_as!(SimState, "SELECT seed, epoch, current_day, shop_name FROM sim_state WHERE id = 1 FOR UPDATE NOWAIT")
        .fetch_optional(conn)
        .await
}

pub async fn insert_state(conn: &mut PgConnection, seed: i64, epoch: DateTime<Utc>, shop_name: &str) -> sqlx::Result<()> {
    sqlx::query!(
        "INSERT INTO sim_state (id, seed, epoch, current_day, shop_name) VALUES (1, $1, $2, 0, $3)",
        seed,
        epoch,
        shop_name
    )
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn set_day(conn: &mut PgConnection, day: i32) -> sqlx::Result<()> {
    sqlx::query!("UPDATE sim_state SET current_day = $1, updated_at = now() WHERE id = 1", day).execute(conn).await?;
    Ok(())
}

pub struct CreatorFactRow {
    pub id: i64,
    pub handle: String,
    pub display_name: String,
    pub followers: i64,
    pub avg_views: i64,
    pub categories: Vec<String>,
    pub stage: Stage,
    pub ever_accepted: bool,
    pub has_pending: bool,
}

pub async fn creator_facts(conn: &mut PgConnection) -> sqlx::Result<Vec<CreatorFactRow>> {
    let rows = sqlx::query!(
        r#"SELECT c.id, c.handle, c.display_name, c.followers, c.avg_views, c.categories, c.stage,
                  EXISTS (SELECT 1 FROM creator_stage_events e WHERE e.creator_id = c.id AND e.stage = 'accepted') AS "ever_accepted!",
                  EXISTS (SELECT 1 FROM sample_requests r WHERE r.creator_id = c.id AND r.status = 'pending') AS "has_pending!"
           FROM creators c ORDER BY c.id"#
    )
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| CreatorFactRow {
            id: r.id,
            handle: r.handle,
            display_name: r.display_name,
            followers: r.followers,
            avg_views: r.avg_views,
            categories: r.categories,
            stage: Stage::parse(&r.stage).unwrap_or(Stage::Prospect),
            ever_accepted: r.ever_accepted,
            has_pending: r.has_pending,
        })
        .collect())
}

pub struct ProductFactRow {
    pub id: i64,
    pub name: String,
    pub category: String,
    pub price_cents: i64,
    pub cogs_cents: i64,
    pub shipping_cents: i64,
    pub commission_bps: i32,
    pub sample_stock: i32,
}

pub async fn product_facts(conn: &mut PgConnection) -> sqlx::Result<Vec<ProductFactRow>> {
    sqlx::query_as!(
        ProductFactRow,
        "SELECT id, name, category, price_cents, cogs_cents, shipping_cents, commission_bps, sample_stock FROM products ORDER BY id"
    )
    .fetch_all(conn)
    .await
}

// ---- invites -------------------------------------------------------------------------------

pub struct SentRow {
    pub id: i64,
    pub creator_id: i64,
    pub followers: i64,
    pub sent_at: DateTime<Utc>,
    pub campaign_name: String,
}

pub async fn sent_unresolved(conn: &mut PgConnection) -> sqlx::Result<Vec<SentRow>> {
    sqlx::query_as!(
        SentRow,
        r#"SELECT o.id, o.creator_id, c.followers, o.sent_at AS "sent_at!", k.name AS campaign_name
           FROM outbox_messages o JOIN creators c ON c.id = o.creator_id JOIN campaigns k ON k.id = o.campaign_id
           WHERE o.state = 'sent' ORDER BY o.id"#
    )
    .fetch_all(conn)
    .await
}

pub async fn resolve_invites(conn: &mut PgConnection, ids: &[i64], states: &[String], ats: &[DateTime<Utc>]) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE outbox_messages o SET state = t.state, resolved_at = t.at, updated_at = t.at
         FROM UNNEST($1::int8[], $2::text[], $3::timestamptz[]) AS t(id, state, at)
         WHERE o.id = t.id AND o.state = 'sent'",
        ids,
        states,
        ats
    )
    .execute(conn)
    .await?;
    Ok(())
}

pub struct RunningCampaign {
    pub id: i64,
    pub name: String,
    pub template: String,
    pub daily_cap: i32,
    pub product_name: String,
    pub commission_bps: i32,
}

pub async fn running_campaigns(conn: &mut PgConnection) -> sqlx::Result<Vec<RunningCampaign>> {
    sqlx::query_as!(
        RunningCampaign,
        "SELECT k.id, k.name, k.template, k.daily_cap, p.name AS product_name, p.commission_bps
         FROM campaigns k JOIN products p ON p.id = k.product_id WHERE k.status = 'running' ORDER BY k.id"
    )
    .fetch_all(conn)
    .await
}

pub struct QueuedRow {
    pub id: i64,
    pub creator_id: i64,
    pub handle: String,
    pub display_name: String,
}

pub async fn queued_for(conn: &mut PgConnection, campaign_id: i64, limit: i64) -> sqlx::Result<Vec<QueuedRow>> {
    sqlx::query_as!(
        QueuedRow,
        "SELECT o.id, o.creator_id, c.handle, c.display_name
         FROM outbox_messages o JOIN creators c ON c.id = o.creator_id
         WHERE o.campaign_id = $1 AND o.state = 'queued' ORDER BY o.id LIMIT $2",
        campaign_id,
        limit
    )
    .fetch_all(conn)
    .await
}

pub async fn mark_sent(conn: &mut PgConnection, ids: &[i64], bodies: &[String], ats: &[DateTime<Utc>]) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE outbox_messages o SET state = 'sent', body = t.body, sent_at = t.at, updated_at = t.at
         FROM UNNEST($1::int8[], $2::text[], $3::timestamptz[]) AS t(id, body, at)
         WHERE o.id = t.id AND o.state = 'queued'",
        ids,
        bodies,
        ats
    )
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn finish_campaigns(conn: &mut PgConnection, at: DateTime<Utc>) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE campaigns k SET status = 'done', updated_at = $1
         WHERE k.status = 'running'
           AND NOT EXISTS (SELECT 1 FROM outbox_messages o WHERE o.campaign_id = k.id AND o.state IN ('queued', 'sent'))",
        at
    )
    .execute(conn)
    .await?;
    Ok(())
}

// ---- shipping, videos, orders --------------------------------------------------------------

pub struct ApprovedRow {
    pub id: i64,
    pub creator_id: i64,
}

pub async fn approved_before(conn: &mut PgConnection, before: DateTime<Utc>) -> sqlx::Result<Vec<ApprovedRow>> {
    sqlx::query_as!(
        ApprovedRow,
        "SELECT id, creator_id FROM sample_requests WHERE status = 'approved' AND decided_at < $1 ORDER BY id",
        before
    )
    .fetch_all(conn)
    .await
}

pub async fn mark_shipped(conn: &mut PgConnection, ids: &[i64], ats: &[DateTime<Utc>]) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE sample_requests r SET status = 'shipped', shipped_at = t.at
         FROM UNNEST($1::int8[], $2::timestamptz[]) AS t(id, at)
         WHERE r.id = t.id AND r.status = 'approved'",
        ids,
        ats
    )
    .execute(conn)
    .await?;
    Ok(())
}

pub struct ShippedRow {
    pub id: i64,
    pub creator_id: i64,
    pub product_id: i64,
    pub shipped_at: DateTime<Utc>,
    pub followers: i64,
    pub avg_views: i64,
    pub videos: i64,
}

pub async fn shipped_between(conn: &mut PgConnection, from: DateTime<Utc>, to: DateTime<Utc>) -> sqlx::Result<Vec<ShippedRow>> {
    sqlx::query_as!(
        ShippedRow,
        r#"SELECT r.id, r.creator_id, r.product_id, r.shipped_at AS "shipped_at!", c.followers, c.avg_views,
                  (SELECT count(*) FROM videos v WHERE v.sample_request_id = r.id) AS "videos!"
           FROM sample_requests r JOIN creators c ON c.id = r.creator_id
           WHERE r.status = 'shipped' AND r.shipped_at >= $1 AND r.shipped_at < $2
           ORDER BY r.id"#,
        from,
        to
    )
    .fetch_all(conn)
    .await
}

pub async fn insert_videos(
    conn: &mut PgConnection,
    creator_ids: &[i64],
    product_ids: &[i64],
    request_ids: &[i64],
    posted_ats: &[DateTime<Utc>],
    views: &[i64],
) -> sqlx::Result<()> {
    sqlx::query!(
        "INSERT INTO videos (creator_id, product_id, sample_request_id, posted_at, views)
         SELECT * FROM UNNEST($1::int8[], $2::int8[], $3::int8[], $4::timestamptz[], $5::int8[])",
        creator_ids,
        product_ids,
        request_ids,
        posted_ats,
        views
    )
    .execute(conn)
    .await?;
    Ok(())
}

pub struct VideoRow {
    pub id: i64,
    pub creator_id: i64,
    pub product_id: i64,
    pub sample_request_id: Option<i64>,
    pub sample_shipped_at: Option<DateTime<Utc>>,
    pub posted_at: DateTime<Utc>,
    pub views: i64,
}

pub async fn videos_between(conn: &mut PgConnection, from: DateTime<Utc>, to: DateTime<Utc>) -> sqlx::Result<Vec<VideoRow>> {
    sqlx::query_as!(
        VideoRow,
        r#"SELECT v.id, v.creator_id, v.product_id, v.sample_request_id, r.shipped_at AS "sample_shipped_at?", v.posted_at, v.views
           FROM videos v LEFT JOIN sample_requests r ON r.id = v.sample_request_id
           WHERE v.posted_at >= $1 AND v.posted_at < $2 ORDER BY v.id"#,
        from,
        to
    )
    .fetch_all(conn)
    .await
}

pub struct OrderBatch {
    pub video_ids: Vec<i64>,
    pub creator_ids: Vec<i64>,
    pub product_ids: Vec<i64>,
    /// 0 = no sample
    pub request_ids: Vec<i64>,
    pub ordered_ats: Vec<DateTime<Utc>>,
    pub qtys: Vec<i32>,
    pub gmvs: Vec<i64>,
    pub commissions: Vec<i64>,
    pub attributed: Vec<bool>,
}

pub async fn insert_orders(conn: &mut PgConnection, b: &OrderBatch) -> sqlx::Result<()> {
    sqlx::query!(
        "INSERT INTO orders (video_id, creator_id, product_id, sample_request_id, ordered_at, qty, gmv_cents, commission_cents, attributed)
         SELECT t.v, t.c, t.p, NULLIF(t.r, 0), t.at, t.q, t.g, t.cm, t.a
         FROM UNNEST($1::int8[], $2::int8[], $3::int8[], $4::int8[], $5::timestamptz[], $6::int4[], $7::int8[], $8::int8[], $9::bool[])
              AS t(v, c, p, r, at, q, g, cm, a)",
        &b.video_ids,
        &b.creator_ids,
        &b.product_ids,
        &b.request_ids,
        &b.ordered_ats,
        &b.qtys,
        &b.gmvs,
        &b.commissions,
        &b.attributed
    )
    .execute(conn)
    .await?;
    Ok(())
}

// ---- requests --------------------------------------------------------------------------------

pub struct SnapshotMetrics {
    pub creator_id: i64,
    pub gmv_30d_cents: i64,
    pub closed: i64,
    pub closed_posted: i64,
    pub open_samples: i64,
    pub hist_gmv: i64,
    pub hist_n: i64,
}

/// Creator stats as of `sim_now` (same definitions as the creator_metrics view, computed only for
/// `creator_ids`), plus trailing-90-day attributed GMV per closed shipped sample.
pub async fn snapshot_metrics(
    conn: &mut PgConnection,
    creator_ids: &[i64],
    sim_now: DateTime<Utc>,
) -> sqlx::Result<Vec<SnapshotMetrics>> {
    sqlx::query_as!(
        SnapshotMetrics,
        r#"SELECT c.id AS "creator_id!",
                  COALESCE((SELECT sum(o.gmv_cents) FROM orders o
                            WHERE o.creator_id = c.id AND o.ordered_at >= $2::timestamptz - interval '30 days' AND o.ordered_at < $2), 0)::int8
                      AS "gmv_30d_cents!",
                  COALESCE(s.closed, 0) AS "closed!", COALESCE(s.closed_posted, 0) AS "closed_posted!",
                  COALESCE(s.open, 0) AS "open_samples!", COALESCE(s.hist_gmv, 0)::int8 AS "hist_gmv!",
                  COALESCE(s.hist_n, 0) AS "hist_n!"
           FROM creators c
           LEFT JOIN LATERAL (
               SELECT count(*) FILTER (WHERE r.status = 'shipped' AND (p.posted OR r.shipped_at < $2::timestamptz - interval '30 days')) AS closed,
                      count(*) FILTER (WHERE r.status = 'shipped' AND p.posted) AS closed_posted,
                      count(*) FILTER (WHERE r.status = 'approved'
                                       OR (r.status = 'shipped' AND r.shipped_at >= $2::timestamptz - interval '30 days' AND NOT p.posted)) AS open,
                      sum(p.gmv) FILTER (WHERE r.status = 'shipped' AND r.shipped_at >= $2::timestamptz - interval '90 days'
                                         AND (p.posted OR r.shipped_at < $2::timestamptz - interval '30 days')) AS hist_gmv,
                      count(*) FILTER (WHERE r.status = 'shipped' AND r.shipped_at >= $2::timestamptz - interval '90 days'
                                       AND (p.posted OR r.shipped_at < $2::timestamptz - interval '30 days')) AS hist_n
               FROM sample_requests r
               CROSS JOIN LATERAL (
                   SELECT EXISTS (SELECT 1 FROM videos v WHERE v.sample_request_id = r.id) AS posted,
                          COALESCE((SELECT sum(o.gmv_cents) FROM orders o WHERE o.sample_request_id = r.id AND o.attributed), 0) AS gmv
               ) p
               WHERE r.creator_id = c.id
           ) s ON true
           WHERE c.id = ANY($1)
           ORDER BY c.id"#,
        creator_ids,
        sim_now
    )
    .fetch_all(conn)
    .await
}

#[derive(Default)]
pub struct RequestBatch {
    pub creator_ids: Vec<i64>,
    pub product_ids: Vec<i64>,
    pub requested_ats: Vec<DateTime<Utc>>,
    pub statuses: Vec<String>,
    pub followers: Vec<i64>,
    pub avg_views: Vec<i64>,
    pub gmv_30d: Vec<i64>,
    /// -1 = null
    pub posting_rate: Vec<i32>,
    pub open_samples: Vec<i32>,
    pub category_match: Vec<bool>,
    /// -1 = null
    pub est_roi: Vec<i32>,
    pub price: Vec<i64>,
    pub stock: Vec<i32>,
    pub cogs: Vec<i64>,
    pub shipping: Vec<i64>,
    /// 0 = no live version
    pub arrival_version: Vec<i32>,
    /// "" = none
    pub arrival_action: Vec<String>,
    /// "" = null
    pub traces: Vec<String>,
}

pub async fn insert_requests(conn: &mut PgConnection, b: &RequestBatch) -> sqlx::Result<Vec<(i64, i64)>> {
    let rows = sqlx::query!(
        r#"INSERT INTO sample_requests (creator_id, product_id, requested_at, status,
               snap_followers, snap_avg_views, snap_gmv_30d_cents, snap_posting_rate_bps, snap_open_samples,
               snap_category_match, snap_est_roi_bps, snap_product_price_cents, snap_product_stock,
               cogs_cents, shipping_cents, arrival_rule_version, arrival_action,
               decided_at, decided_by_rule_version, verdict_trace)
           SELECT t.c, t.p, t.at, t.st, t.f, t.av, t.g, NULLIF(t.pr, -1), t.os, t.cm, NULLIF(t.er, -1), t.price, t.stock,
                  t.cogs, t.ship, NULLIF(t.ver, 0), NULLIF(t.act, ''),
                  CASE WHEN t.st = 'pending' THEN NULL ELSE t.at END,
                  CASE WHEN t.st = 'pending' THEN NULL ELSE NULLIF(t.ver, 0) END,
                  CASE WHEN t.st = 'pending' THEN NULL ELSE NULLIF(t.tr, '')::jsonb END
           FROM UNNEST($1::int8[], $2::int8[], $3::timestamptz[], $4::text[], $5::int8[], $6::int8[], $7::int8[], $8::int4[],
                       $9::int4[], $10::bool[], $11::int4[], $12::int8[], $13::int4[], $14::int8[], $15::int8[], $16::int4[],
                       $17::text[], $18::text[])
                AS t(c, p, at, st, f, av, g, pr, os, cm, er, price, stock, cogs, ship, ver, act, tr)
           RETURNING id, creator_id"#,
        &b.creator_ids,
        &b.product_ids,
        &b.requested_ats,
        &b.statuses,
        &b.followers,
        &b.avg_views,
        &b.gmv_30d,
        &b.posting_rate,
        &b.open_samples,
        &b.category_match,
        &b.est_roi,
        &b.price,
        &b.stock,
        &b.cogs,
        &b.shipping,
        &b.arrival_version,
        &b.arrival_action,
        &b.traces
    )
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().map(|r| (r.id, r.creator_id)).collect())
}

pub struct PendingRow {
    pub id: i64,
    pub creator_id: i64,
    pub product_id: i64,
    pub snap_followers: i64,
    pub snap_avg_views: i64,
    pub snap_gmv_30d_cents: i64,
    pub snap_posting_rate_bps: Option<i32>,
    pub snap_open_samples: i32,
    pub snap_category_match: bool,
    pub snap_est_roi_bps: Option<i32>,
    pub snap_product_price_cents: i64,
    pub snap_product_stock: i32,
}

pub async fn pending_before(conn: &mut PgConnection, before: DateTime<Utc>) -> sqlx::Result<Vec<PendingRow>> {
    sqlx::query_as!(
        PendingRow,
        "SELECT id, creator_id, product_id, snap_followers, snap_avg_views, snap_gmv_30d_cents, snap_posting_rate_bps,
                snap_open_samples, snap_category_match, snap_est_roi_bps, snap_product_price_cents, snap_product_stock
         FROM sample_requests WHERE status = 'pending' AND requested_at < $1 ORDER BY id",
        before
    )
    .fetch_all(conn)
    .await
}

pub async fn decide_bulk_by_user(
    conn: &mut PgConnection,
    ids: &[i64],
    statuses: &[String],
    traces: &[String],
    user_id: i64,
    at: DateTime<Utc>,
) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE sample_requests r SET status = t.st, decided_at = GREATEST($4, r.requested_at), decided_by_user_id = $3,
                decided_by_rule_version = NULL, verdict_trace = t.tr::jsonb
         FROM UNNEST($1::int8[], $2::text[], $5::text[]) AS t(id, st, tr)
         WHERE r.id = t.id AND r.status = 'pending'",
        ids,
        statuses,
        user_id,
        at,
        traces
    )
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn adjust_stock(conn: &mut PgConnection, product_ids: &[i64], deltas: &[i32]) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE products p SET sample_stock = p.sample_stock + t.d
         FROM UNNEST($1::int8[], $2::int4[]) AS t(id, d) WHERE p.id = t.id",
        product_ids,
        deltas
    )
    .execute(conn)
    .await?;
    Ok(())
}

// ---- stages ----------------------------------------------------------------------------------

#[derive(Default)]
pub struct StageBatch {
    pub creator_ids: Vec<i64>,
    pub stages: Vec<String>,
    pub ats: Vec<DateTime<Utc>>,
    /// 0 = no user
    pub user_ids: Vec<i64>,
    pub labels: Vec<String>,
}

impl StageBatch {
    pub fn push(&mut self, creator_id: i64, stage: Stage, at: DateTime<Utc>, user_id: Option<i64>, label: &str) {
        self.creator_ids.push(creator_id);
        self.stages.push(stage.as_str().to_string());
        self.ats.push(at);
        self.user_ids.push(user_id.unwrap_or(0));
        self.labels.push(label.to_string());
    }
}

/// Appends stage events and sets each creator's stage to its latest event; bumps last_activity_at.
pub async fn apply_stage_events(conn: &mut PgConnection, b: &StageBatch) -> sqlx::Result<()> {
    if b.creator_ids.is_empty() {
        return Ok(());
    }
    sqlx::query!(
        "INSERT INTO creator_stage_events (creator_id, stage, at, actor_user_id, actor_label)
         SELECT t.c, t.s, t.at, NULLIF(t.u, 0), t.l
         FROM UNNEST($1::int8[], $2::text[], $3::timestamptz[], $4::int8[], $5::text[]) AS t(c, s, at, u, l)",
        &b.creator_ids,
        &b.stages,
        &b.ats,
        &b.user_ids,
        &b.labels
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "UPDATE creators c SET stage = t.s
         FROM (SELECT DISTINCT ON (x.c) x.c, x.s FROM UNNEST($1::int8[], $2::text[]) WITH ORDINALITY AS x(c, s, n)
               ORDER BY x.c, x.n DESC) AS t
         WHERE c.id = t.c",
        &b.creator_ids,
        &b.stages
    )
    .execute(&mut *conn)
    .await?;
    touch_activity(conn, &b.creator_ids, &b.ats).await
}

pub async fn touch_activity(conn: &mut PgConnection, creator_ids: &[i64], ats: &[DateTime<Utc>]) -> sqlx::Result<()> {
    if creator_ids.is_empty() {
        return Ok(());
    }
    sqlx::query!(
        "UPDATE creators c SET last_activity_at = GREATEST(c.last_activity_at, t.at)
         FROM (SELECT x.c, max(x.at) AS at FROM UNNEST($1::int8[], $2::timestamptz[]) AS x(c, at) GROUP BY x.c) AS t
         WHERE c.id = t.c",
        creator_ids,
        ats
    )
    .execute(conn)
    .await?;
    Ok(())
}
