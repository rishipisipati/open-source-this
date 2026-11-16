//! `muster-api` binary: `muster-api` serves; `muster-api healthcheck` probes /healthz (for
//! distroless container health checks); `muster-api openapi` prints the generated spec.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::net::SocketAddr;
use std::process::ExitCode;
use std::time::Duration;

use muster_api::config::Config;
use muster_api::{openapi, router, seed, simulator, ticker, AppState, MIGRATOR};
use sqlx::postgres::PgPoolOptions;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("healthcheck") => return healthcheck().await,
        Some("openapi") => {
            use std::io::Write;
            // A closed pipe (e.g. `| head`) is not an error worth panicking over.
            let ok = writeln!(std::io::stdout().lock(), "{}", openapi::json()).is_ok();
            return if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE };
        }
        Some(other) if other != "serve" => {
            eprintln!("usage: muster-api [serve|healthcheck|openapi]");
            return ExitCode::from(2);
        }
        _ => {}
    }
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,sqlx=warn,tower_http=info")),
        )
        .init();
    match serve().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!(error = %e, "muster-api failed");
            ExitCode::FAILURE
        }
    }
}

async fn serve() -> Result<(), String> {
    let config = Config::from_env()?;
    let mut attempt = 0;
    let db = loop {
        match PgPoolOptions::new()
            .max_connections(20)
            .acquire_timeout(Duration::from_secs(10))
            .connect(&config.database_url)
            .await
        {
            Ok(db) => break db,
            Err(e) if attempt < 30 => {
                attempt += 1;
                tracing::warn!(error = %e, attempt, "database not reachable yet; retrying");
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
            Err(e) => return Err(format!("connecting to database: {e}")),
        }
    };
    MIGRATOR.run(&db).await.map_err(|e| format!("migrations: {e}"))?;
    if config.seed {
        seed::run(&db, &config).await.map_err(|e| format!("seed: {e:?}"))?;
    }
    let bind = config.bind;
    let state = AppState::new(db, config).await?;
    tokio::spawn(ticker::run(state.clone()));
    if state.config.simulator {
        tokio::spawn(simulator::run(state.clone()));
        tracing::info!(tick_seconds = state.config.tick_seconds, "fleet simulator on");
    }
    let listener = tokio::net::TcpListener::bind(bind).await.map_err(|e| format!("bind {bind}: {e}"))?;
    tracing::info!(%bind, origin = %state.config.public_origin, "muster-api listening");
    axum::serve(listener, router(state).into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(shutdown_signal())
        .await
        .map_err(|e| format!("server: {e}"))
}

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
    tokio::select! { _ = ctrl_c => {}, _ = term => {} }
    tracing::info!("shutting down");
}

async fn healthcheck() -> ExitCode {
    let port = std::env::var("MUSTER_BIND")
        .ok()
        .and_then(|b| b.rsplit(':').next().and_then(|p| p.parse::<u16>().ok()))
        .unwrap_or(8080);
    let probe = async {
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.ok()?;
        s.write_all(b"GET /healthz HTTP/1.0\r\nHost: localhost\r\n\r\n").await.ok()?;
        let mut buf = [0u8; 64];
        let n = s.read(&mut buf).await.ok()?;
        let head = String::from_utf8_lossy(&buf[..n]).to_string();
        Some(head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200"))
    };
    match tokio::time::timeout(Duration::from_secs(3), probe).await {
        Ok(Some(true)) => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}
