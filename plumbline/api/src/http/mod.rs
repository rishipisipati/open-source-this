//! HTTP layer: router, state, extractors, auth / Origin middleware, 4-dp JSON rounding.

pub mod auth;
pub mod delivery;
pub mod forms;
pub mod items;
pub mod results;
pub mod sittings;

use std::collections::HashMap;
use std::net::SocketAddr;
use std::ops::Deref;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{ConnectInfo, FromRequest, FromRequestParts, Request, State};
use axum::http::{header, request::Parts, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use sqlx::PgPool;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::trace::TraceLayer;
use utoipa::ToSchema;

use crate::config::Config;
use crate::error::{AppError, ApiResult};
use crate::security::{hash_token, RateLimiter};

pub const SESSION_COOKIE: &str = "pl_session";
pub const ATTEMPT_COOKIE: &str = "pl_attempt";
pub const SESSION_IDLE_SECS: i64 = 12 * 3600;
pub const SESSION_ABSOLUTE_SECS: i64 = 7 * 24 * 3600;
/// Sliding sessions are extended (and the cookie re-issued) at most once per this many seconds.
const SESSION_TOUCH_SECS: i64 = 60;

type AnalysisLock = Arc<tokio::sync::Mutex<()>>;

pub struct Inner {
    pub pool: PgPool,
    pub cfg: Config,
    pub login_limiter: RateLimiter,
    pub code_limiter: RateLimiter,
    locks: Mutex<HashMap<(i64, i64), AnalysisLock>>,
}

#[derive(Clone)]
pub struct AppState(Arc<Inner>);

impl Deref for AppState {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

impl AppState {
    pub fn new(pool: PgPool, cfg: Config) -> Self {
        AppState(Arc::new(Inner {
            pool,
            cfg,
            login_limiter: RateLimiter::new(5, Duration::from_secs(60)),
            code_limiter: RateLimiter::new(10, Duration::from_secs(60)),
            locks: Mutex::new(HashMap::new()),
        }))
    }

    /// Single-flight lock per (form, sitting) for results recomputation.
    pub fn analysis_lock(&self, key: (i64, i64)) -> Arc<tokio::sync::Mutex<()>> {
        match self.locks.lock() {
            Ok(mut m) => m.entry(key).or_default().clone(),
            // A poisoned registry only loses de-duplication, never correctness.
            Err(_) => Arc::new(tokio::sync::Mutex::new(())),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Responses: every float is rounded half-away-from-zero to 4 decimals at the edge.

fn round_floats(v: &mut Value) {
    match v {
        Value::Number(n) => {
            if !n.is_i64() && !n.is_u64() {
                if let Some(f) = n.as_f64() {
                    let r = crate::engine::types::round_dp(f, 4);
                    if let Some(num) = serde_json::Number::from_f64(r) {
                        *n = num;
                    }
                }
            }
        }
        Value::Array(a) => a.iter_mut().for_each(round_floats),
        Value::Object(o) => o.values_mut().for_each(round_floats),
        _ => {}
    }
}

/// JSON response with 4-dp rounding of all non-integer numbers.
pub struct Api<T>(pub T);

impl<T: Serialize> IntoResponse for Api<T> {
    fn into_response(self) -> Response {
        match serde_json::to_value(&self.0) {
            Ok(mut v) => {
                round_floats(&mut v);
                Json(v).into_response()
            }
            Err(e) => AppError::internal(e).into_response(),
        }
    }
}

/// 201 Created with a rounded JSON body.
pub struct Created<T>(pub T);

impl<T: Serialize> IntoResponse for Created<T> {
    fn into_response(self) -> Response {
        let mut r = Api(self.0).into_response();
        if r.status() == StatusCode::OK {
            *r.status_mut() = StatusCode::CREATED;
        }
        r
    }
}

// ---------------------------------------------------------------------------------------------
// Extractors that turn every rejection into a 400 Problem.

pub struct ApiJson<T>(pub T);

impl<S: Send + Sync, T: DeserializeOwned> FromRequest<S> for ApiJson<T> {
    type Rejection = AppError;
    async fn from_request(req: Request, state: &S) -> Result<Self, AppError> {
        match Json::<T>::from_request(req, state).await {
            Ok(Json(v)) => Ok(ApiJson(v)),
            Err(rej) => Err(AppError::BadRequest(rej.body_text())),
        }
    }
}

pub struct ApiQuery<T>(pub T);

impl<S: Send + Sync, T: DeserializeOwned> FromRequestParts<S> for ApiQuery<T> {
    type Rejection = AppError;
    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, AppError> {
        match axum::extract::Query::<T>::from_request_parts(parts, state).await {
            Ok(q) => Ok(ApiQuery(q.0)),
            Err(rej) => Err(AppError::BadRequest(rej.body_text())),
        }
    }
}

pub struct ApiPath<T>(pub T);

impl<S: Send + Sync, T: DeserializeOwned + Send> FromRequestParts<S> for ApiPath<T> {
    type Rejection = AppError;
    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, AppError> {
        match axum::extract::Path::<T>::from_request_parts(parts, state).await {
            Ok(p) => Ok(ApiPath(p.0)),
            Err(rej) => Err(AppError::BadRequest(rej.body_text())),
        }
    }
}

/// Validate a path id (>= 1).
pub fn id(v: i64, what: &str) -> ApiResult<i64> {
    if v < 1 {
        Err(AppError::BadRequest(format!("{what}: must be a positive integer")))
    } else {
        Ok(v)
    }
}

// ---------------------------------------------------------------------------------------------
// Cookies, client IP.

pub fn read_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|s| s.split(';')).find_map(|kv| {
        let (k, v) = kv.trim().split_once('=')?;
        (k == name && !v.is_empty()).then(|| v.to_string())
    })
}

pub fn cookie_header(cfg: &Config, name: &str, value: &str, path: &str, same_site: &str, max_age: i64) -> Option<HeaderValue> {
    let secure = if cfg.cookie_secure { "; Secure" } else { "" };
    HeaderValue::from_str(&format!("{name}={value}; HttpOnly; SameSite={same_site}; Path={path}; Max-Age={}{secure}", max_age.max(0))).ok()
}

/// Client IP for rate limiting: the socket peer unless PLUMBLINE_TRUSTED_PROXY_HOPS > 0, in which
/// case the N-th address from the right of X-Forwarded-For (falling back to the peer address).
pub fn client_ip(cfg: &Config, parts_headers: &HeaderMap, peer: Option<SocketAddr>) -> String {
    let peer_ip = peer.map_or_else(|| "unknown".to_string(), |a| a.ip().to_string());
    if cfg.trusted_proxy_hops == 0 {
        return peer_ip;
    }
    let chain: Vec<String> = parts_headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|s| s.split(','))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if chain.len() >= cfg.trusted_proxy_hops {
        chain[chain.len() - cfg.trusted_proxy_hops].clone()
    } else {
        peer_ip
    }
}

pub fn peer_addr(ext: &axum::http::Extensions) -> Option<SocketAddr> {
    ext.get::<ConnectInfo<SocketAddr>>().map(|c| c.0)
}

// ---------------------------------------------------------------------------------------------
// Middleware: Origin check (CSRF) and staff session (sliding).

async fn origin_check(State(st): State<AppState>, req: Request, next: Next) -> Response {
    let unsafe_method = matches!(*req.method(), Method::POST | Method::PUT | Method::PATCH | Method::DELETE);
    if unsafe_method {
        let ok = req
            .headers()
            .get(header::ORIGIN)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|o| st.cfg.allowed_origins.iter().any(|a| a == o.trim_end_matches('/')));
        if !ok {
            return AppError::BadOrigin.into_response();
        }
    }
    next.run(req).await
}

/// The signed-in staff member (inserted by `staff_auth`).
#[derive(Debug, Clone)]
pub struct Staff {
    pub user_id: i64,
    pub email: String,
    pub name: String,
    pub token_hash: Vec<u8>,
}

async fn staff_auth(State(st): State<AppState>, mut req: Request, next: Next) -> Response {
    let Some(token) = read_cookie(req.headers(), SESSION_COOKIE) else {
        return AppError::Unauthenticated.into_response();
    };
    let hash = hash_token(&token);
    let now = Utc::now();
    let row = sqlx::query!(
        r#"SELECT s.user_id AS "user_id!", s.created_at, s.last_seen_at, u.email, u.name
           FROM sessions s JOIN users u ON u.id = s.user_id
           WHERE s.token_hash = $1 AND s.kind = 'staff' AND s.expires_at > $2"#,
        hash,
        now
    )
    .fetch_optional(&st.pool)
    .await;
    let row = match row {
        Ok(Some(r)) => r,
        Ok(None) => return AppError::Unauthenticated.into_response(),
        Err(e) => return AppError::from(e).into_response(),
    };
    let mut refresh: Option<i64> = None;
    if (now - row.last_seen_at).num_seconds() >= SESSION_TOUCH_SECS {
        let idle = now + chrono::Duration::seconds(SESSION_IDLE_SECS);
        let absolute = row.created_at + chrono::Duration::seconds(SESSION_ABSOLUTE_SECS);
        let expires = idle.min(absolute);
        if let Err(e) = sqlx::query!("UPDATE sessions SET last_seen_at = $2, expires_at = $3 WHERE token_hash = $1", hash, now, expires)
            .execute(&st.pool)
            .await
        {
            return AppError::from(e).into_response();
        }
        refresh = Some((expires - now).num_seconds());
    }
    req.extensions_mut().insert(Staff { user_id: row.user_id, email: row.email, name: row.name, token_hash: hash });
    let mut res = next.run(req).await;
    if let Some(max_age) = refresh {
        if !res.headers().contains_key(header::SET_COOKIE) {
            if let Some(v) = cookie_header(&st.cfg, SESSION_COOKIE, &token, "/api", "Lax", max_age) {
                res.headers_mut().append(header::SET_COOKIE, v);
            }
        }
    }
    res
}

// ---------------------------------------------------------------------------------------------
// Health and fallback.

#[derive(Serialize, ToSchema)]
pub struct Health {
    /// Always "ok" (503 problem otherwise).
    #[schema(value_type = String, example = "ok")]
    pub status: &'static str,
}

#[utoipa::path(get, path = "/api/health", tag = "ops", operation_id = "getHealth", security(()),
    responses((status = 200, description = "API and database are reachable (503 problem otherwise).", body = Health)))]
pub async fn health(State(st): State<AppState>) -> ApiResult<Api<Health>> {
    sqlx::query_scalar!("SELECT 1 AS \"one!\"").fetch_one(&st.pool).await.map_err(|e| AppError::Unavailable(e.to_string()))?;
    Ok(Api(Health { status: "ok" }))
}

async fn fallback() -> AppError {
    AppError::not_found("No such endpoint.")
}

/// Current time truncated to microseconds (Postgres timestamptz precision), so values returned
/// before and after a round-trip through the database compare equal.
pub fn now() -> DateTime<Utc> {
    use chrono::SubsecRound;
    Utc::now().trunc_subsecs(6)
}

pub fn router(state: AppState) -> Router {
    let staff = Router::new()
        .route("/api/auth/logout", post(auth::logout))
        .route("/api/auth/me", get(auth::me))
        .route("/api/blueprint", get(items::blueprint))
        .route("/api/items", get(items::list_items).post(items::create_item))
        .route("/api/items/{itemId}", get(items::get_item).patch(items::update_item))
        .route("/api/items/{itemId}/transitions", post(items::transition_item))
        .route("/api/items/{itemId}/stats", get(items::item_stats))
        .route("/api/forms", get(forms::list_forms).post(forms::create_form))
        .route("/api/forms/evaluate", post(forms::evaluate_draft))
        .route("/api/forms/assemble", post(forms::assemble_draft))
        .route("/api/forms/{formId}", get(forms::get_form).patch(forms::update_form))
        .route("/api/forms/{formId}/publish", post(forms::publish_form))
        .route("/api/forms/{formId}/results", get(results::form_results))
        .route("/api/forms/{formId}/results/items/{itemId}", get(results::result_item))
        .route("/api/sittings", get(sittings::list_sittings).post(sittings::create_sitting))
        .route("/api/sittings/{sittingId}", get(sittings::get_sitting).patch(sittings::update_sitting))
        .route("/api/sittings/{sittingId}/candidates", post(sittings::add_candidate))
        .route("/api/sittings/{sittingId}/candidates/{candidateId}", delete(sittings::remove_candidate))
        .route("/api/sittings/{sittingId}/simulate", post(sittings::simulate_sitting))
        .route_layer(middleware::from_fn_with_state(state.clone(), staff_auth));

    let public = Router::new()
        .route("/api/health", get(health))
        .route("/api/auth/login", post(auth::login))
        .route("/api/delivery/session", post(delivery::redeem))
        .route("/api/delivery/attempt", get(delivery::get_attempt))
        .route("/api/delivery/attempt/start", post(delivery::start_attempt))
        .route("/api/delivery/attempt/responses/{position}", put(delivery::save_response))
        .route("/api/delivery/attempt/submit", post(delivery::submit_attempt));

    let origins: Vec<HeaderValue> = state.cfg.allowed_origins.iter().filter_map(|o| HeaderValue::from_str(o).ok()).collect();
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::list(origins))
        .allow_credentials(true)
        .allow_methods([Method::GET, Method::POST, Method::PUT, Method::PATCH, Method::DELETE])
        .allow_headers([header::CONTENT_TYPE]);

    staff
        .merge(public)
        .fallback(fallback)
        .layer(middleware::from_fn_with_state(state.clone(), origin_check))
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
