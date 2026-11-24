//! HTTP layer: router, middleware, extractors. Handlers are thin: parse + validate, call
//! `store` (IO) and `domain` (rules), render. Add domain handlers in new modules here
//! (e.g. `http/things.rs`) and route them below; cover each with an integration test using `expect`.

pub mod auth;
pub mod calls;
pub mod engines;
pub mod health;
pub mod personas;
pub mod voices;
pub mod vow;

use axum::extract::{DefaultBodyLimit, FromRequest, Request};
use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post, put};
use axum::Router;
use serde::de::DeserializeOwned;
use sqlx::PgPool;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::trace::TraceLayer;

use crate::call::CallHub;
use crate::config::{Config, EngineMode};
use crate::engine::Engines;
use crate::error::{problem_response, AppError, AppResult};

/// Upload body limit on POST /api/voices only (10 MB clip + multipart overhead).
pub const UPLOAD_BODY_LIMIT: usize = 11 * 1024 * 1024;

/// Engine mode for NEW calls; RAM only, resets to the configured mode on restart.
pub struct ModeCell(RwLock<(EngineMode, chrono::DateTime<chrono::Utc>)>);

impl ModeCell {
    pub fn new(mode: EngineMode) -> Self {
        ModeCell(RwLock::new((mode, chrono::Utc::now())))
    }
    pub fn get(&self) -> EngineMode {
        self.0.read().map_or(EngineMode::Sim, |g| g.0)
    }
    pub fn set(&self, mode: EngineMode) -> AppResult<chrono::DateTime<chrono::Utc>> {
        let mut g = self.0.write().map_err(|_| AppError::internal("mode lock poisoned"))?;
        let now = chrono::Utc::now();
        *g = (mode, now);
        Ok(now)
    }
}

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub cfg: Arc<Config>,
    pub limiter: Arc<auth::LoginLimiter>,
    /// argon2id hash of a random string, verified when the email is unknown (constant work).
    pub dummy_hash: Arc<str>,
    pub engines: Arc<Engines>,
    pub hub: Arc<CallHub>,
    pub mode: Arc<ModeCell>,
    /// One latency probe at a time (409 otherwise).
    pub probe: Arc<tokio::sync::Mutex<()>>,
    pub booted_at: chrono::DateTime<chrono::Utc>,
    pub boot: Instant,
}

impl AppState {
    pub fn new(pool: PgPool, cfg: Config) -> AppResult<Self> {
        let dummy = auth::hash_new_password(&auth::new_token()?)?;
        let engines = Engines::new(&cfg).map_err(AppError::internal)?;
        Ok(AppState {
            pool,
            limiter: Arc::new(auth::LoginLimiter::new(10, 30, Duration::from_secs(60), 100_000)),
            dummy_hash: Arc::from(dummy),
            engines: Arc::new(engines),
            hub: Arc::new(CallHub::new(cfg.max_calls)),
            mode: Arc::new(ModeCell::new(cfg.engine_mode)),
            probe: Arc::new(tokio::sync::Mutex::new(())),
            booted_at: chrono::Utc::now(),
            boot: Instant::now(),
            cfg: Arc::new(cfg),
        })
    }
}

/// Request timeout: 60 s for clip uploads, 30 s for everything else (408 problem).
async fn request_timeout(req: Request, next: middleware::Next) -> Response {
    let upload = req.method() == Method::POST && req.uri().path() == "/api/voices";
    let limit = Duration::from_secs(if upload { 60 } else { 30 });
    match tokio::time::timeout(limit, next.run(req)).await {
        Ok(r) => r,
        Err(_) => problem_response(
            StatusCode::REQUEST_TIMEOUT,
            "timeout",
            "Request timed out",
            Some("The server took too long. Try again.".into()),
        ),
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
        .route("/api/personas", get(personas::list).post(personas::create))
        .route("/api/personas/{id}", patch(personas::update).delete(personas::delete))
        .route(
            "/api/voices",
            get(voices::list).post(voices::create).layer(DefaultBodyLimit::max(UPLOAD_BODY_LIMIT)),
        )
        .route("/api/voices/{id}", patch(voices::rename).delete(voices::delete))
        .route("/api/voices/{id}/preview", get(voices::preview))
        .route("/api/engines", get(engines::status))
        .route("/api/engines/mode", put(engines::set_mode))
        .route("/api/engines/probe", post(engines::probe))
        .route("/api/calls/tickets", post(calls::create_ticket))
        .route("/api/vow", get(vow::get))
        .route_layer(middleware::from_fn_with_state(state.clone(), auth::require_session));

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
        .route("/api/health", get(health::get))
        // The call socket authenticates itself (Origin + cookie + single-use ticket), in that order.
        .route("/api/calls/ws", get(calls::ws))
        .merge(protected)
        .route("/healthz", get(healthz))
        .fallback(not_found)
        .method_not_allowed_fallback(method_not_allowed)
        .layer(middleware::from_fn_with_state(state.clone(), auth::check_origin))
        .layer(SetResponseHeaderLayer::overriding(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
        .layer(cors)
        .layer(middleware::from_fn(request_timeout))
        .layer(TraceLayer::new_for_http().make_span_with(crate::logging::http_span))
        .with_state(state)
}
