//! Tranche API server: Axum + sqlx over the pure `tranche-engine` crate (ADR D1).

pub mod auth;
pub mod check;
pub mod classes;
pub mod companies;
pub mod config;
pub mod db;
pub mod dto;
pub mod error;
pub mod explain;
pub mod http;
pub mod imports;
pub mod ledger;
pub mod modeling;
pub mod openapi;
pub mod seed;
pub mod stakeholders;

use std::sync::Arc;
use std::time::Duration;

use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{middleware, Router};
use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::trace::TraceLayer;

pub use config::Config;

/// Shared state for handlers.
#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub cfg: Arc<Config>,
    pub throttle: Arc<auth::Throttle>,
}

impl AppState {
    pub fn new(pool: PgPool, cfg: Config) -> Self {
        AppState { pool, cfg: Arc::new(cfg), throttle: Arc::new(auth::Throttle::default()) }
    }
}

/// Embedded migrations (`api/migrations`).
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

pub async fn connect(cfg: &Config) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new().max_connections(cfg.db_max_connections).acquire_timeout(Duration::from_secs(10)).connect(&cfg.database_url).await
}

async fn not_found() -> impl IntoResponse {
    error::ApiError::not_found().detail("No such API route.")
}

async fn healthz(axum::extract::State(st): axum::extract::State<AppState>) -> impl IntoResponse {
    match sqlx::query_scalar!("SELECT 1 AS \"one!\"").fetch_one(&st.pool).await {
        Ok(_) => (StatusCode::OK, "ok"),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "database unavailable"),
    }
}

/// The full HTTP application: `/api/*` plus `/healthz`.
pub fn router(state: AppState) -> Router {
    let cid = "/companies/{companyId}";
    let api = Router::new()
        .route("/auth/status", get(auth::status))
        .route("/auth/login", post(auth::login))
        .route("/auth/logout", post(auth::logout))
        .route("/auth/me", get(auth::me))
        .route("/companies", get(companies::list).post(companies::create))
        .route("/demo-data", post(companies::demo))
        .route(cid, get(companies::get).patch(companies::update).delete(companies::delete))
        .route(&format!("{cid}/cap-table"), get(companies::cap_table))
        .route(&format!("{cid}/transactions"), get(ledger::list).post(ledger::create))
        .route(&format!("{cid}/transactions/validate"), post(ledger::validate))
        .route(&format!("{cid}/transactions.csv"), get(ledger::export_csv))
        .route(&format!("{cid}/transactions/{{transactionId}}"), get(ledger::get))
        .route(&format!("{cid}/transactions/{{transactionId}}/correction"), post(ledger::correct))
        .route(&format!("{cid}/transactions/{{transactionId}}/void"), post(ledger::void))
        .route(&format!("{cid}/grants"), get(ledger::grants))
        .route(&format!("{cid}/safes"), get(ledger::safes))
        .route(&format!("{cid}/stakeholders"), get(stakeholders::list).post(stakeholders::create))
        .route(&format!("{cid}/stakeholders/{{stakeholderId}}"), get(stakeholders::get).patch(stakeholders::update).delete(stakeholders::delete))
        .route(&format!("{cid}/share-classes"), get(classes::list).post(classes::create))
        .route(&format!("{cid}/share-classes/{{shareClassId}}"), axum::routing::patch(classes::update).delete(classes::delete))
        .route(&format!("{cid}/scenarios"), get(modeling::list).post(modeling::create))
        .route(&format!("{cid}/scenarios/{{scenarioId}}"), get(modeling::get).put(modeling::save).delete(modeling::delete))
        .route(&format!("{cid}/waterfall"), get(modeling::get_waterfall))
        .route(&format!("{cid}/explain"), get(explain::explain))
        .route(&format!("{cid}/imports"), post(imports::upload).layer(imports::body_limit()))
        .route(&format!("{cid}/imports/{{importId}}/validate"), post(imports::validate))
        .route(&format!("{cid}/imports/{{importId}}/commit"), post(imports::commit))
        .route(&format!("{cid}/imports/{{importId}}/undo"), post(imports::undo))
        .fallback(not_found)
        .layer(middleware::from_fn(auth::refresh_cookie))
        .layer(middleware::from_fn_with_state(state.clone(), http::csrf));

    let mut app = Router::new().nest("/api", api).route("/healthz", get(healthz)).with_state(state.clone());
    if !state.cfg.cors_origins.is_empty() {
        let origins: Vec<HeaderValue> = state.cfg.cors_origins.iter().filter_map(|o| HeaderValue::from_str(o).ok()).collect();
        app = app.layer(
            CorsLayer::new()
                .allow_origin(AllowOrigin::list(origins))
                .allow_credentials(true)
                .allow_methods([Method::GET, Method::POST, Method::PUT, Method::PATCH, Method::DELETE])
                .allow_headers([header::CONTENT_TYPE, header::IF_MATCH, header::IF_NONE_MATCH, "idempotency-key".parse().unwrap_or(header::ACCEPT)])
                .expose_headers([header::ETAG, header::LOCATION, header::CONTENT_DISPOSITION, header::RETRY_AFTER, "x-request-id".parse().unwrap_or(header::ACCEPT)]),
        );
    }
    app.layer(TraceLayer::new_for_http()).layer(middleware::from_fn(http::request_id))
}
