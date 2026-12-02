//! Outreach campaigns, composer previews and outbox.

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;

use super::dto::{
    AudienceCount, AudienceFilter, CampaignDto, CampaignInput, CampaignList, CreatorRef, OutboxCounts, OutboxMessage, OutboxPage,
    OutboxQuery, TemplatePreview, TemplatePreviewRequest,
};
use super::middleware::CurrentUser;
use super::{clamp_limit, parse_cursor, ApiJson, ApiQuery, AppState, PathId};
use crate::app::Clock;
use crate::domain::template::{render, unknown_variables, TemplateVars};
use crate::error::{AppError, AppResult, FieldError, Problem};
use crate::store::{self, campaigns::Audience, campaigns::CampaignRow, encode_cursor};

fn audience(a: &AudienceFilter) -> Audience {
    Audience {
        tiers: a.tiers.iter().map(|t| t.as_str().to_string()).collect(),
        stages: a.stages.iter().map(|s| s.as_str().to_string()).collect(),
        categories: a.categories.clone(),
        roi_min_bps: a.roi_min_bps,
        roi_max_bps: a.roi_max_bps,
    }
}

fn check_audience(a: &AudienceFilter, prefix: &str, errs: &mut Vec<FieldError>) {
    for (i, c) in a.categories.iter().enumerate() {
        if c.len() > 40 {
            errs.push(FieldError::new(format!("{prefix}/categories/{i}"), "Categories are at most 40 characters."));
        }
    }
}

fn unknown_var_errors(template: &str, errs: &mut Vec<FieldError>) {
    for v in unknown_variables(template) {
        errs.push(FieldError::new("/template", format!("Template uses {{{{{v}}}}}, which isn't a known variable.")));
    }
}

async fn clock(conn: &mut sqlx::PgConnection) -> AppResult<Clock> {
    let sim = store::sim::state(conn).await?.ok_or_else(|| AppError::Internal("simulator is not initialised".into()))?;
    Ok(Clock { epoch: sim.epoch, day: sim.current_day })
}

async fn product_exists(conn: &mut sqlx::PgConnection, id: i64) -> AppResult<bool> {
    Ok(!store::overview::products(conn, Some(id)).await?.is_empty())
}

async fn validate_input(conn: &mut sqlx::PgConnection, c: &CampaignInput) -> AppResult<()> {
    let mut errs = Vec::new();
    let name_len = c.name.trim().chars().count();
    if name_len == 0 || c.name.chars().count() > 80 {
        errs.push(FieldError::new("/name", "Name must be 1-80 characters."));
    }
    if c.template.trim().is_empty() || c.template.chars().count() > 2000 {
        errs.push(FieldError::new("/template", "Template must be 1-2000 characters."));
    }
    unknown_var_errors(&c.template, &mut errs);
    if !(1..=500).contains(&c.daily_cap) {
        errs.push(FieldError::new("/daily_cap", "Daily cap must be between 1 and 500."));
    }
    check_audience(&c.audience, "/audience", &mut errs);
    if c.product_id < 1 || !product_exists(conn, c.product_id).await? {
        errs.push(FieldError::new("/product_id", format!("Product {} does not exist.", c.product_id)));
    }
    if errs.is_empty() {
        Ok(())
    } else {
        Err(AppError::Validation(errs))
    }
}

fn to_dto(r: CampaignRow) -> CampaignDto {
    let audience: AudienceFilter = serde_json::from_value(r.audience).unwrap_or_default();
    let count = |n: i64| i32::try_from(n).unwrap_or(i32::MAX);
    let sending_today = if r.status == "running" { (i64::from(r.daily_cap) - r.sent_today).clamp(0, r.queued) } else { 0 };
    CampaignDto {
        input: CampaignInput { name: r.name, product_id: r.product_id, audience, template: r.template, daily_cap: r.daily_cap },
        id: r.id,
        status: r.status,
        counts: OutboxCounts {
            queued: count(r.queued),
            sent: count(r.sent),
            accepted: count(r.accepted),
            declined: count(r.declined),
        },
        sending_today: count(sending_today),
        created_at: r.created_at,
        launched_at: r.launched_at,
    }
}

async fn load(conn: &mut sqlx::PgConnection, id: i64) -> AppResult<CampaignDto> {
    let c = clock(conn).await?;
    store::campaigns::list(conn, Some(id), c.today_start())
        .await?
        .into_iter()
        .next()
        .map(to_dto)
        .ok_or_else(|| AppError::NotFound(format!("Campaign {id} does not exist.")))
}

#[utoipa::path(get, path = "/api/v1/campaigns", tag = "campaigns",
    responses(
        (status = 200, description = "All campaigns, newest first", body = CampaignList),
        (status = 401, description = "Unauthorized", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn list(State(st): State<AppState>, _user: CurrentUser) -> AppResult<Json<CampaignList>> {
    let mut conn = st.pool.acquire().await?;
    let c = clock(&mut conn).await?;
    let items = store::campaigns::list(&mut conn, None, c.today_start()).await?.into_iter().map(to_dto).collect();
    Ok(Json(CampaignList { items }))
}

#[utoipa::path(post, path = "/api/v1/campaigns", tag = "campaigns", request_body = CampaignInput,
    responses(
        (status = 201, description = "Created (draft)", body = CampaignDto),
        (status = 401, description = "Unauthorized", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Bad origin", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Validation failed", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn create(
    State(st): State<AppState>,
    user: CurrentUser,
    ApiJson(body): ApiJson<CampaignInput>,
) -> AppResult<(StatusCode, Json<CampaignDto>)> {
    let mut tx = st.pool.begin().await?;
    validate_input(&mut tx, &body).await?;
    let at = clock(&mut tx).await?.action_time();
    let aud = serde_json::to_value(&body.audience).map_err(AppError::internal)?;
    let w = store::campaigns::CampaignWrite {
        name: body.name.trim(),
        product_id: body.product_id,
        audience: &aud,
        template: &body.template,
        daily_cap: body.daily_cap,
    };
    let id = store::campaigns::insert(&mut tx, &w, user.id, at).await?;
    tx.commit().await?;
    let mut conn = st.pool.acquire().await?;
    Ok((StatusCode::CREATED, Json(load(&mut conn, id).await?)))
}

#[utoipa::path(get, path = "/api/v1/campaigns/{id}", tag = "campaigns", params(("id" = i64, Path, minimum = 1)),
    responses(
        (status = 200, description = "Campaign", body = CampaignDto),
        (status = 401, description = "Unauthorized", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not found", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn get(State(st): State<AppState>, _user: CurrentUser, PathId(id): PathId) -> AppResult<Json<CampaignDto>> {
    let mut conn = st.pool.acquire().await?;
    Ok(Json(load(&mut conn, id).await?))
}

#[utoipa::path(put, path = "/api/v1/campaigns/{id}", tag = "campaigns", params(("id" = i64, Path, minimum = 1)),
    request_body = CampaignInput,
    responses(
        (status = 200, description = "Updated campaign", body = CampaignDto),
        (status = 401, description = "Unauthorized", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Bad origin", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not found", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "Locked after launch", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Validation failed", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn update(
    State(st): State<AppState>,
    _user: CurrentUser,
    PathId(id): PathId,
    ApiJson(body): ApiJson<CampaignInput>,
) -> AppResult<Json<CampaignDto>> {
    let mut tx = st.pool.begin().await?;
    let cur =
        store::campaigns::lock(&mut tx, id).await?.ok_or_else(|| AppError::NotFound(format!("Campaign {id} does not exist.")))?;
    validate_input(&mut tx, &body).await?;
    match cur.status.as_str() {
        "draft" => {}
        "paused" => {
            let stored: AudienceFilter = serde_json::from_value(cur.audience).unwrap_or_default();
            if stored != body.audience || cur.product_id != body.product_id {
                return Err(AppError::Conflict("Audience and product are locked after launch.".into()));
            }
        }
        s => return Err(AppError::Conflict(format!("Campaign {id} is {s}; pause it before editing."))),
    }
    let at = clock(&mut tx).await?.action_time();
    let aud = serde_json::to_value(&body.audience).map_err(AppError::internal)?;
    let w = store::campaigns::CampaignWrite {
        name: body.name.trim(),
        product_id: body.product_id,
        audience: &aud,
        template: &body.template,
        daily_cap: body.daily_cap,
    };
    store::campaigns::update(&mut tx, id, &w, at).await?;
    tx.commit().await?;
    let mut conn = st.pool.acquire().await?;
    Ok(Json(load(&mut conn, id).await?))
}

#[utoipa::path(post, path = "/api/v1/campaigns/audience-preview", tag = "campaigns", request_body = AudienceFilter,
    responses(
        (status = 200, description = "Count", body = AudienceCount),
        (status = 401, description = "Unauthorized", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Bad origin", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Validation failed", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn audience_preview(
    State(st): State<AppState>,
    _user: CurrentUser,
    ApiJson(body): ApiJson<AudienceFilter>,
) -> AppResult<Json<AudienceCount>> {
    let mut errs = Vec::new();
    check_audience(&body, "", &mut errs);
    if !errs.is_empty() {
        return Err(AppError::Validation(errs));
    }
    let mut conn = st.pool.acquire().await?;
    let n = store::campaigns::audience_count(&mut conn, &audience(&body)).await?;
    Ok(Json(AudienceCount { count: i32::try_from(n).unwrap_or(i32::MAX) }))
}

#[utoipa::path(post, path = "/api/v1/campaigns/template-preview", tag = "campaigns", request_body = TemplatePreviewRequest,
    responses(
        (status = 200, description = "Rendered preview", body = TemplatePreview),
        (status = 401, description = "Unauthorized", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Bad origin", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Validation failed", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn template_preview(
    State(st): State<AppState>,
    _user: CurrentUser,
    ApiJson(body): ApiJson<TemplatePreviewRequest>,
) -> AppResult<Json<TemplatePreview>> {
    let mut errs = Vec::new();
    if body.template.chars().count() > 2000 {
        errs.push(FieldError::new("/template", "Template is at most 2000 characters."));
    }
    let idx = body.sample_index.unwrap_or(0);
    if idx < 0 {
        errs.push(FieldError::new("/sample_index", "sample_index must be >= 0."));
    }
    check_audience(&body.audience, "/audience", &mut errs);
    let mut conn = st.pool.acquire().await?;
    let product = store::overview::products(&mut conn, Some(body.product_id)).await?.into_iter().next();
    if product.is_none() {
        errs.push(FieldError::new("/product_id", format!("Product {} does not exist.", body.product_id)));
    }
    let (Some(product), true) = (product, errs.is_empty()) else { return Err(AppError::Validation(errs)) };
    let a = audience(&body.audience);
    let count = store::campaigns::audience_count(&mut conn, &a).await?;
    let (creator, sample_index) = if count > 0 {
        let i = i64::from(idx) % count;
        (store::campaigns::audience_nth(&mut conn, &a, i).await?, i32::try_from(i).unwrap_or(0))
    } else {
        (None, 0)
    };
    let (handle, name) = creator.as_ref().map_or(("handle", "Creator"), |c| (c.handle.as_str(), c.display_name.as_str()));
    let rendered = render(
        &body.template,
        &TemplateVars { handle, display_name: name, product: &product.name, commission_bps: product.commission_bps },
    );
    Ok(Json(TemplatePreview {
        rendered,
        creator: creator.map(|c| CreatorRef { id: c.id, handle: c.handle, display_name: c.display_name, tier: c.tier }),
        sample_index,
        audience_count: i32::try_from(count).unwrap_or(i32::MAX),
        unknown_variables: unknown_variables(&body.template),
    }))
}

#[utoipa::path(post, path = "/api/v1/campaigns/{id}/launch", tag = "campaigns", params(("id" = i64, Path, minimum = 1)),
    responses(
        (status = 200, description = "Running campaign", body = CampaignDto),
        (status = 401, description = "Unauthorized", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Bad origin", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not found", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "Already running or done", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Validation failed", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn launch(State(st): State<AppState>, _user: CurrentUser, PathId(id): PathId) -> AppResult<Json<CampaignDto>> {
    let mut tx = st.pool.begin().await?;
    let cur =
        store::campaigns::lock(&mut tx, id).await?.ok_or_else(|| AppError::NotFound(format!("Campaign {id} does not exist.")))?;
    let mut errs = Vec::new();
    unknown_var_errors(&cur.template, &mut errs);
    if !errs.is_empty() {
        return Err(AppError::Validation(errs));
    }
    let at = clock(&mut tx).await?.action_time();
    match cur.status.as_str() {
        "draft" => {
            let a: AudienceFilter = serde_json::from_value(cur.audience).unwrap_or_default();
            let n = store::campaigns::materialize(&mut tx, id, &audience(&a), at).await?;
            store::campaigns::set_status(&mut tx, id, "running", at, true).await?;
            tracing::info!(campaign_id = id, queued = n, "campaign launched");
        }
        "paused" => store::campaigns::set_status(&mut tx, id, "running", at, cur.launched_at.is_none()).await?,
        s => return Err(AppError::Conflict(format!("Campaign {id} is already {s}."))),
    }
    tx.commit().await?;
    let mut conn = st.pool.acquire().await?;
    Ok(Json(load(&mut conn, id).await?))
}

#[utoipa::path(post, path = "/api/v1/campaigns/{id}/pause", tag = "campaigns", params(("id" = i64, Path, minimum = 1)),
    responses(
        (status = 200, description = "Paused campaign", body = CampaignDto),
        (status = 401, description = "Unauthorized", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Bad origin", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not found", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "Not running", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn pause(State(st): State<AppState>, _user: CurrentUser, PathId(id): PathId) -> AppResult<Json<CampaignDto>> {
    let mut tx = st.pool.begin().await?;
    let cur =
        store::campaigns::lock(&mut tx, id).await?.ok_or_else(|| AppError::NotFound(format!("Campaign {id} does not exist.")))?;
    if cur.status != "running" {
        return Err(AppError::Conflict(format!("Campaign {id} is {}, not running.", cur.status)));
    }
    let at = clock(&mut tx).await?.action_time();
    store::campaigns::set_status(&mut tx, id, "paused", at, false).await?;
    tx.commit().await?;
    let mut conn = st.pool.acquire().await?;
    Ok(Json(load(&mut conn, id).await?))
}

#[utoipa::path(get, path = "/api/v1/campaigns/{id}/outbox", tag = "campaigns", params(("id" = i64, Path, minimum = 1), OutboxQuery),
    responses(
        (status = 200, description = "Messages, most recently changed first", body = OutboxPage),
        (status = 401, description = "Unauthorized", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not found", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn outbox(
    State(st): State<AppState>,
    _user: CurrentUser,
    PathId(id): PathId,
    ApiQuery(q): ApiQuery<OutboxQuery>,
) -> AppResult<Json<OutboxPage>> {
    let limit = clamp_limit(q.limit)?;
    let cursor = parse_cursor(q.cursor.as_deref())?;
    let mut conn = st.pool.acquire().await?;
    if !store::campaigns::exists(&mut conn, id).await? {
        return Err(AppError::NotFound(format!("Campaign {id} does not exist.")));
    }
    let mut rows = store::campaigns::outbox(&mut conn, id, q.state.map(|s| s.as_str()), cursor, limit + 1).await?;
    let next_cursor = if rows.len() > usize::try_from(limit).unwrap_or(50) {
        rows.truncate(usize::try_from(limit).unwrap_or(50));
        rows.last().map(|o| encode_cursor(o.updated_at, o.id))
    } else {
        None
    };
    let items = rows
        .into_iter()
        .map(|o| OutboxMessage {
            id: o.id,
            creator: CreatorRef { id: o.creator_id, handle: o.handle, display_name: o.display_name, tier: o.tier },
            state: o.state,
            queued_at: o.queued_at,
            sent_at: o.sent_at,
            resolved_at: o.resolved_at,
        })
        .collect();
    Ok(Json(OutboxPage { items, next_cursor }))
}
