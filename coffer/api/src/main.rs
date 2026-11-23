use std::net::SocketAddr;
use std::time::Duration;

use coffer_api::config::Config;
use coffer_api::state::AppState;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("coffer-api: {e}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), String> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,tower_http=info,sqlx=warn")))
        .init();
    match std::env::args().nth(1).as_deref() {
        Some("--print-openapi") => {
            println!("{}", coffer_api::openapi::spec_json());
            return Ok(());
        }
        Some("--healthcheck") => return healthcheck().await,
        _ => {}
    }
    let cfg = Config::from_env()?;
    let db = sqlx::postgres::PgPoolOptions::new()
        .max_connections(16)
        .acquire_timeout(Duration::from_secs(10))
        .connect(&cfg.database_url)
        .await
        .map_err(|e| format!("database: {e}"))?;
    coffer_api::MIGRATOR.run(&db).await.map_err(|e| format!("migrations: {e}"))?;
    let bind = cfg.bind;
    let state = AppState::new(db, cfg);
    coffer_api::boot_sources(&state).await.map_err(|e| format!("sources: {e:?}"))?;
    coffer_api::scan::fail_interrupted(&state).await.map_err(|e| format!("scans: {e:?}"))?;
    if state.cfg.seed {
        coffer_api::seed::run(&state).await.map_err(|e| format!("seed: {e:?}"))?;
    }
    let purge_state = state.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(3600));
        loop {
            tick.tick().await;
            if let Err(e) = coffer_api::purge(&purge_state).await {
                tracing::warn!(?e, "purge failed");
            }
        }
    });
    let app = coffer_api::router(state);
    let listener = tokio::net::TcpListener::bind(bind).await.map_err(|e| format!("bind {bind}: {e}"))?;
    tracing::info!(%bind, "coffer-api listening");
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .map_err(|e| format!("server: {e}"))
}

/// Container health check without curl (the runtime image is distroless): GET /api/meta on the bound port.
async fn healthcheck() -> Result<(), String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let port = std::env::var("COFFER_BIND").ok().and_then(|b| b.rsplit(':').next().map(str::to_string)).unwrap_or_else(|| "8080".into());
    let fut = async {
        let mut s = tokio::net::TcpStream::connect(format!("127.0.0.1:{port}")).await.map_err(|e| e.to_string())?;
        s.write_all(b"GET /api/meta HTTP/1.0\r\nHost: localhost\r\n\r\n").await.map_err(|e| e.to_string())?;
        let mut buf = [0u8; 16];
        let n = s.read(&mut buf).await.map_err(|e| e.to_string())?;
        let head = String::from_utf8_lossy(&buf[..n]).to_string();
        if head.starts_with("HTTP/1.0 200") || head.starts_with("HTTP/1.1 200") {
            Ok(())
        } else {
            Err(format!("unhealthy: {head}"))
        }
    };
    tokio::time::timeout(Duration::from_secs(3), fut).await.map_err(|_| "health check timed out".to_string())?
}
