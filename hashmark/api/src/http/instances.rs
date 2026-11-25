//! Live coding: timeline list, button press, trim/label/notes, delete; matrix and sorter.

use std::collections::HashMap;

use axum::extract::{Path, State};
use axum::http::{StatusCode, Uri};
use axum::Json;
use sqlx::PgConnection;

use super::auth::CurrentUser;
use super::matches::load;
use super::params::{check, pairs, text, window_err};
use super::{path_id, ApiJson, AppState};
use crate::domain::windowing::{self, LabelAction, LabelRef};
use crate::domain::{matrix, sorter};
use crate::error::{AppError, AppResult};
use crate::model::{
    Instance, InstanceChange, InstancePatch, Matrix, MatrixCell, MatrixRow, PressRequest, SorterJoin, SorterQuery, SorterRef, SorterResult,
    Tally,
};
use crate::store::code_windows::{self, ButtonRow};
use crate::store::{instances, matches};

const MAX_INSTANCES: i64 = 5000;

pub async fn list(State(st): State<AppState>, _me: CurrentUser, Path(raw): Path<String>, uri: Uri) -> AppResult<Json<Vec<Instance>>> {
    let m = load(&st, &raw).await?;
    let mut buttons: Vec<i64> = Vec::new();
    let (mut from, mut to) = (None, None);
    let mut errs = Vec::new();
    for (k, v) in pairs(&uri)? {
        let n = v.parse::<i64>().ok();
        match k.as_str() {
            "button_id" | "button_id[]" => match n.filter(|n| *n >= 1) {
                Some(n) => buttons.push(n),
                None => errs.push(("button_id".to_string(), "Must be a positive integer.".to_string())),
            },
            "from_ms" | "to_ms" => match n.filter(|n| *n >= 0) {
                Some(n) if k == "from_ms" => from = Some(n),
                Some(n) => to = Some(n),
                None => errs.push((k.clone(), "Must be 0 or more milliseconds.".to_string())),
            },
            _ => {}
        }
    }
    check(errs)?;
    let filter = (!buttons.is_empty()).then_some(buttons.as_slice());
    let mut conn = st.pool.acquire().await?;
    let rows = instances::rows(&mut *conn, m.id, filter, from, to).await?;
    Ok(Json(instances::with_labels(&mut conn, rows).await?))
}

/// Labels in the match's window: validated (label, group) pairs, one per group.
async fn resolve_labels(conn: &mut PgConnection, window: Option<i64>, ids: &[i64], field: &str) -> AppResult<Vec<LabelRef>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let Some(w) = window else {
        return Err(AppError::field(field, "This session has no code window."));
    };
    let found = code_windows::labels_in_window(&mut *conn, w, ids).await?;
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        match found.iter().find(|l| l.0 == *id) {
            Some(l) => out.push(*l),
            None => return Err(AppError::field(field, format!("Label {id} is not in this session's code window."))),
        }
    }
    windowing::check_label_set(&out).map_err(|m| AppError::field(field, m))?;
    Ok(out)
}

fn change(action: &'static str, adjusted: bool, primary_id: i64, instances: Vec<Instance>) -> Json<InstanceChange> {
    let mut instances = instances;
    // Primary first, then any toggles the server ended.
    instances.sort_by_key(|i| i.id != primary_id);
    Json(InstanceChange { action, adjusted, primary_id, instances })
}

pub async fn press(State(st): State<AppState>, _me: CurrentUser, Path(raw): Path<String>, ApiJson(b): ApiJson<PressRequest>) -> AppResult<Json<InstanceChange>> {
    let match_id = path_id(&raw, "Session")?;
    let mut errs = Vec::new();
    if let Some(n) = &b.notes {
        text(&mut errs, "notes", n, 0, 2000);
    }
    for (f, v) in [("t_ms", b.t_ms), ("start_ms", b.start_ms), ("end_ms", b.end_ms)] {
        if v.is_some_and(|v| v < 0) {
            errs.push((f.into(), "Must be 0 or more milliseconds.".into()));
        }
    }
    let manual = match (b.t_ms, b.start_ms, b.end_ms) {
        (Some(_), None, None) => false,
        (None, Some(_), Some(_)) => true,
        _ => {
            errs.push(("t_ms".into(), "Send either t_ms, or start_ms and end_ms.".into()));
            false
        }
    };
    check(errs)?;
    let mut tx = st.pool.begin().await?;
    let m = matches::lock(&mut tx, match_id).await?.ok_or_else(|| AppError::NotFound(format!("Session {match_id} does not exist.")))?;
    if instances_count(&m) >= MAX_INSTANCES {
        return Err(AppError::field("button_id", format!("A session holds at most {MAX_INSTANCES} instances.")));
    }
    let button = code_windows::button(&mut *tx, b.button_id).await?;
    let Some(button) = button.filter(|x| !x.archived && Some(x.code_window_id) == m.code_window_id) else {
        return Err(AppError::field("button_id", "That button is not in this session's code window."));
    };
    let duration = m.duration_ms;
    let notes = b.notes.as_deref().unwrap_or("").trim();
    let res = if button.kind == "label" {
        if manual {
            return Err(AppError::field("start_ms", "Label buttons take t_ms only."));
        }
        press_label(&mut tx, &m, &button, b.target_instance_id).await?
    } else if manual {
        let (start, end) = (b.start_ms.unwrap_or(0), b.end_ms.unwrap_or(0));
        let labels = resolve_labels(&mut tx, m.code_window_id, b.label_ids.as_deref().unwrap_or(&[]), "label_ids").await?;
        let toggle = button.kind == "toggle";
        let neighbours = match (&button.exclusive_group, toggle) {
            (Some(g), true) => instances::group_ranges(&mut *tx, m.id, g, None).await?,
            _ => Vec::new(),
        };
        let n = windowing::normalise_range(start, Some(end), duration, &neighbours).map_err(window_err)?;
        let end_ms = n.end_ms.unwrap_or(n.start_ms + windowing::MIN_LEN_MS);
        let t = if toggle { n.start_ms } else { (n.start_ms + i64::from(button.lead_ms)).min(end_ms) };
        let id = insert(&mut tx, &m, &button, t, n.start_ms, n.end_ms, notes).await?;
        instances::set_labels(&mut tx, id, &labels).await?;
        ("created", n.adjusted, id, vec![id])
    } else {
        let (t, t_adj) = windowing::clamp_t(b.t_ms.unwrap_or(0), duration);
        if button.kind == "instance" {
            let n = windowing::press_window(t, i64::from(button.lead_ms), i64::from(button.lag_ms), duration);
            let id = insert(&mut tx, &m, &button, t, n.start_ms, n.end_ms, notes).await?;
            ("created", n.adjusted || t_adj, id, vec![id])
        } else if let Some((open_id, start)) = instances::open_toggle(&mut *tx, m.id, button.id).await? {
            let n = windowing::stop_toggle(start, t, duration);
            instances::set_range(&mut *tx, open_id, start, n.end_ms).await?;
            ("stopped", n.adjusted || t_adj, open_id, vec![open_id])
        } else {
            let group = match &button.exclusive_group {
                Some(g) => instances::group_ranges(&mut *tx, m.id, g, None).await?,
                None => Vec::new(),
            };
            let ts = windowing::start_toggle(t, duration, &group).map_err(window_err)?;
            let mut ids = Vec::new();
            for (sid, end) in &ts.closed {
                let start = group.iter().find(|r| r.id == *sid).map_or(0, |r| r.start_ms);
                instances::set_range(&mut *tx, *sid, start, Some(*end)).await?;
                ids.push(*sid);
            }
            let id = insert(&mut tx, &m, &button, ts.start.start_ms, ts.start.start_ms, None, notes).await?;
            ids.insert(0, id);
            ("started", ts.start.adjusted || t_adj, id, ids)
        }
    };
    let (action, adjusted, primary, ids) = res;
    let out = instances::load(&mut tx, &ids).await?;
    tx.commit().await?;
    Ok(change(action, adjusted, primary, out))
}

fn instances_count(m: &matches::MatchRow) -> i64 {
    m.instance_count
}

async fn insert(conn: &mut PgConnection, m: &matches::MatchRow, b: &ButtonRow, t: i64, start: i64, end: Option<i64>, notes: &str) -> AppResult<i64> {
    let toggle = b.kind == "toggle";
    instances::insert(
        &mut *conn,
        &instances::NewInstance {
            match_id: m.id,
            button_id: b.id,
            toggle,
            exclusive_group: if toggle { b.exclusive_group.as_deref() } else { None },
            t_ms: t,
            start_ms: start,
            end_ms: end,
            notes,
        },
    )
    .await
}

type Outcome = (&'static str, bool, i64, Vec<i64>);

async fn press_label(conn: &mut PgConnection, m: &matches::MatchRow, label: &ButtonRow, target: Option<i64>) -> AppResult<Outcome> {
    let target = match target {
        Some(t) => {
            if instances::owner(&mut *conn, t).await? != Some(m.id) {
                return Err(AppError::field("target_instance_id", "That instance is not in this session."));
            }
            t
        }
        None => instances::most_recent(&mut *conn, m.id)
            .await?
            .ok_or_else(|| AppError::conflict("nothing-to-label", "Nothing to label", "Code an instance first, then press a label."))?,
    };
    let group = label.label_group_id.ok_or_else(|| AppError::internal("label without group"))?;
    let current = instances::label_refs(&mut *conn, target).await?;
    let (next, action) = windowing::attach_label(&current, (label.id, group));
    instances::set_labels(conn, target, &next).await?;
    let a = if action == LabelAction::Labelled { "labelled" } else { "unlabelled" };
    Ok((a, false, target, vec![target]))
}

pub async fn patch(State(st): State<AppState>, _me: CurrentUser, Path(raw): Path<String>, ApiJson(b): ApiJson<InstancePatch>) -> AppResult<Json<InstanceChange>> {
    let id = path_id(&raw, "Instance")?;
    let mut errs = Vec::new();
    if b.start_ms.is_none() && b.end_ms.is_none() && b.label_ids.is_none() && b.notes.is_none() {
        errs.push(("body".into(), "Send at least one field.".into()));
    }
    if let Some(n) = &b.notes {
        text(&mut errs, "notes", n, 0, 2000);
    }
    for (f, v) in [("start_ms", b.start_ms), ("end_ms", b.end_ms)] {
        if v.is_some_and(|v| v < 0) {
            errs.push((f.into(), "Must be 0 or more milliseconds.".into()));
        }
    }
    check(errs)?;
    let mut tx = st.pool.begin().await?;
    let nf = || AppError::NotFound(format!("Instance {id} does not exist."));
    let match_id = instances::owner(&mut *tx, id).await?.ok_or_else(nf)?;
    let m = matches::lock(&mut tx, match_id).await?.ok_or_else(nf)?;
    let row = instances::rows_by_ids(&mut *tx, &[id]).await?.into_iter().next().ok_or_else(nf)?;
    let mut adjusted = false;
    if b.start_ms.is_some() || b.end_ms.is_some() {
        let start = b.start_ms.unwrap_or(row.start_ms);
        let end = b.end_ms.or(row.end_ms);
        if !row.toggle && end.is_none() {
            return Err(AppError::field("end_ms", "Required."));
        }
        let neighbours = match &row.exclusive_group {
            Some(g) => instances::group_ranges(&mut *tx, m.id, g, Some(id)).await?,
            None => Vec::new(),
        };
        // PATCH reports "no room" as a field error (the contract has no 409 here).
        let n = windowing::normalise_range(start, end, m.duration_ms, &neighbours).map_err(|e| match e {
            windowing::WindowError::Conflict(d) => AppError::field("start_ms", d),
            other => window_err(other),
        })?;
        adjusted = n.adjusted;
        instances::set_range(&mut *tx, id, n.start_ms, n.end_ms).await?;
    }
    if let Some(ids) = &b.label_ids {
        let labels = resolve_labels(&mut tx, m.code_window_id, ids, "label_ids").await?;
        instances::set_labels(&mut tx, id, &labels).await?;
    }
    if let Some(n) = &b.notes {
        instances::set_notes(&mut *tx, id, n.trim()).await?;
    }
    let out = instances::load(&mut tx, &[id]).await?;
    tx.commit().await?;
    Ok(change("updated", adjusted, id, out))
}

pub async fn delete(State(st): State<AppState>, _me: CurrentUser, Path(raw): Path<String>) -> AppResult<StatusCode> {
    let id = path_id(&raw, "Instance")?;
    if instances::delete(&st.pool, id).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(AppError::NotFound(format!("Instance {id} does not exist.")))
    }
}

/// Everything matrix and sorter need about one match.
struct Analysis {
    window: Option<crate::model::CodeWindow>,
    instances: Vec<Instance>,
}

async fn analysis(st: &AppState, raw: &str) -> AppResult<(matches::MatchRow, Analysis)> {
    let m = load(st, raw).await?;
    let mut conn = st.pool.acquire().await?;
    let window = match m.code_window_id {
        Some(w) => code_windows::get(&mut conn, w).await?,
        None => None,
    };
    let rows = instances::rows(&mut *conn, m.id, None, None, None).await?;
    let instances = instances::with_labels(&mut conn, rows).await?;
    Ok((m, Analysis { window, instances }))
}

/// Code rows: window buttons in order, then other codes that have instances. (id, name, colour)
fn code_rows(a: &Analysis) -> Vec<(i64, String, String)> {
    let mut rows: Vec<(i64, String, String)> = a
        .window
        .iter()
        .flat_map(|w| w.buttons.iter())
        .filter_map(|b| Some((b.id?, b.name.clone(), b.color_token.clone())))
        .collect();
    for i in &a.instances {
        if !rows.iter().any(|r| r.0 == i.button_id) {
            rows.push((i.button_id, i.code_name.clone(), i.color_token.clone()));
        }
    }
    rows
}

fn tally(t: matrix::Tally) -> Tally {
    Tally { count: t.count, duration_ms: t.duration_ms }
}

pub async fn get_matrix(State(st): State<AppState>, _me: CurrentUser, Path(raw): Path<String>) -> AppResult<Json<Matrix>> {
    let (_, a) = analysis(&st, &raw).await?;
    let codes = code_rows(&a);
    let label_groups = a.window.as_ref().map(|w| w.label_groups.clone()).unwrap_or_default();
    let labels: Vec<i64> = label_groups.iter().flat_map(|g| g.labels.iter().filter_map(|l| l.id)).collect();
    let facts: Vec<matrix::Fact> = a
        .instances
        .iter()
        .map(|i| matrix::Fact { button_id: i.button_id, duration_ms: i.end_ms.map(|e| e - i.start_ms), label_ids: i.labels.iter().map(|l| l.id).collect() })
        .collect();
    let ids: Vec<i64> = codes.iter().map(|c| c.0).collect();
    let mx = matrix::aggregate(&ids, &labels, &facts);
    let cells = |ts: &[matrix::Tally]| -> Vec<MatrixCell> {
        labels.iter().zip(ts).map(|(l, t)| MatrixCell { label_id: *l, count: t.count, duration_ms: t.duration_ms }).collect()
    };
    let rows = mx
        .rows
        .iter()
        .zip(&codes)
        .map(|(r, c)| MatrixRow {
            button_id: r.button_id,
            code_name: c.1.clone(),
            color_token: c.2.clone(),
            total: tally(r.total),
            no_label: tally(r.no_label),
            cells: cells(&r.cells),
        })
        .collect();
    Ok(Json(Matrix { label_groups, rows, column_totals: cells(&mx.column_totals), grand_total: tally(mx.grand_total) }))
}

pub async fn run_sorter(State(st): State<AppState>, _me: CurrentUser, Path(raw): Path<String>, ApiJson(q): ApiJson<SorterQuery>) -> AppResult<Json<SorterResult>> {
    let (m, a) = analysis(&st, &raw).await?;
    let mut errs = Vec::new();
    if q.conditions.len() > 20 {
        errs.push(("conditions".to_string(), "At most 20 conditions.".to_string()));
    }
    let mut conds = Vec::with_capacity(q.conditions.len());
    for (i, c) in q.conditions.iter().enumerate() {
        let r = match (c.ref_, c.id) {
            (SorterRef::AnyLabel, _) => sorter::Ref::AnyLabel,
            (SorterRef::Code, Some(id)) => sorter::Ref::Code(id),
            (SorterRef::Label, Some(id)) => sorter::Ref::Label(id),
            (_, None) => {
                errs.push((format!("conditions[{i}].id"), "Required for code and label conditions.".to_string()));
                continue;
            }
        };
        let join = if c.join == Some(SorterJoin::Or) { sorter::Join::Or } else { sorter::Join::And };
        conds.push(sorter::Condition { join, negate: c.negate, r });
    }
    if q.period.is_some_and(|p| !(1..=4).contains(&p)) {
        errs.push(("period".into(), "Use 1-4 (3 = extra time).".into()));
    }
    super::params::ms(&mut errs, "from_ms", q.from_ms);
    super::params::ms(&mut errs, "to_ms", q.to_ms);
    let query = sorter::Query { conditions: conds, from_ms: q.from_ms, to_ms: q.to_ms, period: q.period };
    let mut names = sorter::Names::default();
    for (id, name, _) in code_rows(&a) {
        names.codes.insert(id, name);
    }
    for l in a.window.iter().flat_map(|w| w.label_groups.iter()).flat_map(|g| g.labels.iter()) {
        if let Some(id) = l.id {
            names.labels.insert(id, l.name.clone());
        }
    }
    for l in a.instances.iter().flat_map(|i| i.labels.iter()) {
        names.labels.entry(l.id).or_insert_with(|| l.name.clone());
    }
    errs.extend(sorter::validate(&query, &names));
    check(errs)?;
    let periods: Vec<sorter::Period> = m.periods().iter().map(|p| sorter::Period { period: p.period, start_ms: p.start_ms, end_ms: p.end_ms }).collect();
    let items: Vec<sorter::Item> = a
        .instances
        .iter()
        .map(|i| sorter::Item { button_id: i.button_id, start_ms: i.start_ms, end_ms: i.end_ms, label_ids: i.labels.iter().map(|l| l.id).collect() })
        .collect();
    let hits = sorter::evaluate(&query, &periods, &items);
    let mut by_index: HashMap<usize, Instance> = a.instances.into_iter().enumerate().collect();
    let instances: Vec<Instance> = hits.iter().filter_map(|i| by_index.remove(i)).collect();
    let total = instances.iter().filter_map(|i| i.end_ms.map(|e| e - i.start_ms)).sum();
    Ok(Json(SorterResult { description: sorter::describe(&query, &names), count: instances.len(), total_duration_ms: total, instances }))
}
