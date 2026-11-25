//! Instances (coded bars) and their labels.

use std::collections::HashMap;

use sqlx::{PgConnection, PgExecutor};

use crate::domain::windowing::Range;
use crate::error::AppResult;
use crate::model::{Instance, InstanceLabel};

#[derive(Debug, Clone)]
pub struct InstRow {
    pub id: i64,
    pub match_id: i64,
    pub button_id: i64,
    pub code_name: String,
    pub color_token: String,
    pub toggle: bool,
    pub exclusive_group: Option<String>,
    pub t_ms: i64,
    pub start_ms: i64,
    pub end_ms: Option<i64>,
    pub notes: String,
}

/// Rows of a match, ordered by start; optional filters (buttons, overlap with [from, to)).
pub async fn rows(
    db: impl PgExecutor<'_>,
    match_id: i64,
    buttons: Option<&[i64]>,
    from_ms: Option<i64>,
    to_ms: Option<i64>,
) -> AppResult<Vec<InstRow>> {
    Ok(sqlx::query_as!(
        InstRow,
        r#"SELECT i.id, i.match_id, i.button_id, b.name AS code_name, b.color_token, i.toggle, i.exclusive_group,
                  i.t_ms, i.start_ms, i.end_ms, i.notes
           FROM instances i JOIN buttons b ON b.id = i.button_id
           WHERE i.match_id = $1
             AND ($2::int8[] IS NULL OR i.button_id = ANY($2))
             AND ($3::int8 IS NULL OR i.end_ms IS NULL OR i.end_ms > $3)
             AND ($4::int8 IS NULL OR i.start_ms < $4)
           ORDER BY i.start_ms, i.id"#,
        match_id,
        buttons,
        from_ms,
        to_ms
    )
    .fetch_all(db)
    .await?)
}

pub async fn rows_by_ids(db: impl PgExecutor<'_>, ids: &[i64]) -> AppResult<Vec<InstRow>> {
    Ok(sqlx::query_as!(
        InstRow,
        r#"SELECT i.id, i.match_id, i.button_id, b.name AS code_name, b.color_token, i.toggle, i.exclusive_group,
                  i.t_ms, i.start_ms, i.end_ms, i.notes
           FROM instances i JOIN buttons b ON b.id = i.button_id
           WHERE i.id = ANY($1) ORDER BY i.start_ms, i.id"#,
        ids
    )
    .fetch_all(db)
    .await?)
}

/// Labels per instance (group order, then label order).
pub async fn labels(db: impl PgExecutor<'_>, instance_ids: &[i64]) -> AppResult<HashMap<i64, Vec<InstanceLabel>>> {
    let rows = sqlx::query!(
        r#"SELECT il.instance_id, b.id, b.name, g.id AS group_id, g.name AS group_name
           FROM instance_labels il
           JOIN buttons b ON b.id = il.label_id
           JOIN label_groups g ON g.id = il.label_group_id
           WHERE il.instance_id = ANY($1)
           ORDER BY g.position, g.id, b.position, b.id"#,
        instance_ids
    )
    .fetch_all(db)
    .await?;
    let mut out: HashMap<i64, Vec<InstanceLabel>> = HashMap::new();
    for r in rows {
        out.entry(r.instance_id).or_default().push(InstanceLabel { id: r.id, name: r.name, group_id: r.group_id, group_name: r.group_name });
    }
    Ok(out)
}

pub fn to_dto(r: InstRow, labels: &mut HashMap<i64, Vec<InstanceLabel>>) -> Instance {
    Instance {
        id: r.id,
        match_id: r.match_id,
        button_id: r.button_id,
        code_name: r.code_name,
        color_token: r.color_token,
        kind: if r.toggle { "toggle" } else { "instance" },
        t_ms: r.t_ms,
        start_ms: r.start_ms,
        end_ms: r.end_ms,
        labels: labels.remove(&r.id).unwrap_or_default(),
        notes: r.notes,
    }
}

/// Rows -> DTOs with labels (one extra query).
pub async fn with_labels(conn: &mut PgConnection, rows: Vec<InstRow>) -> AppResult<Vec<Instance>> {
    let ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
    let mut l = labels(&mut *conn, &ids).await?;
    Ok(rows.into_iter().map(|r| to_dto(r, &mut l)).collect())
}

pub async fn load(conn: &mut PgConnection, ids: &[i64]) -> AppResult<Vec<Instance>> {
    let rows = rows_by_ids(&mut *conn, ids).await?;
    with_labels(conn, rows).await
}

/// Other ranges of an exclusive group in a match.
pub async fn group_ranges(db: impl PgExecutor<'_>, match_id: i64, group: &str, exclude: Option<i64>) -> AppResult<Vec<Range>> {
    let rows = sqlx::query!(
        r#"SELECT id, start_ms, end_ms FROM instances
           WHERE match_id = $1 AND exclusive_group = $2 AND ($3::int8 IS NULL OR id <> $3)
           ORDER BY start_ms"#,
        match_id,
        group,
        exclude
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| Range { id: r.id, start_ms: r.start_ms, end_ms: r.end_ms }).collect())
}

/// The running toggle of a button in a match: (id, start_ms).
pub async fn open_toggle(db: impl PgExecutor<'_>, match_id: i64, button_id: i64) -> AppResult<Option<(i64, i64)>> {
    let r = sqlx::query!("SELECT id, start_ms FROM instances WHERE match_id = $1 AND button_id = $2 AND end_ms IS NULL", match_id, button_id)
        .fetch_optional(db)
        .await?;
    Ok(r.map(|r| (r.id, r.start_ms)))
}

pub async fn most_recent(db: impl PgExecutor<'_>, match_id: i64) -> AppResult<Option<i64>> {
    Ok(sqlx::query_scalar!(r#"SELECT max(id) AS "id" FROM instances WHERE match_id = $1"#, match_id)
        .fetch_one(db)
        .await?)
}

pub struct NewInstance<'a> {
    pub match_id: i64,
    pub button_id: i64,
    pub toggle: bool,
    pub exclusive_group: Option<&'a str>,
    pub t_ms: i64,
    pub start_ms: i64,
    pub end_ms: Option<i64>,
    pub notes: &'a str,
}

pub async fn insert(db: impl PgExecutor<'_>, n: &NewInstance<'_>) -> AppResult<i64> {
    Ok(sqlx::query_scalar!(
        r#"INSERT INTO instances (match_id, button_id, toggle, exclusive_group, t_ms, start_ms, end_ms, notes)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING id"#,
        n.match_id,
        n.button_id,
        n.toggle,
        n.exclusive_group,
        n.t_ms,
        n.start_ms,
        n.end_ms,
        n.notes
    )
    .fetch_one(db)
    .await?)
}

pub async fn set_range(db: impl PgExecutor<'_>, id: i64, start_ms: i64, end_ms: Option<i64>) -> AppResult<()> {
    sqlx::query!("UPDATE instances SET start_ms = $2, end_ms = $3 WHERE id = $1", id, start_ms, end_ms)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn set_notes(db: impl PgExecutor<'_>, id: i64, notes: &str) -> AppResult<()> {
    sqlx::query!("UPDATE instances SET notes = $2 WHERE id = $1", id, notes).execute(db).await?;
    Ok(())
}

/// Replace an instance's labels: (label id, group id) pairs, one bulk insert.
pub async fn set_labels(conn: &mut PgConnection, id: i64, labels: &[(i64, i64)]) -> AppResult<()> {
    sqlx::query!("DELETE FROM instance_labels WHERE instance_id = $1", id).execute(&mut *conn).await?;
    let (lids, gids): (Vec<i64>, Vec<i64>) = labels.iter().copied().unzip();
    sqlx::query!(
        "INSERT INTO instance_labels (instance_id, label_id, label_group_id) SELECT $1, * FROM UNNEST($2::int8[], $3::int8[])",
        id,
        &lids,
        &gids
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// (label id, group id) on one instance.
pub async fn label_refs(db: impl PgExecutor<'_>, id: i64) -> AppResult<Vec<(i64, i64)>> {
    let rows = sqlx::query!("SELECT label_id, label_group_id FROM instance_labels WHERE instance_id = $1", id)
        .fetch_all(db)
        .await?;
    Ok(rows.into_iter().map(|r| (r.label_id, r.label_group_id)).collect())
}

pub async fn delete(db: impl PgExecutor<'_>, id: i64) -> AppResult<bool> {
    Ok(sqlx::query!("DELETE FROM instances WHERE id = $1", id).execute(db).await?.rows_affected() == 1)
}

/// Shrink to a new footage duration (updates + deletes computed by domain::windowing).
pub async fn apply_clamp(conn: &mut PgConnection, updates: &[(i64, i64, Option<i64>)], deletes: &[i64]) -> AppResult<()> {
    sqlx::query!("DELETE FROM instances WHERE id = ANY($1)", deletes).execute(&mut *conn).await?;
    let ids: Vec<i64> = updates.iter().map(|u| u.0).collect();
    let starts: Vec<i64> = updates.iter().map(|u| u.1).collect();
    let ends: Vec<Option<i64>> = updates.iter().map(|u| u.2).collect();
    sqlx::query!(
        r#"UPDATE instances i SET start_ms = u.s, end_ms = u.e, t_ms = LEAST(i.t_ms, COALESCE(u.e, i.t_ms))
           FROM UNNEST($1::int8[], $2::int8[], $3::int8[]) AS u(id, s, e) WHERE i.id = u.id"#,
        &ids,
        &starts,
        &ends as &[Option<i64>]
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Instance location for ownership checks: (match id, button id).
pub async fn owner(db: impl PgExecutor<'_>, id: i64) -> AppResult<Option<i64>> {
    Ok(sqlx::query_scalar!("SELECT match_id FROM instances WHERE id = $1", id).fetch_optional(db).await?)
}

#[derive(Debug, Clone)]
pub struct ScoredRow {
    pub id: i64,
    pub button_id: i64,
    pub code_name: String,
    pub t_ms: i64,
    pub sim_event: String,
}

/// Instances whose button is scored against a sim event.
pub async fn scored(db: impl PgExecutor<'_>, match_id: i64) -> AppResult<Vec<ScoredRow>> {
    Ok(sqlx::query_as!(
        ScoredRow,
        r#"SELECT i.id, i.button_id, b.name AS code_name, i.t_ms, b.sim_event AS "sim_event!"
           FROM instances i JOIN buttons b ON b.id = i.button_id
           WHERE i.match_id = $1 AND b.sim_event IS NOT NULL ORDER BY i.t_ms, i.id"#,
        match_id
    )
    .fetch_all(db)
    .await?)
}

/// sim_event values of a window's live buttons.
pub async fn window_sim_events(db: impl PgExecutor<'_>, window_id: i64) -> AppResult<Vec<String>> {
    Ok(sqlx::query_scalar!(
        r#"SELECT DISTINCT sim_event AS "e!" FROM buttons WHERE code_window_id = $1 AND archived_at IS NULL AND sim_event IS NOT NULL"#,
        window_id
    )
    .fetch_all(db)
    .await?)
}
