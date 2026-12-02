//! rule_sets: one live, one draft, archived history.

use chrono::{DateTime, Utc};
use sqlx::PgConnection;

use crate::domain::rules::Rule;

#[derive(Debug, Clone)]
pub struct RuleSetRow {
    pub version: i32,
    pub status: String,
    pub rules: Vec<Rule>,
    pub revision: i32,
    pub base_version: Option<i32>,
    pub note: Option<String>,
    pub author: String,
    pub updated_at: DateTime<Utc>,
    pub published_at: Option<DateTime<Utc>>,
}

fn parse_rules(v: serde_json::Value) -> Vec<Rule> {
    serde_json::from_value(v).unwrap_or_else(|e| {
        tracing::error!(error = %e, "stored rule set failed to parse");
        Vec::new()
    })
}

macro_rules! map_row {
    ($r:expr) => {
        RuleSetRow {
            version: $r.version,
            status: $r.status,
            rules: parse_rules($r.rules),
            revision: $r.revision,
            base_version: $r.base_version,
            note: $r.note,
            author: $r.author,
            updated_at: $r.updated_at,
            published_at: $r.published_at,
        }
    };
}

/// status = 'live' | 'draft' | NULL with version.
pub async fn get(conn: &mut PgConnection, status: Option<&str>, version: Option<i32>) -> sqlx::Result<Option<RuleSetRow>> {
    let r = sqlx::query!(
        "SELECT rs.version, rs.status, rs.rules, rs.revision, rs.base_version, rs.note, u.display_name AS author,
                rs.updated_at, rs.published_at
         FROM rule_sets rs JOIN users u ON u.id = rs.author_user_id
         WHERE ($1::text IS NULL OR rs.status = $1) AND ($2::int4 IS NULL OR rs.version = $2)
         ORDER BY rs.version DESC LIMIT 1",
        status,
        version
    )
    .fetch_optional(conn)
    .await?;
    Ok(r.map(|r| map_row!(r)))
}

pub async fn live(conn: &mut PgConnection) -> sqlx::Result<Option<RuleSetRow>> {
    get(conn, Some("live"), None).await
}

pub async fn draft(conn: &mut PgConnection) -> sqlx::Result<Option<RuleSetRow>> {
    get(conn, Some("draft"), None).await
}

pub async fn lock_draft(conn: &mut PgConnection) -> sqlx::Result<Option<(i64, i32)>> {
    let r = sqlx::query!("SELECT id, revision FROM rule_sets WHERE status = 'draft' FOR UPDATE").fetch_optional(conn).await?;
    Ok(r.map(|r| (r.id, r.revision)))
}

pub struct VersionSummary {
    pub version: i32,
    pub status: String,
    pub note: Option<String>,
    pub author: String,
    pub published_at: DateTime<Utc>,
    pub rule_count: i32,
}

pub async fn versions(conn: &mut PgConnection) -> sqlx::Result<Vec<VersionSummary>> {
    sqlx::query_as!(
        VersionSummary,
        r#"SELECT rs.version, rs.status, rs.note, u.display_name AS author, rs.published_at AS "published_at!",
                  jsonb_array_length(rs.rules) AS "rule_count!"
           FROM rule_sets rs JOIN users u ON u.id = rs.author_user_id
           WHERE rs.status IN ('live', 'archived')
           ORDER BY rs.version DESC"#
    )
    .fetch_all(conn)
    .await
}

/// Serialize access to draft creation (the partial unique index is the final guard).
pub async fn lock_table(conn: &mut PgConnection) -> sqlx::Result<()> {
    sqlx::query!("SELECT pg_advisory_xact_lock(4242)").execute(conn).await?;
    Ok(())
}

pub async fn insert_draft(
    conn: &mut PgConnection,
    rules: &serde_json::Value,
    base_version: Option<i32>,
    user_id: i64,
    at: DateTime<Utc>,
) -> sqlx::Result<()> {
    sqlx::query!(
        "INSERT INTO rule_sets (version, status, rules, revision, base_version, author_user_id, updated_at)
         SELECT COALESCE(max(version), 0) + 1, 'draft', $1, 1, $2, $3, $4 FROM rule_sets",
        rules,
        base_version,
        user_id,
        at
    )
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn update_draft(
    conn: &mut PgConnection,
    id: i64,
    rules: &serde_json::Value,
    user_id: i64,
    at: DateTime<Utc>,
) -> sqlx::Result<()> {
    sqlx::query!(
        "UPDATE rule_sets SET rules = $2, revision = revision + 1, author_user_id = $3, updated_at = $4 WHERE id = $1",
        id,
        rules,
        user_id,
        at
    )
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn delete_draft(conn: &mut PgConnection) -> sqlx::Result<()> {
    sqlx::query!("DELETE FROM rule_sets WHERE status = 'draft'").execute(conn).await?;
    Ok(())
}

/// Archive the live version and promote the draft `id`.
pub async fn publish(conn: &mut PgConnection, id: i64, note: &str, user_id: i64, at: DateTime<Utc>) -> sqlx::Result<()> {
    sqlx::query!("UPDATE rule_sets SET status = 'archived' WHERE status = 'live'").execute(&mut *conn).await?;
    sqlx::query!(
        "UPDATE rule_sets SET status = 'live', note = $2, author_user_id = $3, updated_at = $4, published_at = $4 WHERE id = $1",
        id,
        note,
        user_id,
        at
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Seed helper: insert a live version directly.
pub async fn insert_live(
    conn: &mut PgConnection,
    version: i32,
    rules: &serde_json::Value,
    note: &str,
    user_id: i64,
    at: DateTime<Utc>,
) -> sqlx::Result<()> {
    sqlx::query!(
        "INSERT INTO rule_sets (version, status, rules, revision, base_version, note, author_user_id, updated_at, published_at)
         VALUES ($1, 'live', $2, 1, NULL, $3, $4, $5, $5)",
        version,
        rules,
        note,
        user_id,
        at
    )
    .execute(conn)
    .await?;
    Ok(())
}
