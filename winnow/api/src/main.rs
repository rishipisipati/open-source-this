use std::net::SocketAddr;
use std::time::Duration;
use tracing_subscriber::EnvFilter;

/// `winnow-api healthcheck`: GET /healthz on the local port (the runtime image has no curl).
async fn healthcheck() -> std::process::ExitCode {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let port = std::env::var("WINNOW_BIND")
        .ok()
        .and_then(|b| b.parse::<SocketAddr>().ok())
        .map_or(8080, |a| a.port());
    let check = async {
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await?;
        s.write_all(b"GET /healthz HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .await?;
        let mut buf = [0u8; 16];
        let n = s.read(&mut buf).await?;
        Ok::<bool, std::io::Error>(buf[..n].starts_with(b"HTTP/1.1 200"))
    };
    match tokio::time::timeout(Duration::from_secs(3), check).await {
        Ok(Ok(true)) => std::process::ExitCode::SUCCESS,
        _ => std::process::ExitCode::FAILURE,
    }
}

/// `winnow-api migrate`: apply migrations and exit.
/// `winnow-api import-maildir <path> --matter <name>`: ingest a Maildir tree (one folder per custodian).
async fn admin_command(cmd: &str, args: &[String]) -> std::process::ExitCode {
    let Ok(url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL is required");
        return std::process::ExitCode::FAILURE;
    };
    let pool = match sqlx::PgPool::connect(&url).await {
        Ok(p) => p,
        Err(e) => {
            eprintln!("connect: {e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    if let Err(e) = winnow_api::MIGRATOR.run(&pool).await {
        eprintln!("migrate: {e}");
        return std::process::ExitCode::FAILURE;
    }
    if cmd == "migrate" {
        println!("migrations applied");
        return std::process::ExitCode::SUCCESS;
    }
    let path = args.first().filter(|a| !a.starts_with("--"));
    let name = args
        .iter()
        .position(|a| a == "--matter")
        .and_then(|i| args.get(i + 1));
    let (Some(path), Some(name)) = (path, name) else {
        eprintln!("usage: winnow-api import-maildir <path> --matter <name>");
        return std::process::ExitCode::FAILURE;
    };
    let root = std::path::PathBuf::from(path);
    let matter = name.clone();
    let corpus =
        match tokio::task::spawn_blocking(move || winnow_api::ingest::read_maildir(&root, &matter))
            .await
        {
            Ok(Ok(c)) => c,
            Ok(Err(e)) => {
                eprintln!("read maildir: {e}");
                return std::process::ExitCode::FAILURE;
            }
            Err(e) => {
                eprintln!("read maildir: {e}");
                return std::process::ExitCode::FAILURE;
            }
        };
    let res = async {
        let mut tx = pool.begin().await?;
        let s = winnow_api::ingest::ingest(&mut tx, &corpus, false, None).await?;
        tx.commit().await?;
        Ok::<_, winnow_api::error::AppError>(s)
    }
    .await;
    match res {
        Ok(s) => {
            println!(
                "imported matter {} ({} custodians, {} documents, {} unique, {} threads). Set WINNOW_ACTIVE_MATTER={} to review it; the index builds on start.",
                s.matter_id,
                corpus.custodians.len(),
                s.documents,
                s.unique,
                s.threads,
                s.matter_id
            );
            std::process::ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("import failed: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[tokio::main]
async fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("healthcheck") => return healthcheck().await,
        Some(cmd @ ("migrate" | "import-maildir")) => {
            let _ = tracing_subscriber::fmt()
                .with_env_filter(EnvFilter::new("warn"))
                .try_init();
            return admin_command(cmd, &args[2..]).await;
        }
        _ => {}
    }
    let cfg = match winnow_api::Config::from_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("config error: {e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,tower_http=info,sqlx=warn"));
    if cfg.log_json {
        tracing_subscriber::fmt()
            .json()
            .with_env_filter(filter)
            .init();
    } else {
        tracing_subscriber::fmt().with_env_filter(filter).init();
    }
    let bind = cfg.bind;
    let state = match winnow_api::bootstrap(cfg).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "startup failed");
            return std::process::ExitCode::FAILURE;
        }
    };
    let pool = state.pool.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(3600));
        loop {
            tick.tick().await;
            match winnow_api::store::sessions::purge_expired(&pool).await {
                Ok(n) if n > 0 => tracing::info!(purged = n, "expired sessions purged"),
                Ok(_) => {}
                Err(e) => tracing::warn!(error = %e, "session purge failed"),
            }
        }
    });
    let app = winnow_api::http::router(state);
    let listener = match tokio::net::TcpListener::bind(bind).await {
        Ok(l) => l,
        Err(e) => {
            tracing::error!(error = %e, %bind, "bind failed");
            return std::process::ExitCode::FAILURE;
        }
    };
    tracing::info!(%bind, "api listening");
    let server = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal());
    if let Err(e) = server.await {
        tracing::error!(error = %e, "server error");
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}

/// Resolves on Ctrl-C or SIGTERM (what `docker stop` and ECS send).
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
        () = ctrl_c => {},
        () = term => {},
    }
}
