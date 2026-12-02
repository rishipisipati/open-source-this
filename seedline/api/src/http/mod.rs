//! HTTP layer: router, extractors, middleware wiring and the utoipa OpenAPI document.

pub mod auth;
pub mod campaigns;
pub mod creators;
pub mod dto;
pub mod middleware;
pub mod overview;
pub mod requests;
pub mod rules;
pub mod sim;

use std::sync::Arc;

use axum::extract::rejection::JsonRejection;
use axum::extract::{FromRequest, FromRequestParts, Request};
use axum::http::request::Parts;
use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::de::DeserializeOwned;
use sqlx::PgPool;
use tokio::sync::{Mutex, Semaphore};
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::trace::TraceLayer;
use utoipa::OpenApi;

use crate::app::auth::RateLimiter;
use crate::config::Config;
use crate::error::{AppError, FieldError};

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub cfg: Arc<Config>,
    pub limiter: Arc<RateLimiter>,
    /// argon2 runs on the blocking pool, at most 2 at a time.
    pub hash_permits: Arc<Semaphore>,
    pub dummy_hash: Arc<String>,
    pub advance_lock: Arc<Mutex<()>>,
}

impl AppState {
    pub fn new(pool: PgPool, cfg: Config) -> Self {
        Self {
            pool,
            cfg: Arc::new(cfg),
            limiter: Arc::new(RateLimiter::default()),
            hash_permits: Arc::new(Semaphore::new(2)),
            dummy_hash: Arc::new(crate::app::auth::dummy_hash()),
            advance_lock: Arc::new(Mutex::new(())),
        }
    }
}

/// JSON body extractor whose rejections become problem+json (415 / 422 with a JSON pointer).
pub struct ApiJson<T>(pub T);

fn serde_path_to_pointer(path: &str) -> String {
    let mut out = String::new();
    for seg in path.split('.') {
        if seg.is_empty() {
            continue;
        }
        let (name, rest) = seg.split_once('[').map_or((seg, ""), |(a, b)| (a, b));
        if !name.is_empty() {
            out.push('/');
            out.push_str(name);
        }
        for idx in rest.split('[') {
            let idx = idx.trim_end_matches(']');
            if !idx.is_empty() {
                out.push('/');
                out.push_str(idx);
            }
        }
    }
    out
}

fn json_error(text: &str) -> FieldError {
    // axum: "Failed to deserialize the JSON body into the target type: rules[0].action: unknown variant ..."
    let detail = text.split_once("target type: ").map_or(text, |(_, r)| r);
    match detail.split_once(": ") {
        Some((path, msg)) if !path.contains(' ') => FieldError::new(serde_path_to_pointer(path), msg),
        _ => FieldError::new("", detail),
    }
}

impl<S: Send + Sync, T: DeserializeOwned> FromRequest<S> for ApiJson<T> {
    type Rejection = AppError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        match Json::<T>::from_request(req, state).await {
            Ok(Json(v)) => Ok(Self(v)),
            Err(JsonRejection::MissingJsonContentType(_)) => Err(AppError::UnsupportedMediaType),
            Err(e @ JsonRejection::JsonDataError(_)) => Err(AppError::Validation(vec![json_error(&e.body_text())])),
            Err(e) => Err(AppError::validation("", e.body_text())),
        }
    }
}

/// Query extractor supporting repeated keys (`tier=a&tier=b`); errors become 422.
pub struct ApiQuery<T>(pub T);

impl<S: Send + Sync, T: DeserializeOwned> FromRequestParts<S> for ApiQuery<T> {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let q = parts.uri.query().unwrap_or("");
        serde_html_form_compat(q).map(Self)
    }
}

fn serde_html_form_compat<T: DeserializeOwned>(q: &str) -> Result<T, AppError> {
    serde_html_form::from_str::<T>(q).map_err(|e| {
        let msg = e.to_string();
        let field = msg.split('`').nth(1).filter(|f| f.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')).unwrap_or("");
        let pointer =
            if field.is_empty() || msg.starts_with("unknown variant") { "/query".to_string() } else { format!("/query/{field}") };
        AppError::validation(pointer, msg)
    })
}

/// Positive integer path id; anything else is a 404.
pub struct PathId(pub i64);

impl<S: Send + Sync> FromRequestParts<S> for PathId {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let axum::extract::Path(raw) = axum::extract::Path::<String>::from_request_parts(parts, state)
            .await
            .map_err(|_| AppError::NotFound("Resource does not exist.".into()))?;
        raw.parse::<i64>()
            .ok()
            .filter(|v| *v >= 1)
            .map(Self)
            .ok_or_else(|| AppError::NotFound(format!("Resource {raw} does not exist.")))
    }
}

pub fn clamp_limit(limit: Option<i64>) -> Result<i64, AppError> {
    match limit {
        None => Ok(50),
        Some(l) if (1..=200).contains(&l) => Ok(l),
        Some(_) => Err(AppError::validation("/query/limit", "limit must be between 1 and 200.")),
    }
}

pub fn parse_cursor(c: Option<&str>) -> Result<Option<(chrono::DateTime<chrono::Utc>, i64)>, AppError> {
    match c {
        None | Some("") => Ok(None),
        Some(s) if s.len() <= 200 => {
            crate::store::decode_cursor(s).map(Some).ok_or_else(|| AppError::validation("/query/cursor", "Invalid cursor."))
        }
        Some(_) => Err(AppError::validation("/query/cursor", "Invalid cursor.")),
    }
}

async fn healthz(axum::extract::State(st): axum::extract::State<AppState>) -> impl IntoResponse {
    match sqlx::query_scalar!("SELECT 1 AS \"one!\"").fetch_one(&st.pool).await {
        Ok(_) => (StatusCode::OK, Json(serde_json::json!({ "status": "ok" }))),
        Err(e) => {
            tracing::warn!(error = %e, "healthz: database unavailable");
            (StatusCode::SERVICE_UNAVAILABLE, Json(serde_json::json!({ "status": "unavailable" })))
        }
    }
}

async fn not_found() -> AppError {
    AppError::NotFound("No such endpoint.".into())
}

pub fn router(state: AppState) -> Router {
    let protected = Router::new()
        .route("/auth/logout", post(auth::logout))
        .route("/auth/me", get(auth::me))
        .route("/sim/advance", post(sim::advance))
        .route("/overview", get(overview::get_overview))
        .route("/requests", get(requests::list))
        .route("/requests/bulk-decision", post(requests::bulk_decide))
        .route("/requests/{id}/explanation", get(requests::explain))
        .route("/requests/{id}/decision", post(requests::decide))
        .route("/rules", get(rules::get_rules))
        .route("/rules/draft", axum::routing::put(rules::save_draft).delete(rules::discard_draft))
        .route("/rules/replay", post(rules::replay))
        .route("/rules/publish", post(rules::publish))
        .route("/rules/versions", get(rules::versions))
        .route("/rules/versions/{version}", get(rules::version))
        .route("/creators", get(creators::list))
        .route("/creators/{id}", get(creators::detail).patch(creators::patch))
        .route("/creators/{id}/orders", get(creators::orders))
        .route("/products", get(creators::products))
        .route("/campaigns", get(campaigns::list).post(campaigns::create))
        .route("/campaigns/audience-preview", post(campaigns::audience_preview))
        .route("/campaigns/template-preview", post(campaigns::template_preview))
        .route("/campaigns/{id}", get(campaigns::get).put(campaigns::update))
        .route("/campaigns/{id}/launch", post(campaigns::launch))
        .route("/campaigns/{id}/pause", post(campaigns::pause))
        .route("/campaigns/{id}/outbox", get(campaigns::outbox))
        .route_layer(axum::middleware::from_fn_with_state(state.clone(), middleware::require_session));

    let api = Router::new()
        .route("/auth/login", post(auth::login))
        .merge(protected)
        .fallback(not_found)
        .layer(axum::middleware::from_fn_with_state(state.clone(), middleware::check_origin));

    let origins: Vec<HeaderValue> = state.cfg.allowed_origins.iter().filter_map(|o| HeaderValue::from_str(o).ok()).collect();
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::list(origins))
        .allow_credentials(true)
        .allow_methods([Method::GET, Method::POST, Method::PUT, Method::PATCH, Method::DELETE])
        .allow_headers([header::CONTENT_TYPE]);

    Router::new()
        .route("/healthz", get(healthz))
        .nest("/api/v1", api)
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

#[derive(OpenApi)]
#[openapi(
    info(title = "Seedline API", version = "1.0.0", license(name = "MIT", identifier = "MIT")),
    paths(
        auth::login, auth::logout, auth::me,
        sim::advance,
        overview::get_overview,
        requests::list, requests::explain, requests::decide, requests::bulk_decide,
        rules::get_rules, rules::save_draft, rules::discard_draft, rules::replay, rules::publish, rules::versions, rules::version,
        creators::list, creators::detail, creators::patch, creators::orders, creators::products,
        campaigns::list, campaigns::create, campaigns::get, campaigns::update, campaigns::audience_preview,
        campaigns::template_preview, campaigns::launch, campaigns::pause, campaigns::outbox,
    ),
    components(schemas(crate::error::Problem)),
    tags(
        (name = "auth"), (name = "sim"), (name = "overview"), (name = "requests"), (name = "rules"),
        (name = "creators"), (name = "products"), (name = "campaigns"),
    )
)]
pub struct ApiDoc;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pointers_from_serde_paths() {
        assert_eq!(serde_path_to_pointer("rules[0].conditions[1].value"), "/rules/0/conditions/1/value");
        assert_eq!(serde_path_to_pointer("days"), "/days");
        let e = json_error("Failed to deserialize the JSON body into the target type: rules[0].action: unknown variant `x`");
        assert_eq!(e.pointer, "/rules/0/action");
    }
}
