//! HTTP layer: router, middleware, extractors. Handlers are thin: parse + validate, call
//! `store` (IO) and `domain` (rules), render. Add domain handlers in new modules here
//! (e.g. `http/things.rs`) and route them below; cover each with an integration test using `expect`.

pub mod auth;
pub mod engine;
pub mod graphs;
pub mod public;
pub mod versions;

use axum::extract::{DefaultBodyLimit, FromRequest, Request};
use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::Router;
use serde::de::DeserializeOwned;
use sqlx::PgPool;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tower_http::compression::CompressionLayer;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::TraceLayer;

use crate::config::Config;
use crate::error::{problem_response, AppError, AppResult};

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub cfg: Arc<Config>,
    pub limiter: Arc<auth::LoginLimiter>,
    /// argon2id hash of a random string, verified when the email is unknown (constant work).
    pub dummy_hash: Arc<str>,
    /// CPU slots for the engine (evaluate + thumbnails).
    pub engine: Arc<tokio::sync::Semaphore>,
    /// Evaluate rate limit (per user or IP).
    pub eval_limiter: Arc<engine::TokenBucket>,
    /// Rendered example thumbnails (static data, theme-neutral).
    pub example_svgs: Arc<Mutex<BTreeMap<&'static str, String>>>,
}

/// Request bodies above this answer 413.
pub const BODY_LIMIT: usize = 1 << 20;

impl AppState {
    pub fn new(pool: PgPool, cfg: Config) -> AppResult<Self> {
        let dummy = auth::hash_new_password(&auth::new_token()?)?;
        Ok(AppState {
            pool,
            limiter: Arc::new(auth::LoginLimiter::new(10, 30, Duration::from_secs(60), 100_000)),
            dummy_hash: Arc::from(dummy),
            engine: Arc::new(tokio::sync::Semaphore::new(cfg.engine_slots)),
            eval_limiter: Arc::new(engine::TokenBucket::new(cfg.eval_rate_per_sec, cfg.eval_burst, 100_000)),
            example_svgs: Arc::new(Mutex::new(BTreeMap::new())),
            cfg: Arc::new(cfg),
        })
    }
}

/// JSON body extractor whose rejections are problem+json (422 for shape errors).
pub struct ApiJson<T>(pub T);

impl<S, T> FromRequest<S> for ApiJson<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = AppError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        use axum::extract::rejection::JsonRejection;
        match axum::Json::<T>::from_request(req, state).await {
            Ok(axum::Json(v)) => Ok(ApiJson(v)),
            Err(JsonRejection::JsonDataError(e)) => Err(AppError::field("body", e.body_text())),
            Err(JsonRejection::MissingJsonContentType(_)) => Err(AppError::UnsupportedMediaType),
            Err(e) if e.status() == StatusCode::PAYLOAD_TOO_LARGE => Err(AppError::PayloadTooLarge),
            Err(e) => Err(AppError::BadRequest(e.body_text())),
        }
    }
}

/// Query string as a map; values are parsed per field so errors name the field.
pub struct Params(pub HashMap<String, String>);

impl<S: Send + Sync> axum::extract::FromRequestParts<S> for Params {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut axum::http::request::Parts, _: &S) -> Result<Self, Self::Rejection> {
        let q = parts.uri.query().unwrap_or("");
        serde_urlencoded_map(q).map(Params)
    }
}

fn serde_urlencoded_map(q: &str) -> AppResult<HashMap<String, String>> {
    axum::extract::Query::<HashMap<String, String>>::try_from_uri(
        &format!("/?{q}").parse().map_err(|_| AppError::BadRequest("Malformed query string.".into()))?,
    )
    .map(|axum::extract::Query(m)| m)
    .map_err(|_| AppError::BadRequest("Malformed query string.".into()))
}

/// Parse a path id; anything that is not a positive integer is a 404.
pub fn path_id(raw: &str, what: &str) -> AppResult<i64> {
    raw.parse::<i64>()
        .ok()
        .filter(|v| *v >= 1)
        .ok_or_else(|| AppError::NotFound(format!("{what} {raw} does not exist.")))
}

async fn not_found() -> Response {
    problem_response(StatusCode::NOT_FOUND, "not-found", "Not found", Some("No such endpoint.".into()))
}

async fn method_not_allowed() -> Response {
    problem_response(
        StatusCode::METHOD_NOT_ALLOWED,
        "method-not-allowed",
        "Method not allowed",
        Some("This endpoint does not support that method.".into()),
    )
}

/// Liveness + DB ping (outside the contract; ops probe).
async fn healthz(axum::extract::State(st): axum::extract::State<AppState>) -> Response {
    match sqlx::query_scalar!("SELECT 1 AS \"one!\"").fetch_one(&st.pool).await {
        Ok(_) => (StatusCode::OK, "ok").into_response(),
        Err(e) => {
            tracing::warn!(error = %e, "healthz db ping failed");
            (StatusCode::SERVICE_UNAVAILABLE, "db unavailable").into_response()
        }
    }
}

pub fn router(state: AppState) -> Router {
    // Everything here requires a session; handlers take `me: auth::CurrentUser`.
    let protected = Router::new()
        .route("/api/auth/logout", post(auth::logout))
        .route("/api/auth/me", get(auth::me))
        .route("/api/graphs", get(graphs::list).post(graphs::create))
        .route("/api/graphs/{id}", get(graphs::get).patch(graphs::update).delete(graphs::delete))
        .route("/api/graphs/{id}/duplicate", post(graphs::duplicate))
        .route("/api/graphs/{id}/thumbnail.svg", get(graphs::thumbnail))
        .route("/api/graphs/{id}/share", put(graphs::share))
        .route("/api/graphs/{id}/versions", get(versions::list).post(versions::snapshot))
        .route("/api/graphs/{id}/versions/{seq}", get(versions::get).patch(versions::rename))
        .route("/api/graphs/{id}/versions/{seq}/restore", post(versions::restore))
        .route_layer(middleware::from_fn_with_state(state.clone(), auth::require_session));

    // No session: shared graphs and built-in examples.
    let public = Router::new()
        .route("/api/public/graphs/{slug}", get(public::shared))
        .route("/api/examples", get(public::examples))
        .route("/api/examples/{key}/thumbnail.svg", get(public::example_thumbnail));

    // The engine: no session, no Origin check (no side effects), own rate limit.
    let engine = Router::new()
        .route("/api/evaluate", post(engine::evaluate))
        .route("/api/public/graphs/{slug}/evaluate", post(engine::evaluate_public))
        .route_layer(middleware::from_fn_with_state(state.clone(), engine::rate_limit));

    let origins: Vec<HeaderValue> = state
        .cfg
        .app_origins
        .iter()
        .filter_map(|o| HeaderValue::from_str(o).ok())
        .collect();
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::list(origins))
        .allow_credentials(true)
        .allow_methods([Method::GET, Method::POST, Method::PATCH, Method::PUT, Method::DELETE])
        .allow_headers([header::CONTENT_TYPE]);

    Router::new()
        .route("/api/auth/login", post(auth::login))
        .merge(protected)
        .merge(public)
        .route("/healthz", get(healthz))
        // CSRF Origin check on unsafe methods for every route added above (not evaluate).
        .layer(middleware::from_fn_with_state(state.clone(), auth::check_origin))
        .merge(engine)
        .fallback(not_found)
        .method_not_allowed_fallback(method_not_allowed)
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .layer(SetResponseHeaderLayer::overriding(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
        .layer(cors)
        .layer(CompressionLayer::new())
        .layer(TimeoutLayer::with_status_code(StatusCode::REQUEST_TIMEOUT, Duration::from_secs(30)))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
