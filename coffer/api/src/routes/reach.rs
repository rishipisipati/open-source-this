//! Reach map: summary, trace, preview.

use std::collections::HashMap;

use axum::extract::State;
use serde::Deserialize;
use utoipa::IntoParams;
use uuid::Uuid;

use super::items::traversable;
use super::meta::principal_ref;
use super::*;
use crate::auth::Ctx;
use crate::dto::{
    Change, ItemRefKind, NamedRef, PreviewBlocked, PreviewRequest, ReachPreview, ReachSummary, Trace, TraceCounts, TraceFile,
};
use crate::error::Problem;
use crate::extract::{Json, Query};

/// Admins may query any principal; others themselves (and agents they own).
fn authorize_subject(snap: &Snapshot, ctx: &Ctx, principal: Uuid) -> ApiResult<()> {
    if ctx.is_admin() || principal == ctx.subject_id() {
        return Ok(());
    }
    if snap.principals.get(&principal).is_some_and(|p| p.owner == Some(ctx.subject_id())) {
        return Ok(());
    }
    Err(ApiError::Forbidden("You can only view your own reach.".into()))
}

fn level_breadcrumb(snap: &Snapshot, f: u32) -> Vec<NamedRef> {
    let mut out = Vec::new();
    let mut cur = Some(f);
    while let Some(i) = cur {
        let fo = &snap.folders[i as usize];
        if fo.parent.is_none() {
            break;
        }
        out.push(NamedRef { id: fo.id, name: fo.name.clone() });
        cur = fo.parent;
    }
    out.reverse();
    out
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SummaryQuery {
    pub principal_id: Uuid,
    pub folder_id: Option<Uuid>,
}

#[utoipa::path(get, path = "/reach/summary", operation_id = "getReachSummary", params(SummaryQuery),
    responses((status = 200, body = ReachSummary), (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn get_reach_summary(State(state): State<AppState>, ctx: Ctx, Query(q): Query<SummaryQuery>) -> ApiResult<axum::Json<ReachSummary>> {
    let snap = Snapshot::load(&state.db, &[]).await?;
    authorize_subject(&snap, &ctx, q.principal_id)?;
    let s = subject(&snap, q.principal_id)?;
    let level = match q.folder_id {
        Some(id) => Some(*snap.folder_idx.get(&id).ok_or(ApiError::NotFound)?),
        None => None,
    };
    let (trav, ev) = traversable(&snap, &s);
    let limited = !ctx.is_admin();
    if limited && level.is_some_and(|f| !trav[f as usize]) {
        return Err(ApiError::NotFound);
    }
    let st = snap.stats(&ev, snap.level_cells(level));
    let tiles = snap
        .tiles(&ev, level)
        .into_iter()
        .filter(|(t, _)| !limited || snap.folder_idx.get(&t.folder_id).is_some_and(|&f| trav[f as usize]))
        .map(|(t, _)| t)
        .collect();
    let (exposures_count, exposures) = snap.exposures(&s, &ev, level);
    Ok(axum::Json(ReachSummary {
        principal: principal_ref(&snap, q.principal_id).ok_or(ApiError::NotFound)?,
        folder: level.map(|f| snap.item_ref(snap.folders[f as usize].id)),
        breadcrumb: level.map(|f| level_breadcrumb(&snap, f)).unwrap_or_default(),
        totals: snap.totals(&st),
        tiles,
        exposures_count,
        exposures,
    }))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TraceQuery {
    pub principal_id: Uuid,
    pub item_id: Uuid,
    /// For a folder, also return up to N of its files (0-50).
    pub files: Option<i64>,
}

#[utoipa::path(get, path = "/reach/trace", operation_id = "getReachTrace", params(TraceQuery),
    responses((status = 200, body = Trace), (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn get_reach_trace(State(state): State<AppState>, ctx: Ctx, Query(q): Query<TraceQuery>) -> ApiResult<axum::Json<Trace>> {
    let n_files = q.files.unwrap_or(0);
    if !(0..=50).contains(&n_files) {
        return Err(ApiError::validation("files must be between 0 and 50."));
    }
    let item = fetch_item(&state.db, q.item_id).await?.ok_or(ApiError::NotFound)?;
    let snap = Snapshot::load(&state.db, &[item.id]).await?;
    authorize_subject(&snap, &ctx, q.principal_id)?;
    let t = target_for(&snap, &item).ok_or(ApiError::NotFound)?;
    // Non-admins may only trace items the caller actually reaches: a grant on a
    // label-blocked item must not leak its path, steps or file names.
    let me = if ctx.is_admin() {
        None
    } else {
        let me = subject(&snap, ctx.subject_id())?;
        if snap.item_dec(&me, t).effective_role().is_none() {
            return Err(ApiError::NotFound);
        }
        Some(me)
    };
    let s = subject(&snap, q.principal_id)?;
    let path = path_of(&snap, &item, t);
    let (steps, result) = snap.trace(&s, t, &path);
    let mut counts = None;
    let mut files = Vec::new();
    if item.kind == ItemKind::Folder {
        let ev = snap.evaluate(&s);
        let st = snap.stats(&ev, snap.subtree_cells(t.folder));
        counts = Some(TraceCounts { reached_files: st.reached as i64, total_files: st.total as i64 });
        if n_files > 0 {
            let rows = sqlx::query!(
                r#"SELECT id, name, label AS "label: Label" FROM items
                   WHERE parent_id = $1 AND kind = 'file' AND deleted_at IS NULL ORDER BY lower(name), id LIMIT $2"#,
                item.id,
                n_files
            )
            .fetch_all(&state.db)
            .await?;
            for r in rows {
                let ft = Target { folder: t.folder, file: Some((r.id, r.label)) };
                if let Some(me) = &me {
                    if snap.item_dec(me, ft).effective_role().is_none() {
                        continue;
                    }
                }
                let d = snap.item_dec(&s, ft);
                let dd = snap.decision_dto(&d, snap.target_label(ft));
                files.push(TraceFile { id: r.id, name: r.name, reached: dd.reached, role: dd.role, blocked: dd.blocked });
            }
        }
    }
    Ok(axum::Json(Trace {
        principal: principal_ref(&snap, q.principal_id).ok_or(ApiError::NotFound)?,
        item: ItemRefKind { id: item.id, path, kind: item.kind, label: snap.target_label(t) },
        counts,
        steps,
        result,
        files,
    }))
}

fn require_manager_on(snap: &Snapshot, me: &crate::engine::Subject, item: Uuid) -> ApiResult<()> {
    let t = snap.target_of(item).ok_or(ApiError::NotFound)?;
    let d = snap.item_dec(me, t);
    if d.role.is_none() {
        return Err(ApiError::NotFound);
    }
    if d.effective_role() < Some(Role::Manager) {
        return Err(ApiError::Forbidden("Previewing this change needs Manager on the item.".into()));
    }
    Ok(())
}

#[utoipa::path(post, path = "/reach/preview", operation_id = "previewReachChange", request_body = PreviewRequest,
    responses((status = 200, body = ReachPreview), (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn preview_reach_change(State(state): State<AppState>, ctx: Ctx, Json(body): Json<PreviewRequest>) -> ApiResult<axum::Json<ReachPreview>> {
    if body.changes.is_empty() || body.changes.len() > 12 {
        return Err(ApiError::validation("Send 1 to 12 changes."));
    }
    let split: Vec<Uuid> = body
        .changes
        .iter()
        .filter_map(|c| match c {
            Change::GrantAdd { item_id, .. } | Change::ItemLabel { item_id, .. } => Some(*item_id),
            _ => None,
        })
        .collect();
    let snap = Snapshot::load(&state.db, &split).await?;
    let me = subject(&snap, ctx.subject_id())?;
    for c in &body.changes {
        match c {
            Change::GrantAdd { item_id, .. } | Change::ItemLabel { item_id, .. } => require_manager_on(&snap, &me, *item_id)?,
            Change::GrantRemove { grant_id } => {
                let g = snap.grants.iter().find(|g| g.id == *grant_id).ok_or(ApiError::NotFound)?;
                require_manager_on(&snap, &me, g.item)?;
            }
            Change::LabelRule { .. } => ctx.require_admin()?,
        }
    }
    let map = match &body.map {
        Some(m) => {
            authorize_subject(&snap, &ctx, m.principal_id)?;
            snap.subject(m.principal_id).ok_or(ApiError::NotFound)?;
            let level = match m.folder_id {
                Some(f) => Some(*snap.folder_idx.get(&f).ok_or(ApiError::NotFound)?),
                None => None,
            };
            Some((m.principal_id, level))
        }
        None => None,
    };
    let calc = snap.preview(&body.changes, map)?;

    // Sample paths: single-file cells by name; bucket cells resolved with one read query.
    let mut wanted: Vec<usize> = Vec::new();
    wanted.extend(&calc.sample_gained);
    wanted.extend(&calc.sample_lost);
    for b in &calc.blocked {
        wanted.extend(&b.3);
    }
    let mut fids = Vec::new();
    let mut owns = Vec::new();
    let mut ords = Vec::new();
    for &ci in &wanted {
        let c = &snap.cells[ci];
        if c.file.is_none() {
            fids.push(snap.folders[c.folder as usize].id);
            owns.push(label_key(c.own).to_string());
            ords.push(ci as i32);
        }
    }
    let names: HashMap<usize, String> = sqlx::query!(
        r#"SELECT c.ord AS "ord!", x.name AS "name?"
           FROM unnest($1::uuid[], $2::text[], $3::int4[]) AS c(fid, own, ord)
           LEFT JOIN LATERAL (
               SELECT name FROM items
               WHERE parent_id = c.fid AND kind = 'file' AND deleted_at IS NULL AND coalesce(label::text, '') = c.own
               ORDER BY lower(name) LIMIT 1) x ON true"#,
        &fids,
        &owns,
        &ords
    )
    .fetch_all(&state.db)
    .await?
    .into_iter()
    .filter_map(|r| Some((r.ord as usize, r.name?)))
    .collect();
    let dedupe = |v: Vec<String>| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for p in v {
            if !out.contains(&p) {
                out.push(p);
            }
        }
        out
    };
    let sample = |ci: usize| -> Option<String> {
        let c = &snap.cells[ci];
        match c.file {
            Some(fid) => snap.item_path(fid),
            None => names.get(&ci).map(|n| crate::util::child_path(&snap.folders[c.folder as usize].path, n)),
        }
    };
    let blocked = calc
        .blocked
        .iter()
        .map(|(r, l, n, cells)| PreviewBlocked {
            reason: *r,
            label: *l,
            count: *n as i64,
            detail: r.detail(*l),
            sample_paths: dedupe(cells.iter().filter_map(|&c| sample(c)).collect()),
        })
        .collect();
    Ok(axum::Json(ReachPreview {
        policy_version: snap.policy_version,
        files_gained: calc.files_gained,
        files_lost: calc.files_lost,
        already_reachable: calc.already_reachable as i64,
        blocked,
        principals_affected: calc.principals,
        per_change: calc.per_change,
        links_newly_blocked: calc.links_newly_blocked,
        links_newly_unblocked: calc.links_newly_unblocked,
        sample_gained: dedupe(calc.sample_gained.iter().filter_map(|&c| sample(c)).collect()),
        sample_lost: dedupe(calc.sample_lost.iter().filter_map(|&c| sample(c)).collect()),
        tile_deltas: calc.tile_deltas,
    }))
}
