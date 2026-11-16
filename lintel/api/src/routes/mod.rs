//! Router assembly, admin audit helper and the generated OpenAPI document.

pub mod apps;
pub mod auth;
pub mod groups;
pub mod oidc;
pub mod overview;
pub mod policies;
pub mod users;

use crate::auth::{csrf_layer, session_layer};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::extract::{Request, State};
use axum::http::header::CACHE_CONTROL;
use axum::http::{HeaderValue, Method, StatusCode};
use axum::middleware::{from_fn, from_fn_with_state, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post, put};
use axum::Router;
use sqlx::{Postgres, Transaction};
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;
use utoipa::OpenApi;
use uuid::Uuid;

/// Writes an `admin` audit event inside the caller's transaction.
pub async fn audit_admin(
    tx: &mut Transaction<'_, Postgres>,
    actor: Uuid,
    action: &str,
    user_id: Option<Uuid>,
    app_id: Option<Uuid>,
    policy_id: Option<Uuid>,
    details: serde_json::Value,
) -> AppResult<()> {
    sqlx::query!(
        r#"INSERT INTO audit_events (id, type, action, actor_id, user_id, app_id, policy_id, details)
           VALUES ($1, 'admin', $2, $3, $4, $5, $6, $7)"#,
        Uuid::now_v7(),
        action,
        actor,
        user_id,
        app_id,
        policy_id,
        details
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn api_not_found() -> AppError {
    AppError::NotFound("No such endpoint.")
}

async fn no_store(req: Request, next: Next) -> Response {
    let mut res = next.run(req).await;
    res.headers_mut().entry(CACHE_CONTROL).or_insert(HeaderValue::from_static("no-store"));
    res
}

async fn healthz(State(st): State<AppState>) -> Response {
    match sqlx::query_scalar!("SELECT 1 AS one").fetch_one(&st.pool).await {
        Ok(_) => (StatusCode::OK, "ok").into_response(),
        Err(e) => {
            tracing::warn!(error = %e, "health check failed");
            (StatusCode::SERVICE_UNAVAILABLE, "db unavailable").into_response()
        }
    }
}

pub fn build_app(st: AppState) -> Router {
    let api = Router::new()
        .route("/auth/login", post(auth::login))
        .route("/auth/logout", post(auth::logout))
        .route("/auth/me", get(auth::me))
        .route("/auth/mfa", post(auth::approve_mfa))
        .route("/overview", get(overview::overview))
        .route("/audit-events", get(overview::list_audit_events))
        .route("/users", get(users::list_users).post(users::create_user))
        .route("/users/{userId}", get(users::get_user).patch(users::update_user))
        .route("/users/{userId}/access", get(users::user_access))
        .route("/groups", get(groups::list_groups).post(groups::create_group))
        .route("/groups/{groupId}", get(groups::get_group).patch(groups::update_group))
        .route("/groups/{groupId}/members", get(groups::list_members).post(groups::add_members))
        .route("/groups/{groupId}/members/{userId}", delete(groups::remove_member))
        .route("/apps", get(apps::list_apps).post(apps::create_app))
        .route("/apps/{appId}", patch(apps::update_app))
        .route("/network-zones", get(apps::list_zones))
        .route("/policies", get(policies::list_policies).post(policies::create_policy))
        .route("/policies/{policyId}", get(policies::get_policy))
        .route("/policies/{policyId}/draft", put(policies::save_draft).delete(policies::discard_draft))
        .route("/policies/{policyId}/versions", get(policies::list_versions).post(policies::publish))
        .route("/policies/{policyId}/versions/{version}", get(policies::get_version))
        .route("/policies/{policyId}/simulate", post(policies::simulate))
        .route("/policies/{policyId}/impact", post(policies::impact))
        .fallback(api_not_found)
        .layer(from_fn_with_state(st.clone(), session_layer))
        .layer(from_fn_with_state(st.clone(), csrf_layer))
        .layer(from_fn(no_store));

    let oidc = Router::new()
        .route("/.well-known/openid-configuration", get(oidc::discovery))
        .route("/jwks", get(oidc::jwks))
        .route("/authorize", get(oidc::authorize))
        .route("/token", post(oidc::token))
        .route("/userinfo", get(oidc::userinfo))
        .layer(from_fn_with_state(st.clone(), session_layer));

    let mut app = Router::new()
        .nest("/api/v1", api)
        .nest("/oidc", oidc)
        .route("/healthz", get(healthz))
        .layer(TraceLayer::new_for_http());
    if let Some(dev) = st.cfg.dev_origin.as_deref().and_then(|o| HeaderValue::from_str(o).ok()) {
        app = app.layer(
            CorsLayer::new()
                .allow_origin(dev)
                .allow_credentials(true)
                .allow_methods([Method::GET, Method::POST, Method::PUT, Method::PATCH, Method::DELETE])
                .allow_headers([axum::http::header::CONTENT_TYPE]),
        );
    }
    app.with_state(st)
}

#[derive(OpenApi)]
#[openapi(
    info(title = "Lintel API", version = "1.0.0"),
    paths(
        auth::login, auth::logout, auth::me, auth::approve_mfa,
        overview::overview, overview::list_audit_events,
        users::list_users, users::create_user, users::get_user, users::update_user, users::user_access,
        groups::list_groups, groups::create_group, groups::get_group, groups::update_group,
        groups::list_members, groups::add_members, groups::remove_member,
        apps::list_apps, apps::create_app, apps::update_app, apps::list_zones,
        policies::list_policies, policies::create_policy, policies::get_policy, policies::save_draft, policies::discard_draft,
        policies::list_versions, policies::publish, policies::get_version, policies::simulate, policies::impact,
        oidc::discovery, oidc::jwks, oidc::authorize, oidc::token, oidc::userinfo,
    ),
    components(schemas(
        crate::error::Problem, lintel_policy::Rule, lintel_policy::Condition, lintel_policy::Action, lintel_policy::Decision,
        lintel_policy::Trace, lintel_policy::Change, lintel_policy::OutcomeCounts, crate::dto::EvalContext, crate::dto::Ref,
        crate::dto::NamedRef, crate::dto::PolicyRef,
    ))
)]
pub struct ApiDoc;
