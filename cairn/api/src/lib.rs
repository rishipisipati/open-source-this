//! Cairn API: K–6 math screener and progress monitor (Rasch CAT).

pub mod auth;
pub mod bootstrap;
pub mod config;
pub mod db;
pub mod engine;
pub mod error;
pub mod openapi;
pub mod routes;
pub mod seed;

use std::sync::Arc;

use axum::http::{header, HeaderValue, Method};
use axum::middleware::from_fn_with_state;
use axum::routing::{get, post, put};
use axum::Router;
use sqlx::PgPool;
use tokio::sync::Semaphore;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::trace::TraceLayer;

use crate::config::Config;
use crate::error::{ApiError, ApiResult};

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub cfg: Arc<Config>,
    pub limiter: Arc<auth::RateLimiter>,
    /// argon2 verification runs on at most 2 blocking threads (2 CPUs).
    pub hash_sem: Arc<Semaphore>,
    pub dummy_hash: Arc<str>,
}

impl AppState {
    pub fn new(pool: PgPool, cfg: Config) -> ApiResult<AppState> {
        Ok(AppState {
            pool,
            cfg: Arc::new(cfg),
            limiter: Arc::new(auth::RateLimiter::default()),
            hash_sem: Arc::new(Semaphore::new(2)),
            dummy_hash: Arc::from(auth::dummy_hash()?),
        })
    }
}

async fn not_found() -> ApiError {
    ApiError::not_found()
}

pub fn app(state: AppState) -> Router {
    use routes::{auth as a, classes as c, items as i, sessions as s, settings as st, students as sd};

    let protected = Router::new()
        .route("/auth/me", get(a::me))
        .route("/classes", get(c::list_classes))
        .route("/classes/{class_id}/overview", get(c::class_overview))
        .route("/students/{student_id}", get(sd::get_student))
        .route("/students/{student_id}/goal", put(sd::put_goal))
        .route("/students/{student_id}/interventions", post(sd::start_intervention))
        .route("/interventions/{intervention_id}/end", post(sd::end_intervention))
        .route("/test-sessions", post(s::create_session))
        .route("/test-sessions/{session_id}", get(s::get_session))
        .route("/test-sessions/{session_id}/responses", post(s::submit_response))
        .route("/test-sessions/{session_id}/trace", get(s::get_trace))
        .route("/test-sessions/{session_id}/simulate", post(s::simulate))
        .route("/items", get(i::list_items))
        .route("/items/histogram", get(i::histogram))
        .route("/items/{item_id}", get(i::get_item))
        .route("/item-templates", get(i::list_templates))
        .route("/item-templates/{template_id}/generate", post(i::generate))
        .route("/settings", get(st::get_settings).put(st::put_settings))
        .route("/settings/tier-cuts/preview", post(st::preview))
        .route_layer(from_fn_with_state(state.clone(), auth::require_auth));

    let api = Router::new()
        .route("/auth/login", post(a::login))
        .route("/auth/logout", post(a::logout))
        .merge(protected)
        .fallback(not_found)
        .layer(from_fn_with_state(state.clone(), auth::check_origin));

    let origins: Vec<HeaderValue> =
        state.cfg.allowed_origins.iter().filter_map(|o| HeaderValue::from_str(o).ok()).collect();
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::list(origins))
        .allow_credentials(true)
        .allow_methods([Method::GET, Method::POST, Method::PUT])
        .allow_headers([header::CONTENT_TYPE]);

    Router::new()
        .nest("/api/v1", api)
        .route("/healthz", get(|| async { "ok" }))
        .fallback(not_found)
        .layer(SetResponseHeaderLayer::overriding(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")))
        .layer(SetResponseHeaderLayer::if_not_present(header::CACHE_CONTROL, HeaderValue::from_static("no-store")))
        .layer(SetResponseHeaderLayer::overriding(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer")))
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
