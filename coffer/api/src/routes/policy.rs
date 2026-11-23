//! Policy screen: label-rule matrix, sources and scans.

use std::collections::HashMap;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use uuid::Uuid;

use super::*;
use crate::audit;
use crate::auth::Ctx;
use crate::dto::{LabelRule, LabelRules, Scan, Source, SourceList, UpdateLabelRulesRequest};
use crate::error::Problem;
use crate::extract::{Json, Path};
use crate::scan;

fn matrix(snap: &Snapshot) -> LabelRules {
    let mut counts = [0u64; 5];
    for c in &snap.cells {
        counts[crate::engine::label_slot(snap.cell_label(c))] += c.count;
    }
    LabelRules {
        policy_version: snap.policy_version,
        rules: Label::ALL
            .iter()
            .map(|l| {
                let r = snap.rules[l.idx()];
                LabelRule { label: *l, external_access: r.external, agent_access: r.agents, share_links: r.links, file_count: counts[l.idx()] as i64 }
            })
            .collect(),
    }
}

#[utoipa::path(get, path = "/label-rules", operation_id = "getLabelRules",
    responses((status = 200, body = LabelRules), (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn get_label_rules(State(state): State<AppState>, _ctx: Ctx) -> ApiResult<axum::Json<LabelRules>> {
    let snap = Snapshot::load(&state.db, &[]).await?;
    Ok(axum::Json(matrix(&snap)))
}

#[utoipa::path(patch, path = "/label-rules", operation_id = "updateLabelRules", request_body = UpdateLabelRulesRequest,
    responses((status = 200, body = LabelRules),
        (status = 409, body = Problem, content_type = "application/problem+json"),
        (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn update_label_rules(State(state): State<AppState>, ctx: Ctx, Json(body): Json<UpdateLabelRulesRequest>) -> ApiResult<axum::Json<LabelRules>> {
    ctx.require_write()?;
    ctx.require_admin()?;
    if body.rules.is_empty() || body.rules.len() > 4 {
        return Err(ApiError::validation("Send 1 to 4 rule patches."));
    }
    let mut seen = std::collections::HashSet::new();
    if !body.rules.iter().all(|r| seen.insert(r.label)) {
        return Err(ApiError::validation("Each label may appear once."));
    }
    let mut tx = state.db.begin().await?;
    check_policy_version(&mut tx, body.if_policy_version).await?;
    for r in &body.rules {
        let old = sqlx::query!(
            r#"SELECT external_access AS "e: Effect", agent_access AS "a: Effect", share_links AS "s: Effect"
               FROM label_rules WHERE label = $1::text::label_name"#,
            r.label.as_str()
        )
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query!(
            "UPDATE label_rules SET external_access = coalesce($2::text::rule_effect, external_access),
                    agent_access = coalesce($3::text::rule_effect, agent_access),
                    share_links = coalesce($4::text::rule_effect, share_links),
                    updated_at = now(), updated_by = $5
             WHERE label = $1::text::label_name",
            r.label.as_str(),
            r.external_access.map(Effect::as_str),
            r.agent_access.map(Effect::as_str),
            r.share_links.map(Effect::as_str),
            ctx.user.id
        )
        .execute(&mut *tx)
        .await?;
        let mut parts = Vec::new();
        for (what, from, to) in [
            ("external access", old.e, r.external_access),
            ("agent access", old.a, r.agent_access),
            ("share links", old.s, r.share_links),
        ] {
            if let Some(to) = to.filter(|t| *t != from) {
                parts.push(format!("{what} {} -> {}", from.as_str(), to.as_str()));
            }
        }
        audit::record(
            &mut *tx,
            audit::Event {
                actor_id: Some(ctx.user.id),
                actor_display: Some(&ctx.user.name),
                action: "label_rule.update",
                target_kind: "label",
                target_id: None,
                target_display: r.label.title(),
                summary: if parts.is_empty() {
                    format!("{} saved the {} rule unchanged", ctx.user.name, r.label.title())
                } else {
                    format!("{} changed the {} rule: {}", ctx.user.name, r.label.title(), parts.join(", "))
                },
                detail: serde_json::json!({
                    "label": r.label,
                    "from": {"external_access": old.e, "agent_access": old.a, "share_links": old.s},
                    "patch": {"external_access": r.external_access, "agent_access": r.agent_access, "share_links": r.share_links},
                }),
            },
        )
        .await?;
    }
    tx.commit().await?;
    let snap = Snapshot::load(&state.db, &[]).await?;
    Ok(axum::Json(matrix(&snap)))
}

#[utoipa::path(get, path = "/sources", operation_id = "listSources",
    responses((status = 200, body = SourceList), (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn list_sources(State(state): State<AppState>, ctx: Ctx) -> ApiResult<axum::Json<SourceList>> {
    let rows = sqlx::query!(
        r#"SELECT s.id, s.name, s.kind AS "kind: SourceKind", s.root, r.id AS root_item_id,
                  (SELECT count(*) FROM items f WHERE f.source_id = s.id AND f.kind = 'file' AND f.deleted_at IS NULL) AS "files!"
           FROM sources s JOIN items r ON r.source_id = s.id AND r.parent_id IS NULL AND r.deleted_at IS NULL
           ORDER BY lower(s.name)"#
    )
    .fetch_all(&state.db)
    .await?;
    let scans: HashMap<Uuid, Scan> = sqlx::query!(
        r#"SELECT DISTINCT ON (source_id) source_id, id, status AS "status: ScanStatus", started_at, finished_at, added, changed, removed, error
           FROM scans ORDER BY source_id, started_at DESC"#
    )
    .fetch_all(&state.db)
    .await?
    .into_iter()
    .map(|r| {
        (
            r.source_id,
            Scan {
                id: r.id,
                status: r.status,
                started_at: r.started_at,
                finished_at: r.finished_at,
                added: r.added as i64,
                changed: r.changed as i64,
                removed: r.removed as i64,
                error: r.error,
            },
        )
    })
    .collect();
    let admin = ctx.is_admin();
    let sources = rows
        .into_iter()
        .map(|r| Source {
            id: r.id,
            name: r.name,
            kind: r.kind,
            root: admin.then_some(r.root),
            root_item_id: r.root_item_id,
            files_indexed: r.files,
            last_scan: scans.get(&r.id).cloned(),
        })
        .collect();
    Ok(axum::Json(SourceList { sources }))
}

#[utoipa::path(post, path = "/sources/{source_id}/scan", operation_id = "scanSource", params(("source_id" = Uuid, Path)),
    responses((status = 202, body = Scan),
        (status = 409, body = Problem, content_type = "application/problem+json"),
        (status = "4XX", body = Problem, content_type = "application/problem+json")))]
pub async fn scan_source(State(state): State<AppState>, ctx: Ctx, Path(source_id): Path<Uuid>) -> ApiResult<Response> {
    ctx.require_write()?;
    ctx.require_admin()?;
    let exists = sqlx::query_scalar!("SELECT EXISTS (SELECT 1 FROM sources WHERE id = $1) AS \"e!\"", source_id).fetch_one(&state.db).await?;
    if !exists {
        return Err(ApiError::NotFound);
    }
    let s = scan::spawn(&state, source_id, (ctx.user.id, ctx.user.name.clone())).await?;
    Ok((StatusCode::ACCEPTED, axum::Json(s)).into_response())
}
