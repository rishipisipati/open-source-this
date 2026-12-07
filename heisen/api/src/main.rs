//! `heisen` binary: serve (default), migrate, recompute, seed, user add.

use std::io::BufRead;
use std::net::SocketAddr;
use std::process::ExitCode;
use std::time::Duration;

use heisen_api::config::Config;
use heisen_api::seed::{self, SeedOptions};
use heisen_api::{auth, ensure_admin, recompute, routes, AppState, MIGRATOR};
use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;
use tracing_subscriber::EnvFilter;

type BoxError = Box<dyn std::error::Error + Send + Sync>;

const USAGE: &str = "usage: heisen [serve | migrate | seed | healthcheck | recompute --project <slug> | user add <email> <display name>]
  user add reads the password from the first line of stdin.
  Configuration: see .env.example (DATABASE_URL is required).";

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,sqlx=warn")),
        )
        .init();
    match run(std::env::args().skip(1).collect()).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!(error = %e, "fatal");
            eprintln!("heisen: {e}");
            ExitCode::FAILURE
        }
    }
}

async fn connect(config: &Config) -> Result<PgPool, BoxError> {
    let pool = PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(Duration::from_secs(5))
        .connect(&config.database_url)
        .await?;
    MIGRATOR.run(&pool).await?;
    Ok(pool)
}

async fn run(args: Vec<String>) -> Result<(), BoxError> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    if args.as_slice() == ["healthcheck"] {
        return healthcheck().await;
    }
    let config = Config::from_env()?;
    match args.as_slice() {
        [] | ["serve"] => serve(config).await,
        ["migrate"] => {
            connect(&config).await?;
            tracing::info!("migrations applied");
            Ok(())
        }
        ["seed"] => {
            let pool = connect(&config).await?;
            seed_demo(&pool, &config).await
        }
        ["recompute", "--project", slug] => {
            let pool = connect(&config).await?;
            let mut tx = pool.begin().await?;
            let project = routes::project_id(&mut *tx, slug)
                .await
                .map_err(|e| e.to_string())?;
            recompute::lock_project(&mut tx, project).await?;
            recompute::recompute(&mut tx, project, chrono::Utc::now()).await?;
            tx.commit().await?;
            Ok(())
        }
        ["user", "add", email, name @ ..] if !name.is_empty() => {
            let pool = connect(&config).await?;
            let mut password = String::new();
            std::io::stdin().lock().read_line(&mut password)?;
            let hash = auth::hash_password(password.trim_end_matches(['\r', '\n']))?;
            sqlx::query!(
                "INSERT INTO users (email, display_name, password_hash) VALUES ($1::text::citext, $2, $3)",
                email,
                name.join(" "),
                hash
            )
            .execute(&pool)
            .await?;
            tracing::info!(email, "user created");
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}

async fn seed_demo(pool: &PgPool, config: &Config) -> Result<(), BoxError> {
    let password = config
        .admin_password
        .clone()
        .unwrap_or_else(|| "heisen-demo".to_string());
    let opts = SeedOptions::demo(
        &config.admin_email,
        &password,
        config.seed_ingest_token.clone(),
    );
    if seed::seed_if_empty(pool, &opts).await? {
        tracing::info!(admin = %config.admin_email, "demo data seeded");
    } else {
        tracing::info!("a project already exists; seed skipped");
    }
    Ok(())
}

async fn serve(config: Config) -> Result<(), BoxError> {
    let pool = connect(&config).await?;
    if let Some(password) = &config.admin_password {
        if ensure_admin(&pool, &config.admin_email, password).await? {
            tracing::info!(admin = %config.admin_email, "admin user created");
        }
    }
    if config.seed {
        seed_demo(&pool, &config).await?;
    }

    let purge_pool = pool.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(3600));
        loop {
            tick.tick().await;
            match auth::purge_expired_sessions(&purge_pool).await {
                Ok(n) if n > 0 => tracing::info!(purged = n, "expired sessions removed"),
                Ok(_) => {}
                Err(e) => tracing::warn!(error = %e, "session purge failed"),
            }
        }
    });

    let bind = config.bind;
    let app = heisen_api::app(AppState::new(pool, config));
    let listener = tokio::net::TcpListener::bind(bind).await?;
    tracing::info!(%bind, version = env!("CARGO_PKG_VERSION"), "heisen listening");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown())
    .await?;
    Ok(())
}

/// Container healthcheck without curl (distroless): GET /api/v1/health on the local port.
async fn healthcheck() -> Result<(), BoxError> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let port = std::env::var("HEISEN_BIND")
        .ok()
        .and_then(|b| b.rsplit(':').next().map(str::to_string))
        .unwrap_or_else(|| "8080".to_string());
    let check = async {
        let mut stream = tokio::net::TcpStream::connect(format!("127.0.0.1:{port}")).await?;
        stream
            .write_all(b"GET /api/v1/health HTTP/1.0\r\nHost: localhost\r\n\r\n")
            .await?;
        let mut head = [0u8; 12];
        stream.read_exact(&mut head).await?;
        Ok::<_, std::io::Error>(head)
    };
    let head = tokio::time::timeout(Duration::from_secs(3), check).await??;
    if head.ends_with(b" 200") {
        Ok(())
    } else {
        Err(format!("unhealthy: {}", String::from_utf8_lossy(&head)).into())
    }
}

async fn shutdown() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = term => {},
    }
    tracing::info!("shutting down");
}
