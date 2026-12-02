//! Triage inbox: GET /requests, GET /requests/{id}/explanation, POST decision, POST bulk-decision.

use axum::extract::State;
use axum::Json;

use super::dto::{
    BulkDecisionRequest, BulkDecisionResult, BulkItem, CreatorRef, DecidedBy, DecisionRequest, Explanation, ProductRef,
    RequestListQuery, RequestPage, SampleRequestDto,
};
use super::middleware::CurrentUser;
use super::{clamp_limit, parse_cursor, ApiJson, ApiQuery, AppState, PathId};
use crate::app::decide::{decide as run_decide, Actor};
use crate::app::Clock;
use crate::domain::rules::{evaluate, explain as explain_rules, Rule};
use crate::error::{AppError, AppResult, Problem};
use crate::store::{self, encode_cursor, requests::RequestFilter, requests::RequestRow};

pub struct Live {
    pub version: Option<i32>,
    pub rules: Vec<Rule>,
}

pub async fn load_live(conn: &mut sqlx::PgConnection) -> AppResult<Live> {
    Ok(store::rules::live(conn)
        .await?
        .map_or(Live { version: None, rules: Vec::new() }, |l| Live { version: Some(l.version), rules: l.rules }))
}

pub fn to_dto(r: RequestRow, live: &Live) -> SampleRequestDto {
    let verdict = match (&r.verdict_trace, r.status.as_str()) {
        (Some(v), s) if s != "pending" => v.clone(),
        _ => evaluate(&live.rules, &r.snapshot, live.version).verdict,
    };
    let decided_by = r.decided_at.map(|at| DecidedBy {
        kind: if r.decider_name.is_some() { "user" } else { "rule" }.to_string(),
        user_display_name: r.decider_name.clone(),
        rule_set_version: r.decided_by_rule_version,
        decided_at: at,
    });
    SampleRequestDto {
        id: r.id,
        requested_at: r.requested_at,
        status: r.status,
        creator: CreatorRef { id: r.creator_id, handle: r.handle, display_name: r.display_name, tier: r.tier },
        product: ProductRef { id: r.product_id, sku: r.sku, name: r.product_name, category: r.category },
        snapshot: r.snapshot,
        cogs_cents: r.cogs_cents,
        shipping_cents: r.shipping_cents,
        verdict,
        decided_by,
    }
}

pub async fn load_one(conn: &mut sqlx::PgConnection, id: i64) -> AppResult<SampleRequestDto> {
    let row = store::requests::list(conn, &RequestFilter::default(), None, Some(1), Some(id))
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| AppError::NotFound(format!("Request {id} does not exist.")))?;
    let live = load_live(conn).await?;
    Ok(to_dto(row, &live))
}

#[utoipa::path(get, path = "/api/v1/requests", tag = "requests", params(RequestListQuery),
    responses(
        (status = 200, description = "A page of requests", body = RequestPage),
        (status = 401, description = "Unauthorized", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Validation failed", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn list(
    State(st): State<AppState>,
    _user: CurrentUser,
    ApiQuery(q): ApiQuery<RequestListQuery>,
) -> AppResult<Json<RequestPage>> {
    let limit = clamp_limit(q.limit)?;
    let cursor = parse_cursor(q.cursor.as_deref())?;
    if q.category.as_ref().is_some_and(|c| c.len() > 40) {
        return Err(AppError::validation("/query/category", "category is at most 40 characters."));
    }
    if q.q.as_ref().is_some_and(|s| s.chars().count() > 80) {
        return Err(AppError::validation("/query/q", "q is at most 80 characters."));
    }
    let f = RequestFilter {
        status: q.status.map(|s| s.as_str().to_string()),
        tier: q.tier.map(|t| t.as_str().to_string()),
        category: q.category.filter(|c| !c.is_empty()),
        q_pattern: q.q.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(store::requests::like_pattern),
    };
    let mut conn = st.pool.acquire().await?;
    let live = load_live(&mut conn).await?;
    let (dtos, total) = if let Some(verdict) = q.verdict {
        // verdict is computed in Rust (live rules on read), so filter then page in memory
        let all: Vec<SampleRequestDto> = store::requests::list(&mut conn, &f, None, None, None)
            .await?
            .into_iter()
            .map(|r| to_dto(r, &live))
            .filter(|d| d.verdict.action == verdict)
            .collect();
        let total = all.len();
        let page: Vec<SampleRequestDto> = all
            .into_iter()
            .filter(|d| cursor.is_none_or(|(t, id)| (d.requested_at, d.id) < (t, id)))
            .take(usize::try_from(limit + 1).unwrap_or(51))
            .collect();
        (page, total)
    } else {
        let rows = store::requests::list(&mut conn, &f, cursor, Some(limit + 1), None).await?;
        let total = usize::try_from(store::requests::count(&mut conn, &f).await?).unwrap_or(0);
        (rows.into_iter().map(|r| to_dto(r, &live)).collect(), total)
    };
    let mut items = dtos;
    let next_cursor = if items.len() > usize::try_from(limit).unwrap_or(50) {
        items.truncate(usize::try_from(limit).unwrap_or(50));
        items.last().map(|d| encode_cursor(d.requested_at, d.id))
    } else {
        None
    };
    Ok(Json(RequestPage { items, next_cursor, total: i32::try_from(total).unwrap_or(i32::MAX) }))
}

#[utoipa::path(get, path = "/api/v1/requests/{id}/explanation", tag = "requests",
    params(("id" = i64, Path, minimum = 1)),
    responses(
        (status = 200, description = "Explanation", body = Explanation),
        (status = 401, description = "Unauthorized", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not found", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn explain(State(st): State<AppState>, _user: CurrentUser, PathId(id): PathId) -> AppResult<Json<Explanation>> {
    let mut conn = st.pool.acquire().await?;
    let row = store::requests::list(&mut conn, &RequestFilter::default(), None, Some(1), Some(id))
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| AppError::NotFound(format!("Request {id} does not exist.")))?;
    // pending: live version now; decided: the version that decided it, re-run on the frozen snapshot
    let (version, rules, evaluated_at) = match (&row.verdict_trace, row.decided_at) {
        (Some(v), Some(at)) if row.status != "pending" => {
            let rules = match v.rule_set_version {
                Some(ver) => store::rules::get(&mut conn, None, Some(ver)).await?.map(|r| r.rules).unwrap_or_default(),
                None => Vec::new(),
            };
            (v.rule_set_version, rules, at)
        }
        _ => {
            let live = load_live(&mut conn).await?;
            let sim =
                store::sim::state(&mut conn).await?.ok_or_else(|| AppError::Internal("simulator is not initialised".into()))?;
            (live.version, live.rules, Clock { epoch: sim.epoch, day: sim.current_day }.action_time())
        }
    };
    let (matched, trace) = explain_rules(&rules, &row.snapshot);
    let rule = matched.and_then(|i| rules.get(i));
    Ok(Json(Explanation {
        request_id: id,
        rule_set_version: version,
        action: rule.map_or(crate::domain::rules::RuleAction::SendToReview, |r| r.action),
        matched_rule_id: rule.map(|r| r.id.clone()),
        evaluated_at,
        rules: trace,
    }))
}

async fn clock(st: &AppState) -> AppResult<Clock> {
    let mut conn = st.pool.acquire().await?;
    let sim = store::sim::state(&mut conn).await?.ok_or_else(|| AppError::Internal("simulator is not initialised".into()))?;
    Ok(Clock { epoch: sim.epoch, day: sim.current_day })
}

#[utoipa::path(post, path = "/api/v1/requests/{id}/decision", tag = "requests",
    params(("id" = i64, Path, minimum = 1)), request_body = DecisionRequest,
    responses(
        (status = 200, description = "Updated request", body = SampleRequestDto),
        (status = 401, description = "Unauthorized", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Bad origin", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not found", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "Wrong state or no stock", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Validation failed", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn decide(
    State(st): State<AppState>,
    user: CurrentUser,
    PathId(id): PathId,
    ApiJson(body): ApiJson<DecisionRequest>,
) -> AppResult<Json<SampleRequestDto>> {
    let at = clock(&st).await?.action_time();
    let actor = Actor { user_id: user.id, display_name: &user.display_name };
    let mut tx = st.pool.begin().await?;
    run_decide(&mut tx, id, body.decision, &actor, at).await?;
    tx.commit().await?;
    let mut conn = st.pool.acquire().await?;
    Ok(Json(load_one(&mut conn, id).await?))
}

#[utoipa::path(post, path = "/api/v1/requests/bulk-decision", tag = "requests", request_body = BulkDecisionRequest,
    responses(
        (status = 200, description = "Per-item results", body = BulkDecisionResult),
        (status = 401, description = "Unauthorized", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Bad origin", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Validation failed", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn bulk_decide(
    State(st): State<AppState>,
    user: CurrentUser,
    ApiJson(body): ApiJson<BulkDecisionRequest>,
) -> AppResult<Json<BulkDecisionResult>> {
    if body.ids.is_empty() || body.ids.len() > 200 {
        return Err(AppError::validation("/ids", "Send between 1 and 200 ids."));
    }
    let mut seen = std::collections::BTreeSet::new();
    if let Some(i) = body.ids.iter().position(|id| !seen.insert(*id)) {
        return Err(AppError::validation(format!("/ids/{i}"), "Ids must be unique."));
    }
    let at = clock(&st).await?.action_time();
    let actor = Actor { user_id: user.id, display_name: &user.display_name };
    let mut results = Vec::with_capacity(body.ids.len());
    let (mut ok_n, mut fail_n) = (0, 0);
    for id in body.ids {
        let mut tx = st.pool.begin().await?;
        match run_decide(&mut tx, id, body.decision, &actor, at).await {
            Ok(status) => {
                tx.commit().await?;
                ok_n += 1;
                results.push(BulkItem { id, ok: true, status: Some(status), error: None });
            }
            Err(e) => {
                tx.rollback().await?;
                fail_n += 1;
                let (status, msg) = match e {
                    AppError::NotFound(m) => (None, m),
                    AppError::Conflict(m) => {
                        let mut c = st.pool.acquire().await?;
                        let s = store::requests::lock(&mut c, id).await?.map(|r| r.status);
                        (s, m)
                    }
                    other => return Err(other),
                };
                results.push(BulkItem { id, ok: false, status, error: Some(msg) });
            }
        }
    }
    Ok(Json(BulkDecisionResult { succeeded: ok_n, failed: fail_n, results }))
}
