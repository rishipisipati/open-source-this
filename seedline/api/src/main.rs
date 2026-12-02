//! Seedline API server binary.

use std::net::SocketAddr;
use std::time::Duration;

use seedline::config::Config;
use seedline::http::{router, AppState};
use std::str::FromStr;

use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    // `seedline-api healthcheck`: container probe without curl (the runtime image is distroless).
    if std::env::args().nth(1).as_deref() == Some("healthcheck") {
        std::process::exit(if healthcheck().await { 0 } else { 1 });
    }
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,sqlx=warn,tower_http=info")))
        .init();
    if let Err(e) = run().await {
        tracing::error!(error = %e, "fatal");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), String> {
    let cfg = Config::from_env()?;
    // JIT compilation costs 100+ ms on the small analytic queries here and never pays off.
    let opts = PgConnectOptions::from_str(&cfg.database_url)
        .map_err(|e| format!("invalid DATABASE_URL: {e}"))?
        .options([("jit", "off")]);
    let pool = PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(Duration::from_secs(5))
        .connect_with(opts)
        .await
        .map_err(|e| format!("database connect failed: {e}"))?;
    seedline::bootstrap(&pool, &cfg).await.map_err(|e| format!("bootstrap failed: {e}"))?;

    // hourly purge of expired sessions
    let purge_pool = pool.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(3600));
        loop {
            tick.tick().await;
            match purge_pool.acquire().await {
                Ok(mut c) => match seedline::store::auth::purge_sessions(&mut c, chrono::Utc::now()).await {
                    Ok(n) if n > 0 => tracing::info!(purged = n, "expired sessions removed"),
                    Ok(_) => {}
                    Err(e) => tracing::warn!(error = %e, "session purge failed"),
                },
                Err(e) => tracing::warn!(error = %e, "session purge: no connection"),
            }
        }
    });

    let addr = cfg.bind_addr.clone();
    let app = router(AppState::new(pool, cfg));
    let listener = tokio::net::TcpListener::bind(&addr).await.map_err(|e| format!("bind {addr}: {e}"))?;
    tracing::info!(%addr, "seedline api listening");
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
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
    tokio::select! { () = ctrl_c => {}, () = term => {} }
    tracing::info!("shutting down");
}

async fn healthcheck() -> bool {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let port =
        std::env::var("BIND_ADDR").ok().and_then(|a| a.rsplit(':').next().map(String::from)).unwrap_or_else(|| "8080".into());
    let probe = async {
        let mut s = tokio::net::TcpStream::connect(format!("127.0.0.1:{port}")).await.ok()?;
        s.write_all(b"GET /healthz HTTP/1.0\r\nHost: localhost\r\n\r\n").await.ok()?;
        let mut buf = [0u8; 16];
        s.read_exact(&mut buf).await.ok()?;
        Some(buf.starts_with(b"HTTP/1.1 200") || buf.starts_with(b"HTTP/1.0 200"))
    };
    matches!(tokio::time::timeout(Duration::from_secs(3), probe).await, Ok(Some(true)))
}
