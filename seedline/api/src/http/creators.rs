//! Creator CRM: list, drawer, patch, orders; product catalog.

use std::cmp::Ordering;

use axum::extract::State;
use axum::Json;

use super::dto::{
    CreatorDetail, CreatorListQuery, CreatorPage, CreatorPatch, CreatorRequest, CreatorRow, CreatorSort, CreatorVideo, OrderDto,
    OrderPage, PageQuery, Product, ProductList, RoiBreakdown, SortOrder, TimelineEvent,
};
use super::middleware::CurrentUser;
use super::{clamp_limit, parse_cursor, ApiJson, ApiQuery, AppState, PathId};
use crate::app::decide::{set_stage, Actor};
use crate::app::Clock;
use crate::domain::attribution::{payback_days, RoiEvent};
use crate::domain::stage::ALL_STAGES;
use crate::error::{AppError, AppResult, FieldError, Problem};
use crate::store::{self, creators::CreatorFilter, creators::CreatorRowDb, encode_cursor};

fn row_dto(r: &CreatorRowDb) -> CreatorRow {
    CreatorRow {
        id: r.id,
        handle: r.handle.clone(),
        display_name: r.display_name.clone(),
        tier: r.tier.clone(),
        stage: r.stage.clone(),
        followers: r.followers,
        posting_rate_bps: r.posting_rate_bps,
        gmv_30d_cents: r.gmv_30d_cents,
        cost_cents: r.cost_cents,
        attributed_gmv_cents: r.attributed_gmv_cents,
        roi_bps: r.roi_bps,
        last_activity_at: r.last_activity_at,
    }
}

fn tier_rank(t: &str) -> u8 {
    match t {
        "nano" => 0,
        "micro" => 1,
        "mid" => 2,
        _ => 3,
    }
}

fn stage_rank(s: &str) -> usize {
    ALL_STAGES.iter().position(|x| x.as_str() == s).unwrap_or(usize::MAX)
}

/// Compare optional keys with nulls last regardless of direction.
fn cmp_opt<T: Ord>(a: Option<T>, b: Option<T>, desc: bool) -> Ordering {
    match (a, b) {
        (Some(x), Some(y)) => {
            if desc {
                y.cmp(&x)
            } else {
                x.cmp(&y)
            }
        }
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

fn sort_rows(rows: &mut [CreatorRowDb], sort: CreatorSort, desc: bool) {
    rows.sort_by(|a, b| {
        let o = match sort {
            CreatorSort::Handle => cmp_opt(Some(&a.handle), Some(&b.handle), desc),
            CreatorSort::Tier => cmp_opt(Some(tier_rank(&a.tier)), Some(tier_rank(&b.tier)), desc),
            CreatorSort::Stage => cmp_opt(Some(stage_rank(&a.stage)), Some(stage_rank(&b.stage)), desc),
            CreatorSort::Followers => cmp_opt(Some(a.followers), Some(b.followers), desc),
            CreatorSort::PostingRateBps => cmp_opt(a.posting_rate_bps, b.posting_rate_bps, desc),
            CreatorSort::Gmv30dCents => cmp_opt(Some(a.gmv_30d_cents), Some(b.gmv_30d_cents), desc),
            CreatorSort::CostCents => cmp_opt(Some(a.cost_cents), Some(b.cost_cents), desc),
            CreatorSort::RoiBps => cmp_opt(a.roi_bps, b.roi_bps, desc),
            CreatorSort::LastActivityAt => cmp_opt(a.last_activity_at, b.last_activity_at, desc),
        };
        o.then(a.id.cmp(&b.id))
    });
}

#[utoipa::path(get, path = "/api/v1/creators", tag = "creators", params(CreatorListQuery),
    responses(
        (status = 200, description = "A page of creators", body = CreatorPage),
        (status = 401, description = "Unauthorized", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Validation failed", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn list(
    State(st): State<AppState>,
    _user: CurrentUser,
    ApiQuery(q): ApiQuery<CreatorListQuery>,
) -> AppResult<Json<CreatorPage>> {
    let page = q.page.unwrap_or(1);
    let page_size = q.page_size.unwrap_or(50);
    if !(1..=100_000).contains(&page) {
        return Err(AppError::validation("/query/page", "page must be >= 1."));
    }
    if !(1..=200).contains(&page_size) {
        return Err(AppError::validation("/query/page_size", "page_size must be between 1 and 200."));
    }
    if q.category.iter().any(|c| c.len() > 40) {
        return Err(AppError::validation("/query/category", "category is at most 40 characters."));
    }
    if q.q.as_ref().is_some_and(|s| s.chars().count() > 80) {
        return Err(AppError::validation("/query/q", "q is at most 80 characters."));
    }
    let f = CreatorFilter {
        tiers: q.tier.iter().map(|t| t.as_str().to_string()).collect(),
        stages: q.stage.iter().map(|s| s.as_str().to_string()).collect(),
        categories: q.category.clone(),
        roi_min_bps: q.roi_min_bps,
        roi_max_bps: q.roi_max_bps,
        q_pattern: q.q.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(store::requests::like_pattern),
        id: None,
    };
    let mut conn = st.pool.acquire().await?;
    let mut rows = store::creators::list(&mut conn, &f).await?;
    sort_rows(&mut rows, q.sort.unwrap_or(CreatorSort::RoiBps), q.order.unwrap_or(SortOrder::Desc) == SortOrder::Desc);
    let total = rows.len();
    let start = usize::try_from((page - 1) * page_size).unwrap_or(usize::MAX);
    let items = rows.iter().skip(start).take(usize::try_from(page_size).unwrap_or(50)).map(row_dto).collect();
    Ok(Json(CreatorPage {
        items,
        page: i32::try_from(page).unwrap_or(i32::MAX),
        page_size: i32::try_from(page_size).unwrap_or(50),
        total: i32::try_from(total).unwrap_or(i32::MAX),
    }))
}

async fn load_detail(conn: &mut sqlx::PgConnection, id: i64) -> AppResult<CreatorDetail> {
    let f = CreatorFilter { id: Some(id), ..Default::default() };
    let r = store::creators::list(conn, &f)
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| AppError::NotFound(format!("Creator {id} does not exist.")))?;
    let timeline = store::creators::timeline(conn, id)
        .await?
        .into_iter()
        .map(|t| TimelineEvent { stage: t.stage, at: t.at, actor: t.actor_label })
        .collect();
    let reqs = store::creators::requests(conn, id).await?;
    let mut events: Vec<RoiEvent> =
        reqs.iter().filter_map(|q| q.shipped_at.map(|at| RoiEvent::Shipped { at, cost_cents: q.cost_cents })).collect();
    events.extend(store::creators::attributed_orders(conn, id).await?.into_iter().map(|o| RoiEvent::Order {
        at: o.ordered_at,
        gmv_cents: o.gmv_cents,
        commission_cents: o.commission_cents,
    }));
    let videos = store::creators::videos(conn, id)
        .await?
        .into_iter()
        .map(|v| CreatorVideo {
            id: v.id,
            product_name: v.product_name,
            posted_at: v.posted_at,
            views: v.views,
            orders: i32::try_from(v.orders).unwrap_or(i32::MAX),
            gmv_cents: v.gmv_cents,
        })
        .collect();
    Ok(CreatorDetail {
        row: row_dto(&r),
        avg_views: r.avg_views,
        categories: r.categories.clone(),
        open_samples: i32::try_from(r.open_samples).unwrap_or(i32::MAX),
        tags: r.tags.clone(),
        notes: r.notes.clone(),
        roi: RoiBreakdown {
            sample_cogs_cents: r.sample_cogs_cents,
            shipping_cents: r.shipping_cents,
            commission_cents: r.commission_cents,
            payback_days: payback_days(&events),
        },
        timeline,
        requests: reqs
            .into_iter()
            .map(|q| CreatorRequest {
                id: q.id,
                product_name: q.product_name,
                requested_at: q.requested_at,
                status: q.status,
                attributed_gmv_cents: q.attributed_gmv_cents,
            })
            .collect(),
        videos,
    })
}

#[utoipa::path(get, path = "/api/v1/creators/{id}", tag = "creators", params(("id" = i64, Path, minimum = 1)),
    responses(
        (status = 200, description = "Creator detail", body = CreatorDetail),
        (status = 401, description = "Unauthorized", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not found", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn detail(State(st): State<AppState>, _user: CurrentUser, PathId(id): PathId) -> AppResult<Json<CreatorDetail>> {
    let mut conn = st.pool.acquire().await?;
    Ok(Json(load_detail(&mut conn, id).await?))
}

fn valid_tag(t: &str) -> bool {
    let b = t.as_bytes();
    (1..=24).contains(&b.len())
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

#[utoipa::path(patch, path = "/api/v1/creators/{id}", tag = "creators", params(("id" = i64, Path, minimum = 1)),
    request_body = CreatorPatch,
    responses(
        (status = 200, description = "Updated creator detail", body = CreatorDetail),
        (status = 401, description = "Unauthorized", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Bad origin", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not found", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Validation failed", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn patch(
    State(st): State<AppState>,
    user: CurrentUser,
    PathId(id): PathId,
    ApiJson(body): ApiJson<CreatorPatch>,
) -> AppResult<Json<CreatorDetail>> {
    let mut errs = Vec::new();
    if body.notes.is_none() && body.tags.is_none() && body.stage.is_none() {
        errs.push(FieldError::new("", "Send at least one of notes, tags or stage."));
    }
    if body.notes.as_ref().is_some_and(|n| n.chars().count() > 4000) {
        errs.push(FieldError::new("/notes", "Notes are at most 4000 characters."));
    }
    if let Some(tags) = &body.tags {
        if tags.len() > 20 {
            errs.push(FieldError::new("/tags", "At most 20 tags."));
        }
        for (i, t) in tags.iter().enumerate() {
            if !valid_tag(t) {
                errs.push(FieldError::new(format!("/tags/{i}"), "Tags are lowercase letters, digits and dashes (max 24)."));
            } else if tags[..i].contains(t) {
                errs.push(FieldError::new(format!("/tags/{i}"), "Tags must be unique."));
            }
        }
    }
    if !errs.is_empty() {
        return Err(AppError::Validation(errs));
    }
    let mut tx = st.pool.begin().await?;
    if !store::creators::exists(&mut tx, id).await? {
        return Err(AppError::NotFound(format!("Creator {id} does not exist.")));
    }
    store::creators::update_profile(&mut tx, id, body.notes.as_deref(), body.tags.as_deref()).await?;
    if let Some(stage) = body.stage {
        let sim = store::sim::state(&mut tx).await?.ok_or_else(|| AppError::Internal("simulator is not initialised".into()))?;
        let at = Clock { epoch: sim.epoch, day: sim.current_day }.action_time();
        set_stage(&mut tx, id, stage, at, &Actor { user_id: user.id, display_name: &user.display_name }).await?;
    }
    tx.commit().await?;
    let mut conn = st.pool.acquire().await?;
    Ok(Json(load_detail(&mut conn, id).await?))
}

#[utoipa::path(get, path = "/api/v1/creators/{id}/orders", tag = "creators",
    params(("id" = i64, Path, minimum = 1), PageQuery),
    responses(
        (status = 200, description = "Orders, newest first", body = OrderPage),
        (status = 401, description = "Unauthorized", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not found", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn orders(
    State(st): State<AppState>,
    _user: CurrentUser,
    PathId(id): PathId,
    ApiQuery(q): ApiQuery<PageQuery>,
) -> AppResult<Json<OrderPage>> {
    let limit = clamp_limit(q.limit)?;
    let cursor = parse_cursor(q.cursor.as_deref())?;
    let mut conn = st.pool.acquire().await?;
    if !store::creators::exists(&mut conn, id).await? {
        return Err(AppError::NotFound(format!("Creator {id} does not exist.")));
    }
    let mut rows = store::creators::orders(&mut conn, id, cursor, limit + 1).await?;
    let next_cursor = if rows.len() > usize::try_from(limit).unwrap_or(50) {
        rows.truncate(usize::try_from(limit).unwrap_or(50));
        rows.last().map(|o| encode_cursor(o.ordered_at, o.id))
    } else {
        None
    };
    let items = rows
        .into_iter()
        .map(|o| OrderDto {
            id: o.id,
            ordered_at: o.ordered_at,
            video_id: o.video_id,
            product_name: o.product_name,
            qty: o.qty,
            gmv_cents: o.gmv_cents,
            commission_cents: o.commission_cents,
            attributed: o.attributed,
        })
        .collect();
    Ok(Json(OrderPage { items, next_cursor }))
}

#[utoipa::path(get, path = "/api/v1/products", tag = "products",
    responses(
        (status = 200, description = "All products", body = ProductList),
        (status = 401, description = "Unauthorized", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn products(State(st): State<AppState>, _user: CurrentUser) -> AppResult<Json<ProductList>> {
    let mut conn = st.pool.acquire().await?;
    let items = store::overview::products(&mut conn, None)
        .await?
        .into_iter()
        .map(|p| Product {
            id: p.id,
            sku: p.sku,
            name: p.name,
            category: p.category,
            price_cents: p.price_cents,
            cogs_cents: p.cogs_cents,
            shipping_cents: p.shipping_cents,
            commission_bps: p.commission_bps,
            sample_stock: p.sample_stock,
        })
        .collect();
    Ok(Json(ProductList { items }))
}
