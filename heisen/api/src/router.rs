//! The route table (single source for the router and the route-coverage test) and the
//! middleware stack.

use std::time::Duration;

use axum::extract::{DefaultBodyLimit, Request};
use axum::http::{header, HeaderName, HeaderValue, Method};
use axum::middleware::{from_fn, from_fn_with_state};
use axum::routing::{any, delete, get, patch, post, MethodRouter};
use axum::Router;
use tower_http::compression::CompressionLayer;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::trace::TraceLayer;

use crate::error::ApiError;
use crate::request_id::{self, RequestId};
use crate::routes::{
    auth, health, overview, policy, projects, quarantines, runs, test_cases as tests,
};
use crate::state::AppState;
use crate::{auth as session, csrf};

/// Default JSON body limit; ingest overrides it.
pub const JSON_BODY_LIMIT: usize = 64 * 1024;
/// JUnit XML upload limit (10 MB).
pub const INGEST_BODY_LIMIT: usize = 10 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// No authentication (handler may check a bearer token itself).
    Public,
    /// No session needed, but CSRF-guarded (sign-in).
    PublicCsrf,
    /// Session cookie required; unsafe methods are CSRF-guarded.
    Session,
}

/// Collects routes per access level and remembers every (method, path).
pub struct Routes {
    public: Router<AppState>,
    public_csrf: Router<AppState>,
    session: Router<AppState>,
    table: Vec<(Method, &'static str)>,
}

impl Routes {
    fn new() -> Self {
        Self {
            public: Router::new(),
            public_csrf: Router::new(),
            session: Router::new(),
            table: Vec::new(),
        }
    }

    fn add(
        mut self,
        access: Access,
        method: Method,
        path: &'static str,
        route: MethodRouter<AppState>,
    ) -> Self {
        let router = match access {
            Access::Public => &mut self.public,
            Access::PublicCsrf => &mut self.public_csrf,
            Access::Session => &mut self.session,
        };
        *router = std::mem::take(router).route(path, route);
        self.table.push((method, path));
        self
    }
}

/// Every operation of `openapi.yaml`.
pub fn routes() -> Routes {
    use Access::{Public, PublicCsrf, Session};
    Routes::new()
        .add(Public, Method::GET, "/api/v1/health", get(health::health))
        .add(
            PublicCsrf,
            Method::POST,
            "/api/v1/auth/session",
            post(auth::sign_in),
        )
        .add(
            Session,
            Method::DELETE,
            "/api/v1/auth/session",
            delete(auth::sign_out),
        )
        .add(Session, Method::GET, "/api/v1/me", get(auth::me))
        .add(
            Session,
            Method::GET,
            "/api/v1/projects/{p}",
            get(projects::get_project),
        )
        .add(
            Session,
            Method::POST,
            "/api/v1/projects/{p}/ingest-tokens",
            post(projects::create_ingest_token),
        )
        .add(
            Session,
            Method::GET,
            "/api/v1/projects/{p}/overview",
            get(overview::overview),
        )
        .add(
            Session,
            Method::GET,
            "/api/v1/projects/{p}/matrix",
            get(overview::matrix),
        )
        .add(
            Session,
            Method::GET,
            "/api/v1/projects/{p}/policy",
            get(policy::get_policy),
        )
        .add(
            Session,
            Method::POST,
            "/api/v1/projects/{p}/policy/preview",
            post(policy::preview),
        )
        .add(
            Session,
            Method::POST,
            "/api/v1/projects/{p}/policy/apply",
            post(policy::apply),
        )
        .add(
            Session,
            Method::GET,
            "/api/v1/projects/{p}/tests",
            get(tests::list),
        )
        .add(
            Session,
            Method::GET,
            "/api/v1/projects/{p}/tests/facets",
            get(tests::facets),
        )
        .add(
            Session,
            Method::GET,
            "/api/v1/projects/{p}/tests/{testId}",
            get(tests::detail),
        )
        .add(
            Session,
            Method::PATCH,
            "/api/v1/projects/{p}/tests/{testId}",
            patch(tests::update),
        )
        .add(
            Session,
            Method::GET,
            "/api/v1/projects/{p}/tests/{testId}/evidence",
            get(tests::evidence),
        )
        .add(
            Session,
            Method::GET,
            "/api/v1/projects/{p}/tests/{testId}/failure-groups",
            get(tests::failure_groups),
        )
        .add(
            Session,
            Method::GET,
            "/api/v1/projects/{p}/runs",
            get(runs::list),
        )
        .add(
            Public,
            Method::POST,
            "/api/v1/projects/{p}/runs",
            post(runs::ingest).layer(DefaultBodyLimit::max(INGEST_BODY_LIMIT)),
        )
        .add(
            Session,
            Method::GET,
            "/api/v1/projects/{p}/runs/{runId}",
            get(runs::detail),
        )
        .add(
            Session,
            Method::GET,
            "/api/v1/projects/{p}/quarantines",
            get(quarantines::list),
        )
        .add(
            Session,
            Method::POST,
            "/api/v1/projects/{p}/quarantines",
            post(quarantines::create),
        )
        .add(
            Session,
            Method::POST,
            "/api/v1/projects/{p}/quarantines/extend",
            post(quarantines::extend),
        )
        .add(
            Session,
            Method::POST,
            "/api/v1/projects/{p}/quarantines/release",
            post(quarantines::release),
        )
        .add(
            Public,
            Method::GET,
            "/api/v1/projects/{p}/quarantine",
            get(quarantines::ci_list),
        )
}

/// (method, path template) of every routed operation.
pub fn route_table() -> Vec<(Method, &'static str)> {
    routes().table
}

async fn api_not_found() -> ApiError {
    ApiError::not_found("No such API route.")
}

async fn method_not_allowed() -> ApiError {
    ApiError::MethodNotAllowed
}

pub fn app(state: AppState) -> Router {
    let r = routes();
    let session_routes = r
        .session
        .route_layer(from_fn_with_state(state.clone(), session::require_session))
        .route_layer(from_fn_with_state(state.clone(), csrf::guard));
    let csrf_routes = r
        .public_csrf
        .route_layer(from_fn_with_state(state.clone(), csrf::guard));

    let api = Router::new()
        .merge(r.public)
        .merge(csrf_routes)
        .merge(session_routes)
        .route("/api", any(api_not_found))
        .route("/api/{*rest}", any(api_not_found))
        .method_not_allowed_fallback(method_not_allowed)
        .layer(SetResponseHeaderLayer::if_not_present(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ));

    let app = match state.config.static_dir.clone() {
        Some(dir) => {
            let index = ServeFile::new(dir.join("index.html"));
            api.fallback_service(ServeDir::new(dir).not_found_service(index))
        }
        None => api.fallback(api_not_found),
    };

    let cors = (!state.config.allowed_origins.is_empty()).then(|| {
        let origins: Vec<HeaderValue> = state
            .config
            .allowed_origins
            .iter()
            .filter_map(|o| HeaderValue::from_str(o).ok())
            .collect();
        CorsLayer::new()
            .allow_origin(AllowOrigin::list(origins))
            .allow_credentials(true)
            .allow_methods([Method::GET, Method::POST, Method::PATCH, Method::DELETE])
            .allow_headers([header::CONTENT_TYPE])
            .max_age(Duration::from_secs(600))
    });

    app.layer(DefaultBodyLimit::max(JSON_BODY_LIMIT))
        .layer(CompressionLayer::new())
        .layer(SetResponseHeaderLayer::if_not_present(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::REFERRER_POLICY,
            HeaderValue::from_static("no-referrer"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            HeaderName::from_static("x-frame-options"),
            HeaderValue::from_static("DENY"),
        ))
        .layer(tower::util::option_layer(cors))
        .layer(TraceLayer::new_for_http().make_span_with(|req: &Request| {
            let id = req.extensions().get::<RequestId>().map(|r| r.0.as_str()).unwrap_or("");
            tracing::info_span!("http", method = %req.method(), path = %req.uri().path(), request_id = %id)
        }))
        .layer(from_fn(request_id::middleware))
        .with_state(state)
}
