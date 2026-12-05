//! Graphs (library, autosave, sharing, thumbnails). Every query is scoped by owner; other
//! users' graphs are indistinguishable from missing ones (404).

use chrono::{DateTime, Utc};
use serde_json::Value as JsonValue;
use sqlx::types::Json;
use sqlx::PgExecutor;

use crate::domain::profile::AssessmentProfile;
use crate::domain::state::GraphState;
use crate::error::AppResult;
use crate::model::{thumbnail_url, Graph, GraphSummary};

#[derive(Debug)]
pub struct GraphRow {
    pub id: i64,
    pub title: String,
    pub revision: i64,
    pub share_slug: Option<String>,
    pub share_profile: Json<AssessmentProfile>,
    pub sample: bool,
    pub state: Json<GraphState>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<GraphRow> for Graph {
    fn from(r: GraphRow) -> Self {
        Graph {
            thumbnail_url: thumbnail_url(r.id, r.revision),
            id: r.id,
            title: r.title,
            revision: r.revision,
            share_slug: r.share_slug,
            share_profile: r.share_profile.0,
            sample: r.sample,
            state: r.state.0,
            created_at: r.created_at,
            updated_at: r.updated_at,
        }
    }
}

struct SummaryRow {
    id: i64,
    title: String,
    revision: i64,
    share_slug: Option<String>,
    sample: bool,
    expression_count: i32,
    updated_at: DateTime<Utc>,
}

/// One page of the owner's graphs, newest first; `after` is the keyset (updated_at, id).
pub async fn list(
    db: impl PgExecutor<'_>,
    owner: i64,
    pattern: Option<&str>,
    after: Option<(DateTime<Utc>, i64)>,
    limit: i64,
) -> AppResult<Vec<GraphSummary>> {
    let (after_ts, after_id) = after.map_or((None, None), |(t, i)| (Some(t), Some(i)));
    let rows = sqlx::query_as!(
        SummaryRow,
        r#"SELECT id, title, revision, share_slug, sample,
                  jsonb_array_length(state -> 'expressions') AS "expression_count!", updated_at
           FROM graphs
           WHERE owner_id = $1
             AND ($2::text IS NULL OR title ILIKE $2 ESCAPE '\')
             AND ($3::timestamptz IS NULL OR (updated_at, id) < ($3, $4::int8))
           ORDER BY updated_at DESC, id DESC
           LIMIT $5"#,
        owner,
        pattern,
        after_ts,
        after_id,
        limit
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| GraphSummary {
            thumbnail_url: thumbnail_url(r.id, r.revision),
            id: r.id,
            title: r.title,
            revision: r.revision,
            share_slug: r.share_slug,
            sample: r.sample,
            expression_count: i64::from(r.expression_count),
            updated_at: r.updated_at,
        })
        .collect())
}

pub async fn insert(db: impl PgExecutor<'_>, owner: i64, title: &str, state: &JsonValue, sample: bool) -> AppResult<GraphRow> {
    Ok(sqlx::query_as!(
        GraphRow,
        r#"INSERT INTO graphs (owner_id, title, state, sample) VALUES ($1, $2, $3, $4)
           RETURNING id, title, revision, share_slug, share_profile AS "share_profile: Json<AssessmentProfile>", sample, state AS "state: Json<GraphState>", created_at, updated_at"#,
        owner,
        title,
        state,
        sample
    )
    .fetch_one(db)
    .await?)
}

pub async fn get(db: impl PgExecutor<'_>, id: i64, owner: i64) -> AppResult<Option<GraphRow>> {
    Ok(sqlx::query_as!(
        GraphRow,
        r#"SELECT id, title, revision, share_slug, share_profile AS "share_profile: Json<AssessmentProfile>", sample, state AS "state: Json<GraphState>", created_at, updated_at
           FROM graphs WHERE id = $1 AND owner_id = $2"#,
        id,
        owner
    )
    .fetch_optional(db)
    .await?)
}

/// Lock the row for a read-modify-write (PATCH, snapshot, restore).
pub async fn lock(db: impl PgExecutor<'_>, id: i64, owner: i64) -> AppResult<Option<GraphRow>> {
    Ok(sqlx::query_as!(
        GraphRow,
        r#"SELECT id, title, revision, share_slug, share_profile AS "share_profile: Json<AssessmentProfile>", sample, state AS "state: Json<GraphState>", created_at, updated_at
           FROM graphs WHERE id = $1 AND owner_id = $2 FOR UPDATE"#,
        id,
        owner
    )
    .fetch_optional(db)
    .await?)
}

pub async fn exists(db: impl PgExecutor<'_>, id: i64, owner: i64) -> AppResult<bool> {
    Ok(sqlx::query_scalar!(r#"SELECT EXISTS (SELECT 1 FROM graphs WHERE id = $1 AND owner_id = $2) AS "e!""#, id, owner)
        .fetch_one(db)
        .await?)
}

/// Write title and/or state and bump the revision (caller holds the row lock).
pub async fn save(db: impl PgExecutor<'_>, id: i64, title: Option<&str>, state: Option<&JsonValue>) -> AppResult<GraphRow> {
    Ok(sqlx::query_as!(
        GraphRow,
        r#"UPDATE graphs
           SET title = COALESCE($2, title), state = COALESCE($3, state),
               revision = revision + 1, updated_at = GREATEST(now(), created_at)
           WHERE id = $1
           RETURNING id, title, revision, share_slug, share_profile AS "share_profile: Json<AssessmentProfile>", sample, state AS "state: Json<GraphState>", created_at, updated_at"#,
        id,
        title,
        state
    )
    .fetch_one(db)
    .await?)
}

pub async fn delete(db: impl PgExecutor<'_>, id: i64, owner: i64) -> AppResult<bool> {
    let r = sqlx::query!("DELETE FROM graphs WHERE id = $1 AND owner_id = $2", id, owner)
        .execute(db)
        .await?;
    Ok(r.rows_affected() == 1)
}

pub struct ShareRow {
    pub share_slug: Option<String>,
    pub share_profile: Json<AssessmentProfile>,
}

/// Sharing on: keep an existing slug or set `new_slug`; off: clear it. `profile` replaces the
/// assessment profile when given (it survives turning sharing off). Never bumps the revision.
pub async fn set_share(
    db: impl PgExecutor<'_>,
    id: i64,
    owner: i64,
    on: bool,
    new_slug: &str,
    profile: Option<&JsonValue>,
) -> AppResult<Option<ShareRow>> {
    Ok(sqlx::query_as!(
        ShareRow,
        r#"UPDATE graphs SET share_slug = CASE WHEN $3 THEN COALESCE(share_slug, $4) ELSE NULL END,
                             share_profile = COALESCE($5, share_profile)
           WHERE id = $1 AND owner_id = $2
           RETURNING share_slug, share_profile AS "share_profile: Json<AssessmentProfile>""#,
        id,
        owner,
        on,
        new_slug,
        profile
    )
    .fetch_optional(db)
    .await?)
}

pub struct PublicRow {
    pub slug: String,
    pub title: String,
    pub state: Json<GraphState>,
    pub profile: Json<AssessmentProfile>,
    pub updated_at: DateTime<Utc>,
}

pub async fn public_by_slug(db: impl PgExecutor<'_>, slug: &str) -> AppResult<Option<PublicRow>> {
    Ok(sqlx::query_as!(
        PublicRow,
        r#"SELECT share_slug AS "slug!", title, state AS "state: Json<GraphState>",
                  share_profile AS "profile: Json<AssessmentProfile>", updated_at
           FROM graphs WHERE share_slug = $1"#,
        slug
    )
    .fetch_optional(db)
    .await?)
}

/// The assessment profile of a shared graph (public evaluate), None when not shared.
pub async fn profile_by_slug(db: impl PgExecutor<'_>, slug: &str) -> AppResult<Option<AssessmentProfile>> {
    Ok(sqlx::query_scalar!(
        r#"SELECT share_profile AS "p: Json<AssessmentProfile>" FROM graphs WHERE share_slug = $1"#,
        slug
    )
    .fetch_optional(db)
    .await?
    .map(|p| p.0))
}

pub struct ThumbRow {
    pub revision: i64,
    pub state: Json<GraphState>,
    pub thumbnail_svg: Option<String>,
    pub thumbnail_revision: Option<i64>,
}

pub async fn thumbnail(db: impl PgExecutor<'_>, id: i64, owner: i64) -> AppResult<Option<ThumbRow>> {
    Ok(sqlx::query_as!(
        ThumbRow,
        r#"SELECT revision, state AS "state: Json<GraphState>", thumbnail_svg, thumbnail_revision
           FROM graphs WHERE id = $1 AND owner_id = $2"#,
        id,
        owner
    )
    .fetch_optional(db)
    .await?)
}

/// Store a rendered thumbnail for a revision (no revision bump; ignored if the graph moved on).
pub async fn store_thumbnail(db: impl PgExecutor<'_>, id: i64, revision: i64, svg: &str) -> AppResult<()> {
    sqlx::query!(
        "UPDATE graphs SET thumbnail_svg = $3, thumbnail_revision = $2 WHERE id = $1 AND revision = $2",
        id,
        revision,
        svg
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Seed: bulk insert graphs in one round trip; returns (id, title).
#[allow(clippy::too_many_arguments)]
pub async fn insert_many(
    db: impl PgExecutor<'_>,
    owners: &[i64],
    titles: &[String],
    states: &[JsonValue],
    samples: &[bool],
    slugs: &[Option<String>],
    updated: &[DateTime<Utc>],
    next_seq: &[i32],
    profiles: &[JsonValue],
) -> AppResult<Vec<(i64, String)>> {
    let rows = sqlx::query!(
        r#"INSERT INTO graphs (owner_id, title, state, sample, share_slug, created_at, updated_at, next_version_seq, share_profile)
           SELECT o, t, s, sm, sl, u - interval '30 days', u, n, p
           FROM UNNEST($1::int8[], $2::text[], $3::jsonb[], $4::bool[], $5::text[], $6::timestamptz[], $7::int4[], $8::jsonb[])
                AS x(o, t, s, sm, sl, u, n, p)
           RETURNING id, title"#,
        owners,
        titles,
        states,
        samples,
        slugs as &[Option<String>],
        updated,
        next_seq,
        profiles
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.id, r.title)).collect())
}
