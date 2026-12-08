//! `fogline` binary.
//!
//!   fogline                         run the API (env: see .env.example)
//!   fogline set-password <email>    create a user or set its password; reads the
//!                                   password from FOGLINE_NEW_PASSWORD or stdin
//!   fogline healthcheck             GET /api/health on the local port (for Docker,
//!                                   whose distroless image has no curl)

use fogline_server::config::Config;
use fogline_server::{auth, build_state, router, seed, spawn_background};
use sqlx::postgres::PgPoolOptions;
use std::net::SocketAddr;
use std::process::ExitCode;
use std::time::Duration;
use tracing::{error, info, warn};
use tracing_subscriber::EnvFilter;

/// Exit 0 when `GET /api/health` on 127.0.0.1:$FOGLINE_PORT answers 200.
fn healthcheck() -> ExitCode {
    use std::io::{Read, Write};
    let port = std::env::var("FOGLINE_PORT")
        .ok()
        .and_then(|p| p.parse::<u16>().ok())
        .unwrap_or(7340);
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let ok = (|| -> std::io::Result<bool> {
        let mut s = std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(2))?;
        s.set_read_timeout(Some(Duration::from_secs(3)))?;
        s.write_all(b"GET /api/health HTTP/1.0\r\nHost: 127.0.0.1\r\n\r\n")?;
        let mut buf = [0u8; 16];
        let n = s.read(&mut buf)?;
        Ok(buf[..n].starts_with(b"HTTP/1.0 200") || buf[..n].starts_with(b"HTTP/1.1 200"))
    })()
    .unwrap_or(false);
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    if std::env::args().nth(1).as_deref() == Some("healthcheck") {
        return healthcheck();
    }
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,sqlx=warn")),
        )
        .init();
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            error!("{e}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), String> {
    let cfg = Config::from_env().map_err(|e| e.to_string())?;
    let db = PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(Duration::from_secs(5))
        .connect(&cfg.database_url)
        .await
        .map_err(|e| format!("cannot connect to the database: {e}"))?;
    sqlx::migrate!("./migrations")
        .run(&db)
        .await
        .map_err(|e| format!("migrations failed: {e}"))?;

    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("set-password") {
        let email = args.get(2).ok_or("usage: fogline set-password <email>")?;
        let password = match std::env::var("FOGLINE_NEW_PASSWORD") {
            Ok(p) => p,
            Err(_) => {
                let mut line = String::new();
                std::io::stdin()
                    .read_line(&mut line)
                    .map_err(|e| e.to_string())?;
                line.trim_end_matches(['\r', '\n']).to_string()
            }
        };
        auth::set_password(&db, email, &password)
            .await
            .map_err(|e| format!("{:?}", e.problem()))?;
        info!(email, "password set");
        return Ok(());
    }

    let secret = auth::load_secret(cfg.secret_hex.as_deref(), &cfg.data_dir)?;
    if let (Some(email), Some(pw)) = (&cfg.user_email, &cfg.user_password) {
        auth::set_password(&db, email, pw)
            .await
            .map_err(|e| format!("FOGLINE_USER_PASSWORD: {:?}", e.problem()))?;
    }
    let thresholds = fogline_server::db::load_thresholds(&db)
        .await
        .map_err(|e| e.to_string())?;
    if cfg.seed {
        match seed::seed_if_empty(&db, thresholds, cfg.raw_keep_matches).await {
            Ok(true) => info!(
                "demo data created: sign in as {} / {}",
                auth::DEMO_EMAIL,
                auth::DEMO_PASSWORD
            ),
            Ok(false) => info!("database not empty; skipping demo seed"),
            Err(e) => return Err(format!("seeding failed: {:?}", e.problem())),
        }
    }
    let bind = cfg.bind;
    if !bind.ip().is_loopback() {
        warn!(%bind, "listening beyond localhost; anyone who can reach this address can try to sign in");
    }
    let (state, channels) = build_state(db, cfg, secret)
        .await
        .map_err(|e| format!("startup: {e}"))?;
    spawn_background(&state, channels);
    let app = router(state);
    let listener = tokio::net::TcpListener::bind(bind)
        .await
        .map_err(|e| format!("bind {bind}: {e}"))?;
    info!(%bind, "fogline listening");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async {
        let _ = tokio::signal::ctrl_c().await;
    })
    .await
    .map_err(|e| e.to_string())
}
