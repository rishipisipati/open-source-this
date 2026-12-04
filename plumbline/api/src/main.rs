//! Plumbline API server binary.

use std::net::SocketAddr;
use std::process::ExitCode;
use std::time::Duration;

use plumbline_api::config::Config;
use plumbline_api::{router, seed, store, AppState, MIGRATOR};
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> ExitCode {
    // `plumbline-api healthcheck`: container health probe without curl (distroless image).
    if std::env::args().nth(1).as_deref() == Some("healthcheck") {
        return healthcheck().await;
    }
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,tower_http=info,sqlx=warn")))
        .init();
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!(error = %e, "fatal");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), String> {
    let cfg = Config::from_env()?;
    let pool = PgPoolOptions::new()
        .max_connections(cfg.db_max_connections)
        .acquire_timeout(Duration::from_secs(5))
        .connect(&cfg.database_url)
        .await
        .map_err(|e| format!("database connection failed: {e}"))?;
    MIGRATOR.run(&pool).await.map_err(|e| format!("migrations failed: {e}"))?;
    let bind = cfg.bind.clone();
    let state = AppState::new(pool, cfg);
    seed::bootstrap(&state).await.map_err(|e| format!("bootstrap failed: {e}"))?;

    // Background sweeper: close timed-out attempts (60 s) and purge expired sessions (hourly).
    let sweeper = state.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(60));
        let mut n: u64 = 0;
        loop {
            tick.tick().await;
            match store::finalize_expired(&sweeper.pool).await {
                Ok(forms) => forms.into_iter().for_each(|f| store::spawn_refresh(&sweeper, f)),
                Err(e) => tracing::warn!(error = %e, "finaliser sweep failed"),
            }
            if n.is_multiple_of(60) {
                if let Err(e) = sqlx::query("DELETE FROM sessions WHERE expires_at < now()").execute(&sweeper.pool).await {
                    tracing::warn!(error = %e, "session purge failed");
                }
            }
            n += 1;
        }
    });

    let listener = tokio::net::TcpListener::bind(&bind).await.map_err(|e| format!("bind {bind}: {e}"))?;
    tracing::info!(%bind, "plumbline-api listening");
    axum::serve(listener, router(state).into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(shutdown())
        .await
        .map_err(|e| e.to_string())
}

async fn shutdown() {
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

/// GET /api/health on the local listener; exit 0 only on HTTP 200.
async fn healthcheck() -> ExitCode {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let bind = std::env::var("PLUMBLINE_BIND").unwrap_or_else(|_| "0.0.0.0:8080".to_string());
    let port = bind.rsplit(':').next().unwrap_or("8080").to_string();
    let probe = async {
        let mut s = tokio::net::TcpStream::connect(format!("127.0.0.1:{port}")).await.ok()?;
        s.write_all(b"GET /api/health HTTP/1.0\r\nHost: localhost\r\n\r\n").await.ok()?;
        let mut buf = vec![0u8; 64];
        let n = s.read(&mut buf).await.ok()?;
        let head = String::from_utf8_lossy(&buf[..n]).to_string();
        Some(head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200"))
    };
    match tokio::time::timeout(Duration::from_secs(3), probe).await {
        Ok(Some(true)) => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}
