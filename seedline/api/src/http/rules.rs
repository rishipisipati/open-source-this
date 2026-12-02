//! Rules (signature screen): live/draft, autosave, discard, replay, publish, history.

use std::time::Instant;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::Duration;

use super::dto::{
    CreatorRef, Flip, FlipFilterDto, FlipOutcome, FlipPage, ProductRef, PublishRequest, ReplayRequest, ReplayResult,
    ReplayTotals, RuleDraftInput, RuleMatch, RuleSetDto, RuleVersionSummary, RulesResponse, VersionList, WeekRoi,
};
use super::middleware::CurrentUser;
use super::requests::load_live;
use super::{ApiJson, AppState};
use crate::app::Clock;
use crate::domain::attribution::is_closed;
use crate::domain::replay::{self, ActualStatus, FlipFilter, ReplayParams, ReplayRow, Totals};
use crate::domain::rules::{validate, Rule};
use crate::error::{AppError, AppResult, FieldError, Problem};
use crate::store::{self, rules::RuleSetRow};

pub const WINDOW_DAYS: i32 = 90;

fn to_dto(r: RuleSetRow) -> RuleSetDto {
    RuleSetDto {
        version: r.version,
        status: r.status,
        revision: r.revision,
        base_version: r.base_version,
        fallthrough: "send_to_review".into(),
        rules: r.rules,
        note: r.note,
        author: r.author,
        updated_at: r.updated_at,
        published_at: r.published_at,
    }
}

fn check_rules(rules: &[Rule]) -> AppResult<()> {
    validate(rules).map_err(|errs| {
        AppError::Validation(errs.into_iter().map(|e| FieldError::new(format!("/rules{}", e.pointer), e.message)).collect())
    })
}

async fn clock(conn: &mut sqlx::PgConnection) -> AppResult<Clock> {
    let sim = store::sim::state(conn).await?.ok_or_else(|| AppError::Internal("simulator is not initialised".into()))?;
    Ok(Clock { epoch: sim.epoch, day: sim.current_day })
}

#[utoipa::path(get, path = "/api/v1/rules", tag = "rules",
    responses(
        (status = 200, description = "Live and draft", body = RulesResponse),
        (status = 401, description = "Unauthorized", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn get_rules(State(st): State<AppState>, _user: CurrentUser) -> AppResult<Json<RulesResponse>> {
    let mut conn = st.pool.acquire().await?;
    let live = store::rules::live(&mut conn).await?.map(to_dto);
    let draft = store::rules::draft(&mut conn).await?.map(to_dto);
    Ok(Json(RulesResponse { live, draft }))
}

#[utoipa::path(put, path = "/api/v1/rules/draft", tag = "rules", request_body = RuleDraftInput,
    responses(
        (status = 200, description = "Saved draft", body = RuleSetDto),
        (status = 401, description = "Unauthorized", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Bad origin", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "Stale revision", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Validation failed", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn save_draft(
    State(st): State<AppState>,
    user: CurrentUser,
    ApiJson(body): ApiJson<RuleDraftInput>,
) -> AppResult<Json<RuleSetDto>> {
    check_rules(&body.rules)?;
    let rules_json = serde_json::to_value(&body.rules).map_err(AppError::internal)?;
    let mut tx = st.pool.begin().await?;
    let at = clock(&mut tx).await?.action_time();
    store::rules::lock_table(&mut tx).await?;
    match (store::rules::lock_draft(&mut tx).await?, body.revision) {
        (Some((id, rev)), Some(r)) if rev == r => store::rules::update_draft(&mut tx, id, &rules_json, user.id, at).await?,
        (Some((_, rev)), _) => {
            return Err(AppError::Conflict(format!("The draft changed (revision {rev}); reload before saving.")));
        }
        (None, None) => {
            let base = store::rules::live(&mut tx).await?.map(|l| l.version);
            store::rules::insert_draft(&mut tx, &rules_json, base, user.id, at).await?;
        }
        (None, Some(_)) => return Err(AppError::Conflict("The draft was published or discarded; reload.".into())),
    }
    let draft = store::rules::draft(&mut tx).await?.ok_or_else(|| AppError::Internal("draft vanished".into()))?;
    tx.commit().await?;
    Ok(Json(to_dto(draft)))
}

#[utoipa::path(delete, path = "/api/v1/rules/draft", tag = "rules",
    responses(
        (status = 204, description = "Draft deleted"),
        (status = 401, description = "Unauthorized", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Bad origin", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn discard_draft(State(st): State<AppState>, _user: CurrentUser) -> AppResult<StatusCode> {
    let mut conn = st.pool.acquire().await?;
    store::rules::delete_draft(&mut conn).await?;
    Ok(StatusCode::NO_CONTENT)
}

fn totals(t: &Totals) -> ReplayTotals {
    ReplayTotals {
        approved: t.approved,
        sample_spend_cents: t.sample_spend_cents,
        attributed_gmv_cents: t.attributed_gmv_cents,
        estimated_gmv_cents: t.estimated_gmv_cents,
        roi_bps: t.roi_bps(),
        posted_rate_bps: t.posted_rate_bps(),
    }
}

#[utoipa::path(post, path = "/api/v1/rules/replay", tag = "rules", request_body = ReplayRequest,
    responses(
        (status = 200, description = "Replay result", body = ReplayResult),
        (status = 401, description = "Unauthorized", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Bad origin", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Validation failed", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn replay(
    State(st): State<AppState>,
    _user: CurrentUser,
    ApiJson(body): ApiJson<ReplayRequest>,
) -> AppResult<Json<ReplayResult>> {
    let started = Instant::now();
    check_rules(&body.rules)?;
    let offset = body.flip_offset.unwrap_or(0);
    let limit = body.flip_limit.unwrap_or(50);
    if offset < 0 {
        return Err(AppError::validation("/flip_offset", "flip_offset must be >= 0."));
    }
    if !(1..=200).contains(&limit) {
        return Err(AppError::validation("/flip_limit", "flip_limit must be between 1 and 200."));
    }
    let mut conn = st.pool.acquire().await?;
    let clock = clock(&mut conn).await?;
    let now = clock.sim_now();
    let live = load_live(&mut conn).await?;
    let db_rows = store::requests::replay_window(&mut conn, now - Duration::days(i64::from(WINDOW_DAYS)), now).await?;
    drop(conn);
    let rows: Vec<ReplayRow> = db_rows
        .iter()
        .map(|r| ReplayRow {
            request_id: r.id,
            requested_at: r.requested_at,
            creator_id: r.creator_id,
            status: match r.status.as_str() {
                "approved" => ActualStatus::Approved,
                "rejected" => ActualStatus::Rejected,
                "shipped" => ActualStatus::Shipped,
                _ => ActualStatus::Pending,
            },
            snapshot: r.snapshot,
            sample_cost_cents: r.sample_cost_cents,
            commission_bps: r.commission_bps,
            closed: is_closed(r.shipped_at, r.videos > 0, now),
            realized_gmv_cents: r.gmv_cents,
            realized_commission_cents: r.commission_cents,
            videos: r.videos,
        })
        .collect();
    let out = replay::replay(
        &rows,
        &ReplayParams {
            live_rules: &live.rules,
            draft_rules: &body.rules,
            filter: match body.flip_filter {
                FlipFilterDto::All => FlipFilter::All,
                FlipFilterDto::WouldSell => FlipFilter::WouldSell,
                FlipFilterDto::Wasted => FlipFilter::Wasted,
            },
            offset: usize::try_from(offset).unwrap_or(0),
            limit: usize::try_from(limit).unwrap_or(50),
        },
    );
    let items = out
        .flips
        .into_iter()
        .filter_map(|f| {
            let r = db_rows.get(f.row)?;
            Some(Flip {
                request_id: r.id,
                requested_at: r.requested_at,
                creator: CreatorRef {
                    id: r.creator_id,
                    handle: r.handle.clone(),
                    display_name: r.display_name.clone(),
                    tier: r.tier.clone(),
                },
                product: ProductRef {
                    id: r.product_id,
                    sku: r.sku.clone(),
                    name: r.product_name.clone(),
                    category: r.category.clone(),
                },
                from: f.from.as_str().into(),
                to: f.to.as_str().into(),
                outcome: FlipOutcome {
                    basis: f.outcome.basis.as_str().into(),
                    sold_gmv_cents: f.outcome.sold_gmv_cents,
                    posted_videos: f.outcome.posted_videos,
                    wasted_cost_cents: f.outcome.wasted_cost_cents,
                },
                trace: f.trace,
            })
        })
        .collect();
    Ok(Json(ReplayResult {
        window_days: WINDOW_DAYS,
        request_count: out.request_count,
        baseline_version: live.version,
        elapsed_ms: i32::try_from(started.elapsed().as_millis()).unwrap_or(i32::MAX),
        before: totals(&out.before),
        after: totals(&out.after),
        rule_matches: out.rule_matches.into_iter().map(|(rule_id, matched)| RuleMatch { rule_id, matched }).collect(),
        fallthrough_matched: out.fallthrough_matched,
        weekly: out
            .weekly
            .into_iter()
            .map(|w| WeekRoi { week_start: w.week_start, before_roi_bps: w.before_roi_bps, after_roi_bps: w.after_roi_bps })
            .collect(),
        flips: FlipPage { total: out.flips_total, offset, limit, items },
    }))
}

#[utoipa::path(post, path = "/api/v1/rules/publish", tag = "rules", request_body = PublishRequest,
    responses(
        (status = 200, description = "New live version", body = RuleSetDto),
        (status = 401, description = "Unauthorized", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Bad origin", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "Stale revision or no draft", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Validation failed", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn publish(
    State(st): State<AppState>,
    user: CurrentUser,
    ApiJson(body): ApiJson<PublishRequest>,
) -> AppResult<Json<RuleSetDto>> {
    let note = body.note.trim();
    if note.is_empty() || note.chars().count() > 140 {
        return Err(AppError::validation("/note", "Note must be 1-140 characters."));
    }
    let mut tx = st.pool.begin().await?;
    let at = clock(&mut tx).await?.action_time();
    store::rules::lock_table(&mut tx).await?;
    let (id, rev) =
        store::rules::lock_draft(&mut tx).await?.ok_or_else(|| AppError::Conflict("There is no draft to publish.".into()))?;
    if rev != body.revision {
        return Err(AppError::Conflict(format!("The draft changed (revision {rev}); reload before publishing.")));
    }
    store::rules::publish(&mut tx, id, note, user.id, at).await?;
    let live = store::rules::live(&mut tx).await?.ok_or_else(|| AppError::Internal("published version missing".into()))?;
    tx.commit().await?;
    tracing::info!(version = live.version, user_id = user.id, "rules published");
    Ok(Json(to_dto(live)))
}

#[utoipa::path(get, path = "/api/v1/rules/versions", tag = "rules",
    responses(
        (status = 200, description = "Version history", body = VersionList),
        (status = 401, description = "Unauthorized", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn versions(State(st): State<AppState>, _user: CurrentUser) -> AppResult<Json<VersionList>> {
    let mut conn = st.pool.acquire().await?;
    let items = store::rules::versions(&mut conn)
        .await?
        .into_iter()
        .map(|v| RuleVersionSummary {
            version: v.version,
            status: v.status,
            note: v.note,
            author: v.author,
            published_at: v.published_at,
            rule_count: v.rule_count,
        })
        .collect();
    Ok(Json(VersionList { items }))
}

#[utoipa::path(get, path = "/api/v1/rules/versions/{version}", tag = "rules",
    params(("version" = i32, Path, minimum = 1)),
    responses(
        (status = 200, description = "The version", body = RuleSetDto),
        (status = 401, description = "Unauthorized", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not found", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn version(State(st): State<AppState>, _user: CurrentUser, Path(raw): Path<String>) -> AppResult<Json<RuleSetDto>> {
    let not_found = || AppError::NotFound(format!("Rule version {raw} does not exist."));
    let v = raw.parse::<i32>().ok().filter(|v| *v >= 1).ok_or_else(not_found)?;
    let mut conn = st.pool.acquire().await?;
    let r = store::rules::get(&mut conn, None, Some(v)).await?.filter(|r| r.status != "draft").ok_or_else(not_found)?;
    Ok(Json(to_dto(r)))
}
