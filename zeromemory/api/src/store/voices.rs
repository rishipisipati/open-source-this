//! Voices: built-in presets (owner_id NULL, read-only) and the user's clones (with a
//! conditioning blob). Uploaded clips are never stored; list queries never select the blob.

use chrono::{DateTime, Utc};
use sqlx::{PgConnection, PgExecutor};

use crate::error::AppResult;

/// Max clones per user (409 limit-reached).
pub const MAX_CLONES: i64 = 20;

#[derive(Debug, Clone)]
pub struct VoiceRow {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub exaggeration: f64,
    pub cfg_weight: f64,
    pub conditioned_by: Option<String>,
    pub clip_duration_ms: Option<i32>,
    pub is_fallback: bool,
    pub persona_count: i64,
    pub created_at: DateTime<Utc>,
}

/// What TTS needs (blob included). Callers wrap the blob in `Zeroizing` at once.
pub struct VoiceSpecRow {
    pub exaggeration: f64,
    pub cfg_weight: f64,
    pub conditioning: Option<Vec<u8>>,
    pub conditioning_sha256: Option<Vec<u8>>,
    pub conditioned_by: Option<String>,
    pub name: String,
    pub kind: String,
}

pub async fn list(db: impl PgExecutor<'_>, owner: i64) -> AppResult<Vec<VoiceRow>> {
    Ok(sqlx::query_as!(
        VoiceRow,
        r#"SELECT v.id, v.name, v.kind, v.exaggeration, v.cfg_weight, v.conditioned_by, v.clip_duration_ms,
                  v.is_fallback, v.created_at,
                  (SELECT count(*) FROM personas p WHERE p.voice_id = v.id AND p.owner_id = $1) AS "persona_count!"
           FROM voices v
           WHERE v.owner_id IS NULL OR v.owner_id = $1
           ORDER BY (v.owner_id IS NOT NULL), CASE WHEN v.owner_id IS NULL THEN v.id END, lower(v.name)"#,
        owner
    )
    .fetch_all(db)
    .await?)
}

/// A voice the user may see (preset or own clone).
pub async fn get(db: impl PgExecutor<'_>, owner: i64, id: i64) -> AppResult<Option<VoiceRow>> {
    Ok(sqlx::query_as!(
        VoiceRow,
        r#"SELECT v.id, v.name, v.kind, v.exaggeration, v.cfg_weight, v.conditioned_by, v.clip_duration_ms,
                  v.is_fallback, v.created_at,
                  (SELECT count(*) FROM personas p WHERE p.voice_id = v.id AND p.owner_id = $1) AS "persona_count!"
           FROM voices v
           WHERE v.id = $2 AND (v.owner_id IS NULL OR v.owner_id = $1)"#,
        owner,
        id
    )
    .fetch_optional(db)
    .await?)
}

pub async fn visible(db: impl PgExecutor<'_>, owner: i64, id: i64) -> AppResult<bool> {
    Ok(sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM voices WHERE id = $2 AND (owner_id IS NULL OR owner_id = $1)) AS "e!""#,
        owner,
        id
    )
    .fetch_one(db)
    .await?)
}

pub async fn spec(db: impl PgExecutor<'_>, owner: i64, id: i64) -> AppResult<Option<VoiceSpecRow>> {
    Ok(sqlx::query_as!(
        VoiceSpecRow,
        "SELECT exaggeration, cfg_weight, conditioning, conditioning_sha256, conditioned_by, name, kind
         FROM voices WHERE id = $2 AND (owner_id IS NULL OR owner_id = $1)",
        owner,
        id
    )
    .fetch_optional(db)
    .await?)
}

pub async fn clone_names(db: impl PgExecutor<'_>, owner: i64) -> AppResult<Vec<String>> {
    Ok(sqlx::query_scalar!("SELECT name FROM voices WHERE owner_id = $1", owner)
        .fetch_all(db)
        .await?)
}

pub async fn count_clones(db: impl PgExecutor<'_>, owner: i64) -> AppResult<i64> {
    Ok(sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM voices WHERE owner_id = $1"#, owner)
        .fetch_one(db)
        .await?)
}

pub struct NewClone<'a> {
    pub name: &'a str,
    pub conditioning: &'a [u8],
    pub sha256: &'a [u8],
    pub conditioned_by: &'a str,
    pub clip_duration_ms: i32,
}

pub async fn insert_clone(db: impl PgExecutor<'_>, owner: i64, c: &NewClone<'_>) -> AppResult<i64> {
    Ok(sqlx::query_scalar!(
        "INSERT INTO voices (owner_id, kind, name, conditioning, conditioning_sha256, conditioned_by, clip_duration_ms)
         VALUES ($1, 'cloned', $2, $3, $4, $5, $6) RETURNING id",
        owner,
        c.name,
        c.conditioning,
        c.sha256,
        c.conditioned_by,
        c.clip_duration_ms
    )
    .fetch_one(db)
    .await?)
}

pub async fn rename(db: impl PgExecutor<'_>, owner: i64, id: i64, name: &str) -> AppResult<bool> {
    let r = sqlx::query!(
        "UPDATE voices SET name = $3, updated_at = now() WHERE id = $1 AND owner_id = $2 AND kind = 'cloned'",
        id,
        owner,
        name
    )
    .execute(db)
    .await?;
    Ok(r.rows_affected() == 1)
}

/// In one transaction: move the clone's personas to the fallback preset, then hard-delete it.
pub async fn delete_clone(tx: &mut PgConnection, owner: i64, id: i64) -> AppResult<bool> {
    let fallback = sqlx::query_scalar!("SELECT id FROM voices WHERE is_fallback")
        .fetch_one(&mut *tx)
        .await?;
    sqlx::query!(
        "UPDATE personas SET voice_id = $2, updated_at = now()
         WHERE voice_id = $1 AND EXISTS (SELECT 1 FROM voices WHERE id = $1 AND owner_id = $3 AND kind = 'cloned')",
        id,
        fallback,
        owner
    )
    .execute(&mut *tx)
    .await?;
    let r = sqlx::query!("DELETE FROM voices WHERE id = $1 AND owner_id = $2 AND kind = 'cloned'", id, owner)
        .execute(&mut *tx)
        .await?;
    Ok(r.rows_affected() == 1)
}
