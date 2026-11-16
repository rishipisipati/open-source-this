//! Router assembly.

use axum::http::{header, HeaderValue, Method};
use axum::middleware::from_fn_with_state;
use axum::response::IntoResponse;
use axum::routing::{get, post, put};
use axum::Router;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

use crate::error::AppError;
use crate::state::AppState;
use crate::{alerts, auth, devices, fleet, ingest, monitors, patches, runs, scripts};

pub fn router(state: AppState) -> Router {
    let protected = Router::new()
        .route("/api/auth/logout", post(auth::logout))
        .route("/api/auth/me", get(auth::me))
        .route("/api/fleet", get(fleet::snapshot))
        .route("/api/fleet/stream", get(fleet::stream))
        .route("/api/clients", get(devices::list_clients))
        .route("/api/devices", get(devices::list_devices))
        .route("/api/devices/{device_id}", get(devices::get_device))
        .route("/api/devices/{device_id}/samples", get(devices::get_samples))
        .route("/api/alerts", get(alerts::list))
        .route("/api/alerts/{alert_id}", get(alerts::detail))
        .route("/api/alerts/{alert_id}/ack", post(alerts::ack))
        .route("/api/alerts/{alert_id}/resolve", post(alerts::resolve))
        .route("/api/alerts/{alert_id}/reopen", post(alerts::reopen))
        .route("/api/monitors", get(monitors::list).post(monitors::create))
        .route("/api/monitors/{monitor_id}", put(monitors::update))
        .route("/api/scripts", get(scripts::list).post(scripts::create))
        .route("/api/scripts/{script_id}", put(scripts::update))
        .route("/api/runs", get(runs::list).post(runs::create))
        .route("/api/runs/{run_id}", get(runs::detail))
        .route("/api/runs/{run_id}/results/{device_id}", get(runs::output))
        .route("/api/patches", get(patches::list_patches))
        .route("/api/rollouts", get(patches::list_rollouts).post(patches::create_rollout))
        .route("/api/rollouts/{rollout_id}", get(patches::get_rollout).patch(patches::update_thresholds))
        .route("/api/rollouts/{rollout_id}/start", post(patches::start))
        .route("/api/rollouts/{rollout_id}/pause", post(patches::pause))
        .route("/api/rollouts/{rollout_id}/resume", post(patches::resume))
        .route("/api/rollouts/{rollout_id}/cancel", post(patches::cancel))
        .route_layer(from_fn_with_state(state.clone(), auth::require_session));

    // Cookie routes (including login) get the Origin CSRF check; the agent route is bearer-only.
    let cookie_routes = Router::new()
        .route("/api/auth/login", post(auth::login))
        .merge(protected)
        .layer(from_fn_with_state(state.clone(), auth::check_origin));

    let cors = match HeaderValue::from_str(&state.config.public_origin) {
        Ok(origin) => CorsLayer::new()
            .allow_origin(origin)
            .allow_credentials(true)
            .allow_methods([Method::GET, Method::POST, Method::PUT, Method::PATCH])
            .allow_headers([header::CONTENT_TYPE, header::HeaderName::from_static("last-event-id")]),
        Err(_) => CorsLayer::new(),
    };

    Router::new()
        .merge(cookie_routes)
        .route("/api/agent/checkin", post(ingest::checkin_handler))
        .route("/healthz", get(healthz))
        .fallback(|| async { AppError::NotFound("No such endpoint.".into()).into_response() })
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

/// Liveness + database reachability for container health checks (not part of the API contract).
async fn healthz(axum::extract::State(state): axum::extract::State<AppState>) -> impl IntoResponse {
    match sqlx::query_scalar!(r#"SELECT 1 AS "one!""#).fetch_one(&state.db).await {
        Ok(_) => (axum::http::StatusCode::OK, "ok"),
        Err(_) => (axum::http::StatusCode::SERVICE_UNAVAILABLE, "database unavailable"),
    }
}
