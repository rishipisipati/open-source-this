use std::net::SocketAddr;
use std::time::Duration;

use cairn_api::config::Config;
use cairn_api::{app, bootstrap, seed, AppState, MIGRATOR};
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,tower_http=info,sqlx=warn")))
        .init();
    match std::env::args().nth(1).as_deref() {
        Some("openapi") => {
            println!("{}", cairn_api::openapi::spec_json());
            return;
        }
        // Container healthcheck (distroless has no curl): GET /healthz on the bound port.
        Some("healthcheck") => std::process::exit(if healthcheck().await { 0 } else { 1 }),
        _ => {}
    }
    if let Err(e) = run().await {
        tracing::error!(error = %e, "fatal");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), String> {
    let cfg = Config::from_env()?;
    let pool = PgPoolOptions::new()
        .max_connections(20)
        .acquire_timeout(Duration::from_secs(10))
        .connect(&cfg.database_url)
        .await
        .map_err(|e| format!("database: {e}"))?;
    MIGRATOR.run(&pool).await.map_err(|e| format!("migrations: {e}"))?;
    bootstrap::upsert_templates(&pool).await.map_err(|e| format!("templates: {e:?}"))?;
    if cfg.seed {
        seed::run(&pool).await.map_err(|e| format!("seed: {e:?}"))?;
    }
    bootstrap::ensure_windows(&pool).await.map_err(|e| format!("windows: {e:?}"))?;

    let bind = cfg.bind;
    tracing::info!(origins = ?cfg.allowed_origins, secure_cookies = cfg.cookie_secure, proxy_hops = cfg.trusted_proxy_hops, "config");
    let state = AppState::new(pool.clone(), cfg).map_err(|e| format!("state: {e:?}"))?;

    // Hourly purge of expired sessions and stale rate-limit entries.
    let purge_state = state.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(3600));
        loop {
            tick.tick().await;
            match bootstrap::purge_expired_sessions(&purge_state.pool).await {
                Ok(n) => tracing::debug!(purged = n, "expired sessions purged"),
                Err(e) => tracing::warn!(error = ?e, "session purge failed"),
            }
            purge_state.limiter.prune();
        }
    });

    let listener = tokio::net::TcpListener::bind(bind).await.map_err(|e| format!("bind {bind}: {e}"))?;
    tracing::info!(%bind, "listening");
    axum::serve(listener, app(state).into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(shutdown_signal())
        .await
        .map_err(|e| format!("serve: {e}"))
}

/// Ctrl-C or SIGTERM (container stop).
async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {},
        _ = term => {},
    }
    tracing::info!("shutting down");
}

async fn healthcheck() -> bool {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let port = std::env::var("CAIRN_BIND")
        .ok()
        .and_then(|b| b.parse::<SocketAddr>().ok())
        .map(|a| a.port())
        .unwrap_or(8080);
    let fut = async {
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.ok()?;
        s.write_all(b"GET /healthz HTTP/1.0\r\nHost: localhost\r\n\r\n").await.ok()?;
        let mut buf = Vec::new();
        s.read_to_end(&mut buf).await.ok()?;
        Some(buf.starts_with(b"HTTP/1.0 200") || buf.starts_with(b"HTTP/1.1 200"))
    };
    matches!(tokio::time::timeout(Duration::from_secs(3), fut).await, Ok(Some(true)))
}
