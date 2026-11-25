//! Code windows: the document (buttons + label groups + labels). Buttons and groups are archived,
//! never deleted, so instances keep their code names. Batch writes use UNNEST.

use sqlx::{PgConnection, PgExecutor};

use crate::domain::codewin::Existing;
use crate::error::{AppError, AppResult};
use crate::model::{ButtonDoc, ButtonKind, CodeWindow, CodeWindowSummary, CodeWindowWrite, LabelDoc, LabelGroupDoc};

pub async fn list(db: impl PgExecutor<'_>) -> AppResult<Vec<CodeWindowSummary>> {
    Ok(sqlx::query_as!(
        CodeWindowSummary,
        r#"SELECT w.id, w.name, w.updated_at,
                  (SELECT COUNT(*) FROM buttons b WHERE b.code_window_id = w.id AND b.kind <> 'label' AND b.archived_at IS NULL) AS "button_count!",
                  (SELECT COUNT(*) FROM matches m WHERE m.code_window_id = w.id) AS "match_count!"
           FROM code_windows w WHERE w.archived_at IS NULL ORDER BY w.name, w.id"#
    )
    .fetch_all(db)
    .await?)
}

/// Is this a live (not archived) window?
pub async fn is_live(db: impl PgExecutor<'_>, id: i64) -> AppResult<bool> {
    Ok(sqlx::query_scalar!("SELECT id FROM code_windows WHERE id = $1 AND archived_at IS NULL", id)
        .fetch_optional(db)
        .await?
        .is_some())
}

/// The full document (archived windows stay readable so old sessions still render).
pub async fn get(conn: &mut PgConnection, id: i64) -> AppResult<Option<CodeWindow>> {
    let Some(w) = sqlx::query!("SELECT id, name, version FROM code_windows WHERE id = $1", id)
        .fetch_optional(&mut *conn)
        .await?
    else {
        return Ok(None);
    };
    let rows = sqlx::query!(
        r#"SELECT id, kind, name, hotkey, color_token, lead_ms, lag_ms, exclusive_group, sim_event, label_group_id
           FROM buttons WHERE code_window_id = $1 AND archived_at IS NULL ORDER BY position, id"#,
        id
    )
    .fetch_all(&mut *conn)
    .await?;
    let groups = sqlx::query!(
        "SELECT id, name FROM label_groups WHERE code_window_id = $1 AND archived_at IS NULL ORDER BY position, id",
        id
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut label_groups: Vec<LabelGroupDoc> =
        groups.into_iter().map(|g| LabelGroupDoc { id: Some(g.id), name: g.name, labels: Vec::new() }).collect();
    let mut buttons = Vec::new();
    for r in rows {
        if r.kind == "label" {
            if let Some(g) = label_groups.iter_mut().find(|g| g.id == r.label_group_id) {
                g.labels.push(LabelDoc { id: Some(r.id), name: r.name, hotkey: r.hotkey, color_token: r.color_token });
            }
        } else {
            buttons.push(ButtonDoc {
                id: Some(r.id),
                name: r.name,
                kind: if r.kind == "toggle" { ButtonKind::Toggle } else { ButtonKind::Instance },
                hotkey: r.hotkey,
                color_token: r.color_token,
                lead_ms: r.lead_ms,
                lag_ms: r.lag_ms,
                exclusive_group: r.exclusive_group,
                sim_event: r.sim_event,
            });
        }
    }
    Ok(Some(CodeWindow { id: w.id, name: w.name, version: w.version, buttons, label_groups }))
}

/// Ids currently live in a window (for document validation).
pub async fn existing(conn: &mut PgConnection, id: i64) -> AppResult<Existing> {
    let rows = sqlx::query!("SELECT id, kind, label_group_id FROM buttons WHERE code_window_id = $1 AND archived_at IS NULL", id)
        .fetch_all(&mut *conn)
        .await?;
    let groups = sqlx::query_scalar!("SELECT id FROM label_groups WHERE code_window_id = $1 AND archived_at IS NULL", id)
        .fetch_all(&mut *conn)
        .await?;
    let (labels, buttons): (Vec<_>, Vec<_>) = rows.into_iter().partition(|r| r.kind == "label");
    Ok(Existing {
        buttons: buttons.into_iter().map(|r| r.id).collect(),
        labels: labels.into_iter().filter_map(|r| Some((r.id, r.label_group_id?))).collect(),
        groups,
    })
}

pub async fn insert_window(db: impl PgExecutor<'_>, name: &str) -> AppResult<i64> {
    Ok(sqlx::query_scalar!("INSERT INTO code_windows (name) VALUES ($1) RETURNING id", name.trim())
        .fetch_one(db)
        .await?)
}

/// Write the document's buttons, groups and labels into window `id` (validated already).
/// Items with id are updated, without id inserted, live items missing from the doc archived.
pub async fn write_document(conn: &mut PgConnection, id: i64, doc: &CodeWindowWrite) -> AppResult<()> {
    let buttons = doc.buttons.as_deref().unwrap_or(&[]);
    let groups = doc.label_groups.as_deref().unwrap_or(&[]);

    // Archive what the document no longer lists; free every hotkey so swaps don't collide.
    let keep_buttons: Vec<i64> = buttons
        .iter()
        .filter_map(|b| b.id)
        .chain(groups.iter().flat_map(|g| g.labels.iter().filter_map(|l| l.id)))
        .collect();
    let keep_groups: Vec<i64> = groups.iter().filter_map(|g| g.id).collect();
    sqlx::query!(
        "UPDATE buttons SET archived_at = now(), hotkey = NULL WHERE code_window_id = $1 AND archived_at IS NULL AND id <> ALL($2)",
        id,
        &keep_buttons
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!("UPDATE buttons SET hotkey = NULL WHERE code_window_id = $1 AND archived_at IS NULL", id)
        .execute(&mut *conn)
        .await?;
    sqlx::query!(
        "UPDATE label_groups SET archived_at = now() WHERE code_window_id = $1 AND archived_at IS NULL AND id <> ALL($2)",
        id,
        &keep_groups
    )
    .execute(&mut *conn)
    .await?;

    // Groups: update existing, insert new; map position -> id.
    let (mut g_upd_id, mut g_upd_name, mut g_upd_pos) = (Vec::new(), Vec::new(), Vec::new());
    let (mut g_new_name, mut g_new_pos) = (Vec::new(), Vec::new());
    for (i, g) in groups.iter().enumerate() {
        match g.id {
            Some(gid) => {
                g_upd_id.push(gid);
                g_upd_name.push(g.name.trim().to_string());
                g_upd_pos.push(i as i32);
            }
            None => {
                g_new_name.push(g.name.trim().to_string());
                g_new_pos.push(i as i32);
            }
        }
    }
    sqlx::query!(
        r#"UPDATE label_groups g SET name = u.name, position = u.position
           FROM UNNEST($2::int8[], $3::text[], $4::int4[]) AS u(id, name, position)
           WHERE g.id = u.id AND g.code_window_id = $1"#,
        id,
        &g_upd_id,
        &g_upd_name,
        &g_upd_pos
    )
    .execute(&mut *conn)
    .await?;
    let inserted = sqlx::query!(
        r#"INSERT INTO label_groups (code_window_id, name, position)
           SELECT $1, * FROM UNNEST($2::text[], $3::int4[]) RETURNING id, position"#,
        id,
        &g_new_name,
        &g_new_pos
    )
    .fetch_all(&mut *conn)
    .await?;
    let group_id = |pos: usize| -> AppResult<i64> {
        if let Some(gid) = groups.get(pos).and_then(|g| g.id) {
            return Ok(gid);
        }
        inserted
            .iter()
            .find(|r| r.position == pos as i32)
            .map(|r| r.id)
            .ok_or_else(|| AppError::internal("label group insert lost a row"))
    };

    // Buttons and labels in one column set.
    #[derive(Default)]
    struct Cols {
        id: Vec<i64>,
        kind: Vec<String>,
        name: Vec<String>,
        hotkey: Vec<Option<String>>,
        color: Vec<String>,
        lead: Vec<i32>,
        lag: Vec<i32>,
        group: Vec<Option<String>>,
        event: Vec<Option<String>>,
        label_group: Vec<Option<i64>>,
        position: Vec<i32>,
    }
    let (mut upd, mut new) = (Cols::default(), Cols::default());
    let mut push = |id: Option<i64>, kind: &str, name: &str, hk: &Option<String>, color: &str, lead: i32, lag: i32, eg: &Option<String>, ev: &Option<String>, lg: Option<i64>, pos: usize| {
        let c = if id.is_some() { &mut upd } else { &mut new };
        c.id.push(id.unwrap_or(0));
        c.kind.push(kind.into());
        c.name.push(name.trim().into());
        c.hotkey.push(hk.clone());
        c.color.push(color.into());
        c.lead.push(lead);
        c.lag.push(lag);
        c.group.push(eg.clone());
        c.event.push(ev.clone());
        c.label_group.push(lg);
        c.position.push(pos as i32);
    };
    for (i, b) in buttons.iter().enumerate() {
        let (eg, ev) = match b.kind {
            ButtonKind::Toggle => (b.exclusive_group.clone(), None),
            ButtonKind::Instance => (None, b.sim_event.clone()),
        };
        push(b.id, b.kind.as_str(), &b.name, &b.hotkey, &b.color_token, b.lead_ms, b.lag_ms, &eg, &ev, None, i);
    }
    for (gi, g) in groups.iter().enumerate() {
        let gid = group_id(gi)?;
        for (li, l) in g.labels.iter().enumerate() {
            push(l.id, "label", &l.name, &l.hotkey, &l.color_token, 0, 0, &None, &None, Some(gid), li);
        }
    }
    // Kind and label group may change on update (the CHECKs keep them consistent).
    sqlx::query!(
        r#"UPDATE buttons b SET kind = u.kind, name = u.name, hotkey = u.hotkey, color_token = u.color,
                  lead_ms = u.lead, lag_ms = u.lag, exclusive_group = u.eg, sim_event = u.ev,
                  label_group_id = u.lg, position = u.position
           FROM UNNEST($2::int8[], $3::text[], $4::text[], $5::text[], $6::text[], $7::int4[], $8::int4[], $9::text[], $10::text[], $11::int8[], $12::int4[])
                AS u(id, kind, name, hotkey, color, lead, lag, eg, ev, lg, position)
           WHERE b.id = u.id AND b.code_window_id = $1"#,
        id,
        &upd.id,
        &upd.kind,
        &upd.name,
        &upd.hotkey as &[Option<String>],
        &upd.color,
        &upd.lead,
        &upd.lag,
        &upd.group as &[Option<String>],
        &upd.event as &[Option<String>],
        &upd.label_group as &[Option<i64>],
        &upd.position
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        r#"INSERT INTO buttons (code_window_id, kind, name, hotkey, color_token, lead_ms, lag_ms, exclusive_group, sim_event, label_group_id, position)
           SELECT $1, * FROM UNNEST($2::text[], $3::text[], $4::text[], $5::text[], $6::int4[], $7::int4[], $8::text[], $9::text[], $10::int8[], $11::int4[])"#,
        id,
        &new.kind,
        &new.name,
        &new.hotkey as &[Option<String>],
        &new.color,
        &new.lead,
        &new.lag,
        &new.group as &[Option<String>],
        &new.event as &[Option<String>],
        &new.label_group as &[Option<i64>],
        &new.position
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Lock a live window and return its version.
pub async fn lock_version(conn: &mut PgConnection, id: i64) -> AppResult<Option<i32>> {
    Ok(sqlx::query_scalar!("SELECT version FROM code_windows WHERE id = $1 AND archived_at IS NULL FOR UPDATE", id)
        .fetch_optional(&mut *conn)
        .await?)
}

pub async fn bump(db: impl PgExecutor<'_>, id: i64, name: &str) -> AppResult<()> {
    sqlx::query!("UPDATE code_windows SET name = $2, version = version + 1, updated_at = now() WHERE id = $1", id, name.trim())
        .execute(db)
        .await?;
    Ok(())
}

pub async fn archive(db: impl PgExecutor<'_>, id: i64) -> AppResult<bool> {
    let r = sqlx::query!("UPDATE code_windows SET archived_at = now(), updated_at = now() WHERE id = $1 AND archived_at IS NULL", id)
        .execute(db)
        .await?;
    Ok(r.rows_affected() == 1)
}

/// A button (any kind) with what windowing and labels need.
#[derive(Debug, Clone)]
pub struct ButtonRow {
    pub id: i64,
    pub code_window_id: i64,
    pub kind: String,
    pub name: String,
    pub lead_ms: i32,
    pub lag_ms: i32,
    pub exclusive_group: Option<String>,
    pub label_group_id: Option<i64>,
    pub archived: bool,
}

pub async fn button(db: impl PgExecutor<'_>, id: i64) -> AppResult<Option<ButtonRow>> {
    Ok(sqlx::query_as!(
        ButtonRow,
        r#"SELECT id, code_window_id, kind, name, lead_ms, lag_ms, exclusive_group, label_group_id,
                  (archived_at IS NOT NULL) AS "archived!"
           FROM buttons WHERE id = $1"#,
        id
    )
    .fetch_optional(db)
    .await?)
}

/// Live labels of a window among `ids`: (label id, group id).
pub async fn labels_in_window(db: impl PgExecutor<'_>, window_id: i64, ids: &[i64]) -> AppResult<Vec<(i64, i64)>> {
    let rows = sqlx::query!(
        r#"SELECT id, label_group_id AS "label_group_id!" FROM buttons
           WHERE code_window_id = $1 AND kind = 'label' AND archived_at IS NULL AND id = ANY($2)"#,
        window_id,
        ids
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.id, r.label_group_id)).collect())
}
