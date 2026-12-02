//! POST /sim/advance.

use axum::extract::State;
use axum::Json;

use super::dto::{SimAdvanceRequest, SimAdvanceResult};
use super::middleware::CurrentUser;
use super::{ApiJson, AppState};
use crate::adapter::SimShop;
use crate::app::advance::advance as run_advance;
use crate::error::{AppError, AppResult, Problem};
use crate::store;

#[utoipa::path(post, path = "/api/v1/sim/advance", tag = "sim", request_body = SimAdvanceRequest,
    responses(
        (status = 200, description = "Advanced", body = SimAdvanceResult),
        (status = 401, description = "Unauthorized", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Bad origin", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "Advance in progress", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Validation failed", body = Problem, content_type = "application/problem+json"),
    ))]
pub async fn advance(
    State(st): State<AppState>,
    _user: CurrentUser,
    ApiJson(body): ApiJson<SimAdvanceRequest>,
) -> AppResult<Json<SimAdvanceResult>> {
    if !(1..=30).contains(&body.days) {
        return Err(AppError::validation("/days", "days must be between 1 and 30."));
    }
    let Ok(_guard) = st.advance_lock.try_lock() else {
        return Err(AppError::Conflict("Another simulator advance is in progress.".into()));
    };
    let seed = {
        let mut conn = st.pool.acquire().await?;
        store::sim::state(&mut conn).await?.ok_or_else(|| AppError::Internal("simulator is not initialised".into()))?.seed
    };
    let t = run_advance(&st.pool, &SimShop { seed }, body.days, None).await?;
    tracing::info!(sim_day = t.sim_day, new_requests = t.new_requests, new_orders = t.new_orders, "simulator advanced");
    Ok(Json(SimAdvanceResult {
        sim_day: t.sim_day,
        new_requests: t.new_requests,
        auto_approved: t.auto_approved,
        auto_rejected: t.auto_rejected,
        samples_shipped: t.samples_shipped,
        new_videos: t.new_videos,
        new_orders: t.new_orders,
        invites_sent: t.invites_sent,
    }))
}
