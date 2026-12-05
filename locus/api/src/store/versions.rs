//! Version history: summaries, snapshots, auto checkpoints, pruning to 200 per graph.

use chrono::{DateTime, Utc};
use serde_json::Value as JsonValue;
use sqlx::types::Json;
use sqlx::PgExecutor;

use crate::domain::state::GraphState;
use crate::error::AppResult;
use crate::model::VersionSummary;

pub const MAX_VERSIONS: i64 = 200;

pub async fn list(db: impl PgExecutor<'_>, graph_id: i64) -> AppResult<Vec<VersionSummary>> {
    Ok(sqlx::query_as!(
        VersionSummary,
        r#"SELECT seq, label, kind, created_at, jsonb_array_length(state -> 'expressions')::int8 AS "expression_count!"
           FROM graph_versions WHERE graph_id = $1 ORDER BY seq DESC LIMIT 200"#,
        graph_id
    )
    .fetch_all(db)
    .await?)
}

pub struct VersionRow {
    pub seq: i32,
    pub label: Option<String>,
    pub kind: String,
    pub created_at: DateTime<Utc>,
    pub state: Json<GraphState>,
}

impl VersionRow {
    pub fn summary(&self) -> VersionSummary {
        VersionSummary {
            seq: self.seq,
            label: self.label.clone(),
            kind: self.kind.clone(),
            created_at: self.created_at,
            expression_count: self.state.0.expressions.len() as i64,
        }
    }
}

/// A version of a graph owned by `owner`.
pub async fn get(db: impl PgExecutor<'_>, graph_id: i64, owner: i64, seq: i32) -> AppResult<Option<VersionRow>> {
    Ok(sqlx::query_as!(
        VersionRow,
        r#"SELECT v.seq, v.label, v.kind, v.created_at, v.state AS "state: Json<GraphState>"
           FROM graph_versions v JOIN graphs g ON g.id = v.graph_id
           WHERE v.graph_id = $1 AND g.owner_id = $2 AND v.seq = $3"#,
        graph_id,
        owner,
        seq
    )
    .fetch_optional(db)
    .await?)
}

pub async fn newest(db: impl PgExecutor<'_>, graph_id: i64) -> AppResult<Option<VersionRow>> {
    Ok(sqlx::query_as!(
        VersionRow,
        r#"SELECT seq, label, kind, created_at, state AS "state: Json<GraphState>"
           FROM graph_versions WHERE graph_id = $1 ORDER BY seq DESC LIMIT 1"#,
        graph_id
    )
    .fetch_optional(db)
    .await?)
}

/// (total versions, auto versions).
pub async fn counts(db: impl PgExecutor<'_>, graph_id: i64) -> AppResult<(i64, i64)> {
    let r = sqlx::query!(
        r#"SELECT COUNT(*) AS "total!", COUNT(*) FILTER (WHERE kind = 'auto') AS "autos!"
           FROM graph_versions WHERE graph_id = $1"#,
        graph_id
    )
    .fetch_one(db)
    .await?;
    Ok((r.total, r.autos))
}

/// Allocate the next per-graph seq (caller holds the graph row lock).
pub async fn next_seq(db: impl PgExecutor<'_>, graph_id: i64) -> AppResult<i32> {
    Ok(sqlx::query_scalar!(
        r#"UPDATE graphs SET next_version_seq = next_version_seq + 1 WHERE id = $1 RETURNING next_version_seq - 1 AS "seq!""#,
        graph_id
    )
    .fetch_one(db)
    .await?)
}

pub async fn insert(
    db: impl PgExecutor<'_>,
    graph_id: i64,
    seq: i32,
    kind: &str,
    label: Option<&str>,
    state: &JsonValue,
) -> AppResult<VersionSummary> {
    Ok(sqlx::query_as!(
        VersionSummary,
        r#"INSERT INTO graph_versions (graph_id, seq, kind, label, state) VALUES ($1, $2, $3, $4, $5)
           RETURNING seq, label, kind, created_at, jsonb_array_length(state -> 'expressions')::int8 AS "expression_count!""#,
        graph_id,
        seq,
        kind,
        label,
        state
    )
    .fetch_one(db)
    .await?)
}

/// Delete the oldest auto versions while the graph has more than 200.
pub async fn prune(db: impl PgExecutor<'_>, graph_id: i64) -> AppResult<()> {
    sqlx::query!(
        "DELETE FROM graph_versions WHERE graph_id = $1 AND seq IN (
             SELECT seq FROM graph_versions WHERE graph_id = $1 AND kind = 'auto' ORDER BY seq
             LIMIT GREATEST((SELECT COUNT(*) FROM graph_versions WHERE graph_id = $1) - $2, 0))",
        graph_id,
        MAX_VERSIONS
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Rename (null clears the label); naming an auto checkpoint makes it manual.
pub async fn rename(db: impl PgExecutor<'_>, graph_id: i64, owner: i64, seq: i32, label: Option<&str>) -> AppResult<Option<VersionSummary>> {
    Ok(sqlx::query_as!(
        VersionSummary,
        r#"UPDATE graph_versions v
           SET label = $4, kind = CASE WHEN $4::text IS NOT NULL THEN 'manual' ELSE v.kind END
           FROM graphs g
           WHERE g.id = v.graph_id AND v.graph_id = $1 AND g.owner_id = $2 AND v.seq = $3
           RETURNING v.seq, v.label, v.kind, v.created_at, jsonb_array_length(v.state -> 'expressions')::int8 AS "expression_count!""#,
        graph_id,
        owner,
        seq,
        label
    )
    .fetch_optional(db)
    .await?)
}

/// Seed: bulk insert versions in one round trip.
pub async fn insert_many(
    db: impl PgExecutor<'_>,
    graph_ids: &[i64],
    seqs: &[i32],
    kinds: &[String],
    labels: &[Option<String>],
    states: &[JsonValue],
    created: &[DateTime<Utc>],
) -> AppResult<u64> {
    let r = sqlx::query!(
        "INSERT INTO graph_versions (graph_id, seq, kind, label, state, created_at)
         SELECT * FROM UNNEST($1::int8[], $2::int4[], $3::text[], $4::text[], $5::jsonb[], $6::timestamptz[])",
        graph_ids,
        seqs,
        kinds,
        labels as &[Option<String>],
        states,
        created
    )
    .execute(db)
    .await?;
    Ok(r.rows_affected())
}
