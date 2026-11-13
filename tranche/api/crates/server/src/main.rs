//! `tranche` — the single binary: API server and admin CLI.
//!
//! ```text
//! tranche [serve]            run migrations, bootstrap the first admin, (optionally) seed, serve
//! tranche migrate            apply database migrations and exit
//! tranche seed               load the demo companies if the workspace is empty
//! tranche user …             manage users (add | set-password | set-role | disable | enable | list)
//! tranche hash-password      print an argon2id PHC hash (password from TRANCHE_PASSWORD or stdin)
//! tranche healthcheck        GET /healthz on the local server (for container health checks)
//! tranche openapi            print the generated OpenAPI document (JSON)
//! ```

use std::net::SocketAddr;
use std::process::ExitCode;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tracing_subscriber::EnvFilter;
use tranche_server::{auth, connect, router, seed, AppState, Config, MIGRATOR};
use utoipa::OpenApi;

fn init_tracing(json: bool) {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,tower_http=info,sqlx=warn"));
    let builder = tracing_subscriber::fmt().with_env_filter(filter);
    if json {
        builder.json().init();
    } else {
        builder.init();
    }
}

async fn healthcheck() -> Result<(), String> {
    let bind = std::env::var("TRANCHE_BIND").unwrap_or_else(|_| "0.0.0.0:8080".into());
    let port = bind.rsplit(':').next().unwrap_or("8080");
    let mut s = tokio::time::timeout(Duration::from_secs(3), tokio::net::TcpStream::connect(format!("127.0.0.1:{port}"))).await.map_err(|_| "timeout")?.map_err(|e| e.to_string())?;
    s.write_all(b"GET /healthz HTTP/1.0\r\nHost: localhost\r\n\r\n").await.map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    tokio::time::timeout(Duration::from_secs(3), s.read_to_end(&mut buf)).await.map_err(|_| "timeout")?.map_err(|e| e.to_string())?;
    let head = String::from_utf8_lossy(&buf);
    if head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200") {
        Ok(())
    } else {
        Err(head.lines().next().unwrap_or("no response").to_string())
    }
}

async fn shutdown() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! { _ = ctrl_c => {}, _ = term => {} }
    tracing::info!("shutting down");
}

async fn serve(cfg: Config) -> Result<(), String> {
    let pool = connect(&cfg).await.map_err(|e| format!("database connection failed: {e}"))?;
    MIGRATOR.run(&pool).await.map_err(|e| format!("migrations failed: {e}"))?;
    auth::bootstrap_admin(&pool, &cfg).await.map_err(|e| e.to_string())?;
    if cfg.seed_demo {
        match seed::seed_if_empty(&pool).await {
            Ok(true) => tracing::info!("loaded demo data (TRANCHE_SEED_DEMO)"),
            Ok(false) => {}
            Err(e) => tracing::warn!(error = %e, "demo seed skipped"),
        }
    }
    let purge_pool = pool.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(3600));
        loop {
            tick.tick().await;
            if let Err(e) = auth::purge(&purge_pool).await {
                tracing::warn!(error = %e, "purge failed");
            }
        }
    });
    let bind = cfg.bind.clone();
    let app = router(AppState::new(pool, cfg));
    let listener = tokio::net::TcpListener::bind(&bind).await.map_err(|e| format!("bind {bind}: {e}"))?;
    tracing::info!(%bind, "tranche listening");
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).with_graceful_shutdown(shutdown()).await.map_err(|e| e.to_string())
}

async fn run(args: Vec<String>) -> Result<(), String> {
    let cmd = args.first().map(String::as_str).unwrap_or("serve");
    match cmd {
        "healthcheck" => return healthcheck().await,
        "openapi" => {
            println!("{}", tranche_server::openapi::ApiDoc::openapi().to_pretty_json().map_err(|e| e.to_string())?);
            return Ok(());
        }
        "hash-password" => {
            let pw = match std::env::var("TRANCHE_PASSWORD") {
                Ok(p) if !p.is_empty() => p,
                _ => {
                    eprint!("Password: ");
                    let mut s = String::new();
                    std::io::stdin().read_line(&mut s).map_err(|e| e.to_string())?;
                    s.trim_end_matches(['\n', '\r']).to_string()
                }
            };
            println!("{}", auth::hash_password(&pw)?);
            return Ok(());
        }
        "-h" | "--help" | "help" => {
            println!("usage: tranche [serve|migrate|seed|user …|hash-password|healthcheck|openapi]");
            return Ok(());
        }
        _ => {}
    }
    let cfg = Config::from_env()?;
    init_tracing(cfg.log_json);
    match cmd {
        "serve" => serve(cfg).await,
        "migrate" => {
            let pool = connect(&cfg).await.map_err(|e| e.to_string())?;
            MIGRATOR.run(&pool).await.map_err(|e| e.to_string())?;
            println!("migrations applied");
            Ok(())
        }
        "seed" => {
            let pool = connect(&cfg).await.map_err(|e| e.to_string())?;
            MIGRATOR.run(&pool).await.map_err(|e| e.to_string())?;
            auth::bootstrap_admin(&pool, &cfg).await.map_err(|e| e.to_string())?;
            if seed::seed_if_empty(&pool).await? {
                println!("demo companies loaded");
            } else {
                println!("workspace already has companies; nothing to do");
            }
            Ok(())
        }
        "user" => {
            let pool = connect(&cfg).await.map_err(|e| e.to_string())?;
            MIGRATOR.run(&pool).await.map_err(|e| e.to_string())?;
            auth::cli(&pool, &args[1..]).await
        }
        other => Err(format!("unknown command `{other}`; try `tranche help`")),
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(args).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
