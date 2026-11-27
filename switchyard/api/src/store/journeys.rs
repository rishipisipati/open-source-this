//! Journeys, immutable versions and the 7-day stats for the list.

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{PgConnection, PgExecutor};

use crate::error::AppResult;
use crate::model::VersionSummary;

#[derive(Debug, Clone)]
pub struct JourneyRow {
    pub id: i64,
    pub name: String,
    pub status: String,
    pub live_version: Option<i32>,
    pub draft_graph: Value,
    pub draft_revision: i32,
    pub updated_at: DateTime<Utc>,
    pub has_unpublished_changes: bool,
}

pub async fn list(db: impl PgExecutor<'_>) -> AppResult<Vec<JourneyRow>> {
    Ok(sqlx::query_as!(
        JourneyRow,
        r#"SELECT j.id, j.name, j.status, j.live_version, j.draft_graph, j.draft_revision, j.updated_at,
                  (v.graph IS DISTINCT FROM j.draft_graph) AS "has_unpublished_changes!"
           FROM journeys j
           LEFT JOIN journey_versions v ON v.journey_id = j.id AND v.version = j.live_version
           ORDER BY j.updated_at DESC, j.id DESC"#
    )
    .fetch_all(db)
    .await?)
}

pub async fn get(db: impl PgExecutor<'_>, id: i64) -> AppResult<Option<JourneyRow>> {
    Ok(sqlx::query_as!(
        JourneyRow,
        r#"SELECT j.id, j.name, j.status, j.live_version, j.draft_graph, j.draft_revision, j.updated_at,
                  (v.graph IS DISTINCT FROM j.draft_graph) AS "has_unpublished_changes!"
           FROM journeys j
           LEFT JOIN journey_versions v ON v.journey_id = j.id AND v.version = j.live_version
           WHERE j.id = $1"#,
        id
    )
    .fetch_optional(db)
    .await?)
}

/// Lock the journey row for publish / status changes.
pub async fn lock(conn: &mut PgConnection, id: i64) -> AppResult<Option<(String, i32, Option<i32>, Value)>> {
    let r = sqlx::query!(
        "SELECT status, draft_revision, live_version, draft_graph FROM journeys WHERE id = $1 FOR UPDATE",
        id
    )
    .fetch_optional(&mut *conn)
    .await?;
    Ok(r.map(|r| (r.status, r.draft_revision, r.live_version, r.draft_graph)))
}

/// Per journey: entered / converted per UTC day for the last 7 days (days_ago 0 = today).
pub async fn stats_7d(db: impl PgExecutor<'_>) -> AppResult<Vec<(i64, i32, i64, i64)>> {
    let rows = sqlx::query!(
        r#"SELECT journey_id,
                  ((now() AT TIME ZONE 'UTC')::date - (entered_at AT TIME ZONE 'UTC')::date) AS "days_ago!",
                  count(*) AS "entered!", count(converted_at) AS "converted!"
           FROM enrollments
           WHERE entered_at >= (date_trunc('day', now() AT TIME ZONE 'UTC') - interval '6 days') AT TIME ZONE 'UTC'
           GROUP BY 1, 2"#
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.journey_id, r.days_ago, r.entered, r.converted)).collect())
}

pub async fn active_enrollments(db: impl PgExecutor<'_>, id: i64) -> AppResult<i64> {
    Ok(sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM enrollments WHERE journey_id = $1 AND status = 'active'"#,
        id
    )
    .fetch_one(db)
    .await?)
}

pub async fn versions(db: impl PgExecutor<'_>, id: i64) -> AppResult<Vec<VersionSummary>> {
    Ok(sqlx::query_as!(
        VersionSummary,
        r#"SELECT v.version, v.published_at, coalesce(u.name, 'Unknown') AS "published_by!",
                  coalesce(jsonb_array_length(v.graph->'nodes'), 0)::int8 AS "node_count!",
                  (SELECT count(*) FROM enrollments e
                   WHERE e.journey_id = v.journey_id AND e.version = v.version AND e.status = 'active') AS "active_enrollments!"
           FROM journey_versions v LEFT JOIN users u ON u.id = v.published_by
           WHERE v.journey_id = $1 ORDER BY v.version DESC"#,
        id
    )
    .fetch_all(db)
    .await?)
}

pub async fn version(db: impl PgExecutor<'_>, id: i64, version: i32) -> AppResult<Option<(VersionSummary, Value)>> {
    let r = sqlx::query!(
        r#"SELECT v.version, v.published_at, coalesce(u.name, 'Unknown') AS "published_by!", v.graph,
                  coalesce(jsonb_array_length(v.graph->'nodes'), 0)::int8 AS "node_count!",
                  (SELECT count(*) FROM enrollments e
                   WHERE e.journey_id = v.journey_id AND e.version = v.version AND e.status = 'active') AS "active_enrollments!"
           FROM journey_versions v LEFT JOIN users u ON u.id = v.published_by
           WHERE v.journey_id = $1 AND v.version = $2"#,
        id,
        version
    )
    .fetch_optional(db)
    .await?;
    Ok(r.map(|r| {
        (
            VersionSummary {
                version: r.version,
                published_at: r.published_at,
                published_by: r.published_by,
                node_count: r.node_count,
                active_enrollments: r.active_enrollments,
            },
            r.graph,
        )
    }))
}

pub async fn insert(db: impl PgExecutor<'_>, name: &str, graph: &Value, user: Option<i64>) -> AppResult<i64> {
    Ok(sqlx::query_scalar!(
        "INSERT INTO journeys (name, draft_graph, updated_by) VALUES ($1, $2, $3) RETURNING id",
        name,
        graph,
        user
    )
    .fetch_one(db)
    .await?)
}

/// Save the draft when `revision` matches; returns false on a stale revision (or missing row).
pub async fn update_draft(db: impl PgExecutor<'_>, id: i64, name: &str, graph: &Value, revision: i64, user: i64) -> AppResult<bool> {
    let n = sqlx::query!(
        "UPDATE journeys SET name = $2, draft_graph = $3, draft_revision = draft_revision + 1, updated_at = now(), updated_by = $5
         WHERE id = $1 AND draft_revision::int8 = $4",
        id,
        name,
        graph,
        revision,
        user
    )
    .execute(db)
    .await?
    .rows_affected();
    Ok(n == 1)
}

pub async fn exists(db: impl PgExecutor<'_>, id: i64) -> AppResult<bool> {
    Ok(sqlx::query_scalar!(r#"SELECT EXISTS (SELECT 1 FROM journeys WHERE id = $1) AS "e!""#, id)
        .fetch_one(db)
        .await?)
}

/// Insert the next version and point new entries at it. Draft journeys go live; paused stay paused.
/// `at` backdates the version (demo seed only); None = now.
pub async fn publish(conn: &mut PgConnection, id: i64, graph: &Value, user: Option<i64>, at: Option<DateTime<Utc>>) -> AppResult<(i32, String)> {
    let version: i32 = sqlx::query_scalar!(
        r#"INSERT INTO journey_versions (journey_id, version, graph, published_by, published_at)
           SELECT $1, coalesce(max(version), 0) + 1, $2, $3, coalesce($4, now()) FROM journey_versions WHERE journey_id = $1
           RETURNING version"#,
        id,
        graph,
        user,
        at
    )
    .fetch_one(&mut *conn)
    .await?;
    let status: String = sqlx::query_scalar!(
        "UPDATE journeys SET live_version = $2, status = CASE WHEN status = 'draft' THEN 'live' ELSE status END,
                updated_at = now(), updated_by = $3
         WHERE id = $1 RETURNING status",
        id,
        version,
        user
    )
    .fetch_one(&mut *conn)
    .await?;
    Ok((version, status))
}

pub async fn live_graph(conn: &mut PgConnection, id: i64, version: i32) -> AppResult<Option<Value>> {
    Ok(sqlx::query_scalar!("SELECT graph FROM journey_versions WHERE journey_id = $1 AND version = $2", id, version)
        .fetch_optional(&mut *conn)
        .await?)
}

pub async fn active_on_older_versions(conn: &mut PgConnection, id: i64, version: i32) -> AppResult<i64> {
    Ok(sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM enrollments WHERE journey_id = $1 AND version < $2 AND status = 'active'"#,
        id,
        version
    )
    .fetch_one(&mut *conn)
    .await?)
}

pub async fn set_status(conn: &mut PgConnection, id: i64, status: &str, user: i64) -> AppResult<()> {
    sqlx::query!(
        "UPDATE journeys SET status = $2, updated_at = now(), updated_by = $3 WHERE id = $1",
        id,
        status,
        user
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}
