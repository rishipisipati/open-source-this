//! HTTP layer: router, middleware, extractors. Handlers are thin: parse + validate, call
//! `store` (IO) and `domain` (rules), render. Add domain handlers in new modules here
//! (e.g. `http/things.rs`) and route them below; cover each with an integration test using `expect`.

pub mod auth;
pub mod common;
pub mod documents;
pub mod matter;
pub mod privilege;
pub mod productions;
pub mod searching;
pub mod validations;

use axum::extract::{FromRequest, Request};
use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::Router;
use serde::de::DeserializeOwned;
use sqlx::PgPool;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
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
    /// Tantivy index of the active matter (derived; rebuilt from Postgres).
    pub index: Arc<crate::search::SearchIndex>,
    /// Current model scores by primary doc id, cached per model run.
    pub scores: Arc<std::sync::RwLock<Option<(i64, Arc<HashMap<i64, f32>>)>>>,
}

impl AppState {
    pub fn new(pool: PgPool, cfg: Config) -> AppResult<Self> {
        let dummy = auth::hash_new_password(&auth::new_token()?)?;
        let cfg_index_dir = cfg.index_dir.clone();
        Ok(AppState {
            pool,
            cfg: Arc::new(cfg),
            limiter: Arc::new(auth::LoginLimiter::new(
                10,
                30,
                Duration::from_secs(60),
                100_000,
            )),
            dummy_hash: Arc::from(dummy),
            index: Arc::new(crate::search::SearchIndex::new(cfg_index_dir)),
            scores: Arc::new(std::sync::RwLock::new(None)),
        })
    }

    /// Open or rebuild the search index for the active matter (no-op when there is none).
    pub async fn init_index(&self) -> AppResult<()> {
        if let Ok(ctx) = common::matter(self).await {
            self.index.open_or_rebuild(&self.pool, ctx.id).await?;
        }
        Ok(())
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

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        _: &S,
    ) -> Result<Self, Self::Rejection> {
        let q = parts.uri.query().unwrap_or("");
        serde_urlencoded_map(q).map(Params)
    }
}

fn serde_urlencoded_map(q: &str) -> AppResult<HashMap<String, String>> {
    axum::extract::Query::<HashMap<String, String>>::try_from_uri(
        &format!("/?{q}")
            .parse()
            .map_err(|_| AppError::BadRequest("Malformed query string.".into()))?,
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
    problem_response(
        StatusCode::NOT_FOUND,
        "not-found",
        "Not found",
        Some("No such endpoint.".into()),
    )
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
    match sqlx::query_scalar!("SELECT 1 AS \"one!\"")
        .fetch_one(&st.pool)
        .await
    {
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
        .route("/api/matter", get(matter::get_matter))
        .route("/api/matter/summary", get(matter::summary))
        .route("/api/matter/reindex", post(matter::reindex))
        .route("/api/jobs/{id}", get(matter::job))
        .route("/api/audit", get(matter::audit_list))
        .route("/api/search", post(searching::search))
        .route(
            "/api/saved-searches",
            get(searching::saved_list).post(searching::saved_create),
        )
        .route(
            "/api/saved-searches/{id}",
            axum::routing::delete(searching::saved_delete),
        )
        .route(
            "/api/batches",
            get(searching::batches_list).post(searching::batches_create),
        )
        .route("/api/batches/{id}/queue", get(searching::batch_queue))
        .route("/api/queue/prioritized", get(searching::prioritized))
        .route("/api/queue/next", get(searching::next))
        .route("/api/documents/{id}", get(documents::get))
        .route("/api/documents/{id}/codes", put(documents::put_codes))
        .route("/api/documents/{id}/thread", get(documents::thread))
        .route("/api/documents/{id}/near-dups", get(documents::near_dups))
        .route("/api/documents/{id}/diff", get(documents::diff))
        .route("/api/documents/{id}/why", get(documents::why))
        .route("/api/privilege/documents", get(privilege::documents))
        .route(
            "/api/privilege/log",
            get(privilege::log).post(privilege::create),
        )
        .route(
            "/api/privilege/log/{id}",
            axum::routing::patch(privilege::update).delete(privilege::delete),
        )
        .route(
            "/api/productions",
            get(productions::list).post(productions::create),
        )
        .route("/api/productions/preview", post(productions::preview))
        .route("/api/productions/{id}/download", get(productions::download))
        .route("/api/model", get(matter::model_card))
        .route("/api/model/train", post(matter::train))
        .route(
            "/api/validations",
            get(validations::list).post(validations::create),
        )
        .route("/api/validations/{id}", get(validations::get))
        .route(
            "/api/validations/{id}/items/{doc}",
            put(validations::record),
        )
        .route("/api/demo/auto-review", post(matter::auto_review))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            auth::require_session,
        ));

    let origins: Vec<HeaderValue> = state
        .cfg
        .app_origins
        .iter()
        .filter_map(|o| HeaderValue::from_str(o).ok())
        .collect();
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::list(origins))
        .allow_credentials(true)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PATCH,
            Method::PUT,
            Method::DELETE,
        ])
        .allow_headers([header::CONTENT_TYPE]);

    Router::new()
        .route("/api/auth/login", post(auth::login))
        .merge(protected)
        .route("/healthz", get(healthz))
        .fallback(not_found)
        .method_not_allowed_fallback(method_not_allowed)
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth::check_origin,
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
        .layer(cors)
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            Duration::from_secs(30),
        ))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
