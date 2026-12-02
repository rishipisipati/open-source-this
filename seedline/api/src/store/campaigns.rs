//! campaigns + outbox_messages.

use chrono::{DateTime, Utc};
use sqlx::PgConnection;

#[derive(Debug, Clone)]
pub struct CampaignRow {
    pub id: i64,
    pub name: String,
    pub status: String,
    pub product_id: i64,
    pub audience: serde_json::Value,
    pub template: String,
    pub daily_cap: i32,
    pub created_at: DateTime<Utc>,
    pub launched_at: Option<DateTime<Utc>>,
    pub queued: i64,
    pub sent: i64,
    pub accepted: i64,
    pub declined: i64,
    pub sent_today: i64,
}

/// All campaigns (or one with `id`), newest first, with outbox counts. `day_start` bounds "today".
pub async fn list(conn: &mut PgConnection, id: Option<i64>, day_start: DateTime<Utc>) -> sqlx::Result<Vec<CampaignRow>> {
    sqlx::query_as!(
        CampaignRow,
        r#"SELECT k.id, k.name, k.status, k.product_id, k.audience, k.template, k.daily_cap, k.created_at, k.launched_at,
                  COALESCE(o.queued, 0) AS "queued!", COALESCE(o.sent, 0) AS "sent!", COALESCE(o.accepted, 0) AS "accepted!",
                  COALESCE(o.declined, 0) AS "declined!", COALESCE(o.sent_today, 0) AS "sent_today!"
           FROM campaigns k
           LEFT JOIN LATERAL (
               SELECT count(*) FILTER (WHERE m.state = 'queued') AS queued,
                      count(*) FILTER (WHERE m.state = 'sent') AS sent,
                      count(*) FILTER (WHERE m.state = 'accepted') AS accepted,
                      count(*) FILTER (WHERE m.state = 'declined') AS declined,
                      count(*) FILTER (WHERE m.sent_at >= $2) AS sent_today
               FROM outbox_messages m WHERE m.campaign_id = k.id
           ) o ON true
           WHERE ($1::int8 IS NULL OR k.id = $1)
           ORDER BY k.created_at DESC, k.id DESC"#,
        id,
        day_start
    )
    .fetch_all(conn)
    .await
}

pub struct CampaignWrite<'a> {
    pub name: &'a str,
    pub product_id: i64,
    pub audience: &'a serde_json::Value,
    pub template: &'a str,
    pub daily_cap: i32,
}

pub async fn insert(conn: &mut PgConnection, w: &CampaignWrite<'_>, user_id: i64, at: DateTime<Utc>) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        "INSERT INTO campaigns (name, status, product_id, audience, template, daily_cap, created_by_user_id, created_at, updated_at)
         VALUES ($1, 'draft', $2, $3, $4, $5, $6, $7, $7) RETURNING id",
        w.name,
        w.product_id,
        w.audience,
        w.template,
        w.daily_cap,
        user_id,
        at
    )
    .fetch_one(conn)
    .await
}

pub async fn update(conn: &mut PgConnection, id: i64, w: &CampaignWrite<'_>, at: DateTime<Utc>) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE campaigns SET name = $2, product_id = $3, audience = $4, template = $5, daily_cap = $6, updated_at = $7 WHERE id = $1",
        id,
        w.name,
        w.product_id,
        w.audience,
        w.template,
        w.daily_cap,
        at
    )
    .execute(conn)
    .await?;
    Ok(())
}

pub struct LockedCampaign {
    pub status: String,
    pub product_id: i64,
    pub audience: serde_json::Value,
    pub template: String,
    pub launched_at: Option<DateTime<Utc>>,
}

pub async fn lock(conn: &mut PgConnection, id: i64) -> sqlx::Result<Option<LockedCampaign>> {
    sqlx::query_as!(
        LockedCampaign,
        "SELECT status, product_id, audience, template, launched_at FROM campaigns WHERE id = $1 FOR UPDATE",
        id
    )
    .fetch_optional(conn)
    .await
}

pub async fn set_status(conn: &mut PgConnection, id: i64, status: &str, at: DateTime<Utc>, launch: bool) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE campaigns SET status = $2, updated_at = $3, launched_at = CASE WHEN $4 THEN $3 ELSE launched_at END WHERE id = $1",
        id,
        status,
        at,
        launch
    )
    .execute(conn)
    .await?;
    Ok(())
}

#[derive(Debug, Clone, Default)]
pub struct Audience {
    pub tiers: Vec<String>,
    pub stages: Vec<String>,
    pub categories: Vec<String>,
    pub roi_min_bps: Option<i32>,
    pub roi_max_bps: Option<i32>,
}

pub async fn audience_count(conn: &mut PgConnection, a: &Audience) -> sqlx::Result<i64> {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM creators c
           WHERE (cardinality($1::text[]) = 0 OR c.tier = ANY($1))
             AND (cardinality($2::text[]) = 0 OR c.stage = ANY($2))
             AND (cardinality($3::text[]) = 0 OR c.categories && $3)
             AND ($4::int4 IS NULL OR (SELECT m.roi_bps FROM creator_metrics m WHERE m.creator_id = c.id) >= $4)
             AND ($5::int4 IS NULL OR (SELECT m.roi_bps FROM creator_metrics m WHERE m.creator_id = c.id) <= $5)
             AND NOT EXISTS (SELECT 1 FROM outbox_messages o WHERE o.creator_id = c.id)"#,
        &a.tiers,
        &a.stages,
        &a.categories,
        a.roi_min_bps,
        a.roi_max_bps
    )
    .fetch_one(conn)
    .await
}

pub struct AudienceMember {
    pub id: i64,
    pub handle: String,
    pub display_name: String,
    pub tier: String,
}

/// The `offset`-th matching creator in id order.
pub async fn audience_nth(conn: &mut PgConnection, a: &Audience, offset: i64) -> sqlx::Result<Option<AudienceMember>> {
    sqlx::query_as!(
        AudienceMember,
        r#"SELECT c.id, c.handle, c.display_name, c.tier AS "tier!" FROM creators c
           WHERE (cardinality($1::text[]) = 0 OR c.tier = ANY($1))
             AND (cardinality($2::text[]) = 0 OR c.stage = ANY($2))
             AND (cardinality($3::text[]) = 0 OR c.categories && $3)
             AND ($4::int4 IS NULL OR (SELECT m.roi_bps FROM creator_metrics m WHERE m.creator_id = c.id) >= $4)
             AND ($5::int4 IS NULL OR (SELECT m.roi_bps FROM creator_metrics m WHERE m.creator_id = c.id) <= $5)
             AND NOT EXISTS (SELECT 1 FROM outbox_messages o WHERE o.creator_id = c.id)
           ORDER BY c.id OFFSET $6 LIMIT 1"#,
        &a.tiers,
        &a.stages,
        &a.categories,
        a.roi_min_bps,
        a.roi_max_bps,
        offset
    )
    .fetch_optional(conn)
    .await
}

/// Materialize the audience into queued outbox rows in one INSERT ... SELECT.
pub async fn materialize(conn: &mut PgConnection, campaign_id: i64, a: &Audience, at: DateTime<Utc>) -> sqlx::Result<u64> {
    let r = sqlx::query!(
        r#"INSERT INTO outbox_messages (campaign_id, creator_id, state, queued_at, updated_at)
           SELECT $6, c.id, 'queued', $7, $7 FROM creators c
           WHERE (cardinality($1::text[]) = 0 OR c.tier = ANY($1))
             AND (cardinality($2::text[]) = 0 OR c.stage = ANY($2))
             AND (cardinality($3::text[]) = 0 OR c.categories && $3)
             AND ($4::int4 IS NULL OR (SELECT m.roi_bps FROM creator_metrics m WHERE m.creator_id = c.id) >= $4)
             AND ($5::int4 IS NULL OR (SELECT m.roi_bps FROM creator_metrics m WHERE m.creator_id = c.id) <= $5)
             AND NOT EXISTS (SELECT 1 FROM outbox_messages o WHERE o.creator_id = c.id)
           ORDER BY c.id
           ON CONFLICT (campaign_id, creator_id) DO NOTHING"#,
        &a.tiers,
        &a.stages,
        &a.categories,
        a.roi_min_bps,
        a.roi_max_bps,
        campaign_id,
        at
    )
    .execute(conn)
    .await?;
    Ok(r.rows_affected())
}

pub struct OutboxRow {
    pub id: i64,
    pub creator_id: i64,
    pub handle: String,
    pub display_name: String,
    pub tier: String,
    pub state: String,
    pub queued_at: DateTime<Utc>,
    pub sent_at: Option<DateTime<Utc>>,
    pub resolved_at: Option<DateTime<Utc>>,
    pub updated_at: DateTime<Utc>,
}

pub async fn outbox(
    conn: &mut PgConnection,
    campaign_id: i64,
    state: Option<&str>,
    cursor: Option<(DateTime<Utc>, i64)>,
    limit: i64,
) -> sqlx::Result<Vec<OutboxRow>> {
    let (ct, cid) = cursor.map_or((None, None), |(t, i)| (Some(t), Some(i)));
    sqlx::query_as!(
        OutboxRow,
        r#"SELECT o.id, o.creator_id, c.handle, c.display_name, c.tier AS "tier!", o.state, o.queued_at, o.sent_at,
                  o.resolved_at, o.updated_at
           FROM outbox_messages o JOIN creators c ON c.id = o.creator_id
           WHERE o.campaign_id = $1 AND ($2::text IS NULL OR o.state = $2)
             AND ($3::timestamptz IS NULL OR (o.updated_at, o.id) < ($3, $4::int8))
           ORDER BY o.updated_at DESC, o.id DESC LIMIT $5"#,
        campaign_id,
        state,
        ct,
        cid,
        limit
    )
    .fetch_all(conn)
    .await
}

pub async fn exists(conn: &mut PgConnection, id: i64) -> sqlx::Result<bool> {
    sqlx::query_scalar!(r#"SELECT EXISTS (SELECT 1 FROM campaigns WHERE id = $1) AS "e!""#, id).fetch_one(conn).await
}
