//! Fogline API server: Axum routes, auth, ingest worker, SSE, simulator control and
//! seeding on top of `fogline-engine` (which holds all domain logic).

pub mod auth;
pub mod config;
pub mod contract;
pub mod db;
pub mod error;
pub mod ingest;
pub mod routes;
pub mod seed;
pub mod sim_task;
pub mod state;

use axum::extract::DefaultBodyLimit;
use axum::http::{header, HeaderValue, Method};
use axum::middleware::{from_fn_with_state, map_response};
use axum::response::Response;
use axum::routing::{get, post};
use axum::Router;
use config::Config;
use sqlx::PgPool;
use state::{
    AppState, ConnState, Control, IngestMsg, Inner, LiveView, SimControl, EVENTS_CAPACITY,
    INGEST_QUEUE,
};
use std::sync::{Arc, Mutex, RwLock};
use tokio::sync::{broadcast, mpsc};
use tower_http::compression::CompressionLayer;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::trace::{DefaultMakeSpan, DefaultOnResponse, TraceLayer};
use tracing::Level;

pub const GSI_BODY_LIMIT: usize = 512 * 1024;

/// Receivers the caller must hand to `ingest::run_worker`.
pub struct WorkerChannels {
    pub ingest_rx: mpsc::Receiver<IngestMsg>,
    pub control_rx: mpsc::UnboundedReceiver<Control>,
}

/// Builds the state: settings row, token hash and thresholds are loaded from the DB.
pub async fn build_state(
    db: PgPool,
    cfg: Config,
    secret: [u8; 32],
) -> Result<(AppState, WorkerChannels), error::ApiError> {
    let gsi_hash = routes::ensure_settings(&db, &secret).await?;
    let thresholds = db::load_thresholds(&db).await?;
    let (ingest_tx, ingest_rx) = mpsc::channel(INGEST_QUEUE);
    let (control_tx, control_rx) = mpsc::unbounded_channel();
    let (events, _) = broadcast::channel(EVENTS_CAPACITY);
    let state = AppState(Arc::new(Inner {
        db,
        cfg,
        secret,
        gsi_hash: RwLock::new(gsi_hash),
        thresholds: RwLock::new(thresholds),
        conn: ConnState::default(),
        live: RwLock::new(LiveView::default()),
        events,
        ingest_tx,
        control_tx,
        sim: Mutex::new(SimControl::default()),
        limiter: Mutex::new(auth::LoginLimiter::default()),
    }));
    Ok((
        state,
        WorkerChannels {
            ingest_rx,
            control_rx,
        },
    ))
}

/// Starts the ingest worker and the timeout sweeper.
pub fn spawn_background(state: &AppState, ch: WorkerChannels) {
    tokio::spawn(ingest::run_worker(
        state.clone(),
        ch.ingest_rx,
        ch.control_rx,
    ));
    tokio::spawn(ingest::run_sweeper(state.clone()));
}

async fn security_headers(mut res: Response) -> Response {
    let h = res.headers_mut();
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    res
}

pub fn router(state: AppState) -> Router {
    use routes::*;
    let public = Router::new()
        .route("/api/health", get(health))
        .route("/api/auth/login", post(login))
        .route(
            "/api/gsi",
            post(gsi).layer(DefaultBodyLimit::max(GSI_BODY_LIMIT)),
        );
    // Logout must answer 204 even without a valid session, so it sits outside the session check.
    let logout_only = Router::new()
        .route("/api/auth/logout", post(logout))
        .route_layer(from_fn_with_state(state.clone(), auth::csrf_guard));
    let private = Router::new()
        .route("/api/auth/me", get(me))
        .route("/api/live", get(live))
        .route("/api/live/stream", get(live_stream))
        .route("/api/matches", get(list_matches))
        .route("/api/matches/{id}", get(get_match).delete(delete_match))
        .route("/api/matches/{id}/series", get(series))
        .route("/api/matches/{id}/snapshot", get(snapshot))
        .route("/api/matches/{id}/moments", get(moments))
        .route("/api/heroes", get(heroes))
        .route("/api/trends", get(trends))
        .route("/api/benchmarks", get(benchmarks))
        .route("/api/setup/gsi-config", get(gsi_config))
        .route("/api/setup/gsi-token/rotate", post(rotate_token))
        .route("/api/setup/connection", get(connection))
        .route(
            "/api/setup/thresholds",
            get(get_thresholds).put(put_thresholds),
        )
        .route("/api/simulator", get(sim_status).patch(sim_speed))
        .route("/api/simulator/start", post(sim_start))
        .route("/api/simulator/stop", post(sim_stop))
        .route_layer(from_fn_with_state(state.clone(), auth::require_session))
        // Added last = runs first: reject cross-site requests before touching the session.
        .route_layer(from_fn_with_state(state.clone(), auth::csrf_guard));
    let mut app = Router::new()
        .merge(public)
        .merge(logout_only)
        .merge(private)
        .fallback(not_found)
        .layer(map_response(security_headers))
        .layer(CompressionLayer::new())
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(DefaultMakeSpan::new().level(Level::INFO))
                .on_response(DefaultOnResponse::new().level(Level::INFO)),
        );
    if !state.cfg.allowed_origins.is_empty() {
        let origins: Vec<HeaderValue> = state
            .cfg
            .allowed_origins
            .iter()
            .filter_map(|o| HeaderValue::from_str(o).ok())
            .collect();
        app = app.layer(
            CorsLayer::new()
                .allow_origin(AllowOrigin::list(origins))
                .allow_credentials(true)
                .allow_methods([
                    Method::GET,
                    Method::POST,
                    Method::PUT,
                    Method::PATCH,
                    Method::DELETE,
                ])
                .allow_headers([header::CONTENT_TYPE]),
        );
    }
    app.with_state(state)
}
