#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use lintel_api::config::Config;
use lintel_api::{build_app, cleanup, seed, AppState, ApiDoc, MIGRATOR};
use sqlx::postgres::PgPoolOptions;
use std::net::SocketAddr;
use std::time::Duration;
use tracing_subscriber::EnvFilter;
use utoipa::OpenApi;

#[tokio::main]
async fn main() {
    if std::env::args().any(|a| a == "--print-openapi") {
        match ApiDoc::openapi().to_pretty_json() {
            Ok(s) => println!("{s}"),
            Err(e) => eprintln!("{e}"),
        }
        return;
    }
    if std::env::args().any(|a| a == "--healthcheck") {
        // For container health checks (the distroless image has no curl/shell).
        std::process::exit(if healthcheck().await { 0 } else { 1 });
    }
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,tower_http=info,sqlx=warn")))
        .init();
    if let Err(e) = run().await {
        tracing::error!(error = %e, "fatal");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), String> {
    let cfg = Config::from_env()?;
    let pool = PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(Duration::from_secs(5))
        .connect(&cfg.database_url)
        .await
        .map_err(|e| format!("database connect: {e}"))?;
    MIGRATOR.run(&pool).await.map_err(|e| format!("migrations: {e}"))?;
    if cfg.seed {
        match seed::seed(&pool, &cfg.seed_admin_password).await {
            Ok(true) => tracing::info!(admin = seed::ADMIN_EMAIL, "demo data seeded"),
            Ok(false) => tracing::info!("demo data already present; seed skipped"),
            Err(e) => return Err(format!("seed: {e}")),
        }
    }
    let bind = cfg.bind.clone();
    let st = AppState::new(pool, cfg).await?;
    let bg = st.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(3600));
        loop {
            tick.tick().await;
            if let Err(e) = cleanup(&bg).await {
                tracing::warn!(error = %e, "cleanup failed");
            }
        }
    });
    let app = build_app(st);
    let listener = tokio::net::TcpListener::bind(&bind).await.map_err(|e| format!("bind {bind}: {e}"))?;
    tracing::info!(%bind, "lintel api listening");
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(shutdown_signal())
        .await
        .map_err(|e| e.to_string())
}

async fn healthcheck() -> bool {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let port = std::env::var("LINTEL_BIND").ok().and_then(|b| b.rsplit(':').next().map(str::to_string)).unwrap_or_else(|| "8080".into());
    let fut = async {
        let mut s = tokio::net::TcpStream::connect(format!("127.0.0.1:{port}")).await.ok()?;
        s.write_all(b"GET /healthz HTTP/1.0\r\nHost: localhost\r\n\r\n").await.ok()?;
        let mut buf = [0u8; 16];
        let n = s.read(&mut buf).await.ok()?;
        Some(buf[..n].starts_with(b"HTTP/1.0 200") || buf[..n].starts_with(b"HTTP/1.1 200"))
    };
    matches!(tokio::time::timeout(Duration::from_secs(3), fut).await, Ok(Some(true)))
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        match signal(SignalKind::terminate()) {
            Ok(mut term) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {},
                    _ = term.recv() => {},
                }
            }
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
    tracing::info!("shutting down");
}
