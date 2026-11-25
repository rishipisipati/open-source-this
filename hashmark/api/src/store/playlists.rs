//! Playlists and their ordered clips. Positions are dense (0..n-1); the unique constraint is
//! deferred so shifts and reorders rewrite positions in one transaction.

use sqlx::{PgConnection, PgExecutor};

use crate::error::AppResult;
use crate::model::PlaylistSummary;

pub async fn list(db: impl PgExecutor<'_>) -> AppResult<Vec<PlaylistSummary>> {
    Ok(sqlx::query_as!(
        PlaylistSummary,
        r#"SELECT p.id, p.name, p.updated_at, COUNT(pi.id) AS "clip_count!",
                  COALESCE(SUM(pi.end_ms - pi.start_ms), 0)::int8 AS "total_duration_ms!"
           FROM playlists p LEFT JOIN playlist_items pi ON pi.playlist_id = p.id
           GROUP BY p.id ORDER BY p.updated_at DESC, p.id DESC"#
    )
    .fetch_all(db)
    .await?)
}

#[derive(Debug)]
pub struct Head {
    pub id: i64,
    pub name: String,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

pub async fn head(db: impl PgExecutor<'_>, id: i64) -> AppResult<Option<Head>> {
    Ok(sqlx::query_as!(Head, "SELECT id, name, updated_at FROM playlists WHERE id = $1", id)
        .fetch_optional(db)
        .await?)
}

/// Lock the playlist for an item change.
pub async fn lock(conn: &mut PgConnection, id: i64) -> AppResult<bool> {
    Ok(sqlx::query_scalar!("SELECT id FROM playlists WHERE id = $1 FOR UPDATE", id)
        .fetch_optional(&mut *conn)
        .await?
        .is_some())
}

#[derive(Debug)]
pub struct ItemRow {
    pub id: i64,
    pub position: i32,
    pub instance_id: Option<i64>,
    pub match_id: i64,
    pub match_name: String,
    pub opponent: String,
    pub match_kind: String,
    pub video_file: Option<String>,
    pub title: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub telestration: Option<serde_json::Value>,
}

pub async fn items(db: impl PgExecutor<'_>, playlist_id: i64) -> AppResult<Vec<ItemRow>> {
    Ok(sqlx::query_as!(
        ItemRow,
        r#"SELECT pi.id, pi.position, pi.instance_id, pi.match_id, m.name AS match_name, m.opponent,
                  m.kind AS match_kind, m.video_file, pi.title, pi.start_ms, pi.end_ms, pi.telestration
           FROM playlist_items pi JOIN matches m ON m.id = pi.match_id
           WHERE pi.playlist_id = $1 ORDER BY pi.position"#,
        playlist_id
    )
    .fetch_all(db)
    .await?)
}

pub async fn insert(db: impl PgExecutor<'_>, name: &str, created_by: Option<i64>) -> AppResult<i64> {
    Ok(sqlx::query_scalar!("INSERT INTO playlists (name, created_by) VALUES ($1, $2) RETURNING id", name.trim(), created_by)
        .fetch_one(db)
        .await?)
}

pub async fn rename(db: impl PgExecutor<'_>, id: i64, name: &str) -> AppResult<bool> {
    Ok(sqlx::query!("UPDATE playlists SET name = $2, updated_at = now() WHERE id = $1", id, name.trim())
        .execute(db)
        .await?
        .rows_affected()
        == 1)
}

pub async fn touch(db: impl PgExecutor<'_>, id: i64) -> AppResult<()> {
    sqlx::query!("UPDATE playlists SET updated_at = now() WHERE id = $1", id).execute(db).await?;
    Ok(())
}

pub async fn delete(db: impl PgExecutor<'_>, id: i64) -> AppResult<bool> {
    Ok(sqlx::query!("DELETE FROM playlists WHERE id = $1", id).execute(db).await?.rows_affected() == 1)
}

pub async fn count(db: impl PgExecutor<'_>, id: i64) -> AppResult<i64> {
    Ok(sqlx::query_scalar!(r#"SELECT COUNT(*) AS "n!" FROM playlist_items WHERE playlist_id = $1"#, id)
        .fetch_one(db)
        .await?)
}

/// Clip columns for a bulk insert.
#[derive(Debug, Default)]
pub struct NewItems {
    pub instance_id: Vec<i64>,
    pub match_id: Vec<i64>,
    pub title: Vec<String>,
    pub start_ms: Vec<i64>,
    pub end_ms: Vec<i64>,
    pub telestration: Vec<Option<serde_json::Value>>,
}

/// Insert clips before index `at` (shifting later clips), one bulk insert.
pub async fn insert_items(conn: &mut PgConnection, playlist_id: i64, at: i32, n: &NewItems) -> AppResult<()> {
    let k = n.instance_id.len() as i32;
    sqlx::query!(
        "UPDATE playlist_items SET position = position + $3 WHERE playlist_id = $1 AND position >= $2",
        playlist_id,
        at,
        k
    )
    .execute(&mut *conn)
    .await?;
    let positions: Vec<i32> = (0..k).map(|i| at + i).collect();
    sqlx::query!(
        r#"INSERT INTO playlist_items (playlist_id, position, instance_id, match_id, title, start_ms, end_ms, telestration)
           SELECT $1, * FROM UNNEST($2::int4[], $3::int8[], $4::int8[], $5::text[], $6::int8[], $7::int8[], $8::jsonb[])"#,
        playlist_id,
        &positions,
        &n.instance_id,
        &n.match_id,
        &n.title,
        &n.start_ms,
        &n.end_ms,
        &n.telestration as &[Option<serde_json::Value>]
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

pub async fn item_ids(db: impl PgExecutor<'_>, playlist_id: i64) -> AppResult<Vec<i64>> {
    Ok(sqlx::query_scalar!("SELECT id FROM playlist_items WHERE playlist_id = $1 ORDER BY position", playlist_id)
        .fetch_all(db)
        .await?)
}

pub async fn reorder(db: impl PgExecutor<'_>, playlist_id: i64, ids: &[i64]) -> AppResult<()> {
    let positions: Vec<i32> = (0..ids.len() as i32).collect();
    sqlx::query!(
        r#"UPDATE playlist_items pi SET position = u.position
           FROM UNNEST($2::int8[], $3::int4[]) AS u(id, position)
           WHERE pi.id = u.id AND pi.playlist_id = $1"#,
        playlist_id,
        ids,
        &positions
    )
    .execute(db)
    .await?;
    Ok(())
}

#[derive(Debug)]
pub struct ItemHead {
    pub playlist_id: i64,
    pub position: i32,
    pub start_ms: i64,
    pub end_ms: i64,
}

pub async fn item_head(db: impl PgExecutor<'_>, item_id: i64) -> AppResult<Option<ItemHead>> {
    Ok(sqlx::query_as!(ItemHead, "SELECT playlist_id, position, start_ms, end_ms FROM playlist_items WHERE id = $1", item_id)
        .fetch_optional(db)
        .await?)
}

pub async fn update_item(
    db: impl PgExecutor<'_>,
    item_id: i64,
    start_ms: i64,
    end_ms: i64,
    title: Option<&str>,
    set_tele: bool,
    tele: Option<serde_json::Value>,
) -> AppResult<()> {
    sqlx::query!(
        r#"UPDATE playlist_items SET start_ms = $2, end_ms = $3, title = COALESCE($4, title),
                  telestration = CASE WHEN $5 THEN $6 ELSE telestration END
           WHERE id = $1"#,
        item_id,
        start_ms,
        end_ms,
        title,
        set_tele,
        tele
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Remove a clip and close the gap.
pub async fn delete_item(conn: &mut PgConnection, item_id: i64, playlist_id: i64, position: i32) -> AppResult<()> {
    sqlx::query!("DELETE FROM playlist_items WHERE id = $1", item_id).execute(&mut *conn).await?;
    sqlx::query!(
        "UPDATE playlist_items SET position = position - 1 WHERE playlist_id = $1 AND position > $2",
        playlist_id,
        position
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}
