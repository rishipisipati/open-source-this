//! Policies: list, detail, draft lifecycle, replay, publish (endpoints 14-20).

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::{Duration, Utc};
use serde_json::json;
use std::collections::HashMap;

use super::auth::CurrentUser;
use super::cases::{evaluate_inputs, load_bulk};
use super::{path_id, ApiJson, AppState};
use crate::domain::types::*;
use crate::domain::{replay, tree};
use crate::error::{AppError, AppResult};
use crate::model::{
    DraftInput, PolicyDetail, PolicySummary, PolicyVersion, PublishInput, PublishResult, Replay, ReplayRequest,
};
use crate::store::audit::{self, Entry};
use crate::store::cases as case_store;
use crate::store::policies::{self as store, VersionRow};

fn version_dto(v: VersionRow) -> PolicyVersion {
    let updated_by = v.updated_by_ref();
    PolicyVersion {
        id: v.id,
        version: v.version,
        state: v.state,
        revision: v.revision,
        tree: v.tree.0,
        updated_at: v.updated_at,
        updated_by,
        published_at: v.published_at,
    }
}

fn policy_404(id: i64) -> AppError {
    AppError::NotFound(format!("Policy {id} does not exist."))
}

fn no_draft() -> AppError {
    AppError::NotFound("This policy has no draft.".into())
}

fn stale_revision() -> AppError {
    AppError::conflict(
        "stale-revision",
        "Draft changed",
        "The draft was saved somewhere else. Reload to see the latest.",
    )
}

fn check_tree(t: &Tree) -> AppResult<()> {
    tree::validate(&t.0, "tree").map_err(AppError::Validation)
}

// ------------------------------------------------------------------ 14, 15

pub async fn list(State(st): State<AppState>, _me: CurrentUser) -> AppResult<Json<Vec<PolicySummary>>> {
    let rows = store::list(&st.pool).await?;
    Ok(Json(
        rows.into_iter()
            .map(|p| PolicySummary {
                id: p.id,
                name: p.name,
                cpt_prefixes: p.cpt_prefixes,
                published_version: p.published_version,
                has_draft: p.has_draft,
                open_case_count: p.open_case_count,
            })
            .collect(),
    ))
}

pub async fn get(State(st): State<AppState>, me: CurrentUser, Path(raw): Path<String>) -> AppResult<Json<PolicyDetail>> {
    let id = path_id(&raw, "Policy")?;
    let p = store::get(&st.pool, id).await?.ok_or_else(|| policy_404(id))?;
    let published = store::version_in_state(&st.pool, id, PolicyState::Published).await?.ok_or_else(|| policy_404(id))?;
    let draft = store::version_in_state(&st.pool, id, PolicyState::Draft).await?;
    Ok(Json(PolicyDetail {
        id: p.id,
        name: p.name,
        disclaimer: p.disclaimer,
        cpt_prefixes: p.cpt_prefixes,
        open_case_count: p.open_case_count,
        can_edit: me.require_policy_editor().is_ok(),
        published: version_dto(published),
        draft: draft.map(version_dto),
    }))
}

// ------------------------------------------------------------------ 16, 17, 18 drafts

pub async fn create_draft(
    State(st): State<AppState>,
    me: CurrentUser,
    Path(raw): Path<String>,
) -> AppResult<(StatusCode, Json<PolicyVersion>)> {
    me.require_policy_editor()?;
    let id = path_id(&raw, "Policy")?;
    let mut tx = st.pool.begin().await?;
    if !store::lock(&mut *tx, id).await? {
        return Err(policy_404(id));
    }
    if store::version_in_state(&mut *tx, id, PolicyState::Draft).await?.is_some() {
        return Err(AppError::conflict("draft-exists", "Draft exists", "This policy already has a draft."));
    }
    store::create_draft(&mut *tx, id, me.user.id).await?;
    let v = store::version_in_state(&mut *tx, id, PolicyState::Draft).await?.ok_or_else(no_draft)?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(version_dto(v))))
}

pub async fn save_draft(
    State(st): State<AppState>,
    me: CurrentUser,
    Path(raw): Path<String>,
    ApiJson(body): ApiJson<DraftInput>,
) -> AppResult<Json<PolicyVersion>> {
    me.require_policy_editor()?;
    let id = path_id(&raw, "Policy")?;
    check_tree(&body.tree)?;
    let mut tx = st.pool.begin().await?;
    if !store::lock(&mut *tx, id).await? {
        return Err(policy_404(id));
    }
    let draft = store::version_in_state(&mut *tx, id, PolicyState::Draft).await?.ok_or_else(no_draft)?;
    let rev = i32::try_from(body.revision).map_err(|_| stale_revision())?;
    if draft.revision != rev || !store::save_draft(&mut *tx, id, rev, &body.tree, me.user.id).await? {
        return Err(stale_revision());
    }
    let v = store::version_in_state(&mut *tx, id, PolicyState::Draft).await?.ok_or_else(no_draft)?;
    tx.commit().await?;
    Ok(Json(version_dto(v)))
}

pub async fn delete_draft(State(st): State<AppState>, me: CurrentUser, Path(raw): Path<String>) -> AppResult<Response> {
    me.require_policy_editor()?;
    let id = path_id(&raw, "Policy")?;
    if store::get(&st.pool, id).await?.is_none() {
        return Err(policy_404(id));
    }
    if !store::delete_draft(&st.pool, id).await? {
        return Err(no_draft());
    }
    Ok(StatusCode::NO_CONTENT.into_response())
}

// ------------------------------------------------------------------ 19 replay

pub async fn replay(
    State(st): State<AppState>,
    me: CurrentUser,
    Path(raw): Path<String>,
    ApiJson(body): ApiJson<ReplayRequest>,
) -> AppResult<Json<Replay>> {
    me.require_policy_editor()?;
    let id = path_id(&raw, "Policy")?;
    check_tree(&body.tree)?;
    let mut conn = st.pool.acquire().await?;
    if store::get(&mut *conn, id).await?.is_none() {
        return Err(policy_404(id));
    }
    let trees: HashMap<i64, Tree> = store::trees(&mut *conn, id).await?.into_iter().collect();
    let since = Utc::now() - Duration::days(replay::WINDOW_DAYS);
    let mut cases = case_store::replay_window(&mut *conn, id, since, replay::MAX_CASES + 1).await?;
    let truncated = cases.len() as i64 > replay::MAX_CASES;
    cases.truncate(replay::MAX_CASES as usize);
    let ids: Vec<i64> = cases.iter().map(|c| c.id).collect();
    let bulk = load_bulk(&mut conn, &ids).await?;
    drop(conn);
    let draft = body.tree;
    let out = tokio::task::spawn_blocking(move || {
        let empty_d = Vec::new();
        let empty_e = Vec::new();
        let empty_o = Vec::new();
        let items: Vec<replay::Item> = cases
            .iter()
            .filter_map(|c| {
                let current = trees.get(&c.policy_version_id)?;
                let docs = bulk.docs.get(&c.id).unwrap_or(&empty_d);
                let ev = bulk.evidence.get(&c.id).unwrap_or(&empty_e);
                let ov = bulk.overrides.get(&c.id).unwrap_or(&empty_o);
                let codes = RequestCodes { cpt: c.cpt_codes.clone(), icd10: c.icd10_codes.clone() };
                let from = evaluate_inputs(&current.0, &codes, c.received_at, docs, ev, ov).recommendation;
                let to = evaluate_inputs(&draft.0, &codes, c.received_at, docs, ev, ov).recommendation;
                Some(replay::Item {
                    id: c.id,
                    member_id: c.member_id.clone(),
                    status: c.status,
                    due_key: c.due_at.timestamp(),
                    from,
                    to,
                })
            })
            .collect();
        let transitions = replay::transitions(&items);
        Replay {
            policy_id: id,
            evaluated: items.len(),
            changed: transitions.iter().map(|t| t.count).sum(),
            open_cases: items.iter().filter(|i| !i.status.is_decided()).count(),
            window_days: replay::WINDOW_DAYS,
            truncated,
            transitions,
        }
    })
    .await
    .map_err(AppError::internal)?;
    Ok(Json(out))
}

// ------------------------------------------------------------------ 20 publish

pub async fn publish(
    State(st): State<AppState>,
    me: CurrentUser,
    Path(raw): Path<String>,
    ApiJson(body): ApiJson<PublishInput>,
) -> AppResult<Json<PublishResult>> {
    me.require_policy_editor()?;
    let id = path_id(&raw, "Policy")?;
    let started = std::time::Instant::now();
    let mut tx = st.pool.begin().await?;
    if !store::lock(&mut *tx, id).await? {
        return Err(policy_404(id));
    }
    let draft = store::version_in_state(&mut *tx, id, PolicyState::Draft).await?.ok_or_else(no_draft)?;
    if i64::from(draft.revision) != body.revision {
        return Err(stale_revision());
    }
    check_tree(&draft.tree.0)?;
    let old = store::version_in_state(&mut *tx, id, PolicyState::Published).await?;
    store::publish(&mut tx, id, draft.id).await?;

    // Move every undecided case to the new version and re-evaluate (locked in id order).
    let cases = case_store::lock_undecided(&mut *tx, id).await?;
    let ids: Vec<i64> = cases.iter().map(|c| c.id).collect();
    let bulk = load_bulk(&mut tx, &ids).await?;
    let tree = &draft.tree.0 .0;
    let (mut recs, mut met, mut nm, mut nf) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for c in &cases {
        let codes = RequestCodes { cpt: c.cpt_codes.clone(), icd10: c.icd10_codes.clone() };
        let e = evaluate_inputs(
            tree,
            &codes,
            c.received_at,
            bulk.docs.get(&c.id).map_or(&[][..], Vec::as_slice),
            bulk.evidence.get(&c.id).map_or(&[][..], Vec::as_slice),
            bulk.overrides.get(&c.id).map_or(&[][..], Vec::as_slice),
        );
        recs.push(e.recommendation);
        met.push(e.counts.met as i16);
        nm.push(e.counts.not_met as i16);
        nf.push(e.counts.not_found as i16);
    }
    let moved = case_store::move_to_version(&mut *tx, draft.id, &ids, &recs, &met, &nm, &nf).await?;
    let p = store::get(&mut *tx, id).await?.ok_or_else(|| policy_404(id))?;
    audit::insert(
        &mut *tx,
        &Entry {
            at: None,
            actor_id: me.user.id,
            actor_role: me.role(),
            action: AuditAction::PolicyPublished,
            case_id: None,
            member_id: None,
            policy_id: Some(id),
            criterion_key: None,
            summary: format!("Published {} version {} ({moved} open cases moved)", p.name, draft.version),
            before: old.map(|o| json!({"version": o.version, "version_id": o.id})),
            after: Some(json!({"version": draft.version, "version_id": draft.id, "moved_open_cases": moved})),
            note: None,
        },
    )
    .await?;
    let v = store::version_in_state(&mut *tx, id, PolicyState::Published).await?.ok_or_else(|| policy_404(id))?;
    tx.commit().await?;
    tracing::info!(policy_id = id, moved, ms = started.elapsed().as_millis() as u64, "policy published");
    Ok(Json(PublishResult { version: version_dto(v), moved_open_cases: moved as i64 }))
}
