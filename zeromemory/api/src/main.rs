use std::net::SocketAddr;
use std::time::Duration;
use tracing_subscriber::EnvFilter;

/// `zeromemory-api healthcheck`: GET /healthz on the local port (the runtime image has no curl).
async fn healthcheck() -> std::process::ExitCode {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let port = std::env::var("ZEROMEMORY_BIND")
        .ok()
        .and_then(|b| b.parse::<SocketAddr>().ok())
        .map_or(8080, |a| a.port());
    let check = async {
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await?;
        s.write_all(b"GET /healthz HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").await?;
        let mut buf = [0u8; 16];
        let n = s.read(&mut buf).await?;
        Ok::<bool, std::io::Error>(buf[..n].starts_with(b"HTTP/1.1 200"))
    };
    match tokio::time::timeout(Duration::from_secs(3), check).await {
        Ok(Ok(true)) => std::process::ExitCode::SUCCESS,
        _ => std::process::ExitCode::FAILURE,
    }
}

#[tokio::main]
async fn main() -> std::process::ExitCode {
    if std::env::args().nth(1).as_deref() == Some("healthcheck") {
        return healthcheck().await;
    }
    let cfg = match zeromemory_api::Config::from_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("config error: {e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    harden_process();
    // Clamp payload-capable targets (hyper, tungstenite, sqlx, ...) to info whatever RUST_LOG says.
    let (directives, level) = zeromemory_api::logging::clamp_directives(std::env::var("RUST_LOG").ok().as_deref());
    zeromemory_api::logging::set_effective_level(level);
    let filter = EnvFilter::try_new(&directives).unwrap_or_else(|_| EnvFilter::new("info"));
    if cfg.log_json {
        tracing_subscriber::fmt().json().with_env_filter(filter).init();
    } else {
        tracing_subscriber::fmt().with_env_filter(filter).init();
    }
    let bind = cfg.bind;
    let state = match zeromemory_api::bootstrap(cfg).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "startup failed");
            return std::process::ExitCode::FAILURE;
        }
    };
    let pool = state.pool.clone();
    let hub = state.hub.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(3600));
        loop {
            tick.tick().await;
            match zeromemory_api::store::sessions::purge_expired(&pool).await {
                Ok(n) if n > 0 => tracing::info!(purged = n, "expired sessions purged"),
                Ok(_) => {}
                Err(e) => tracing::warn!(error = %e, "session purge failed"),
            }
        }
    });
    zeromemory_api::prewarm::spawn_watcher(state.clone());
    let app = zeromemory_api::http::router(state);
    let listener = match tokio::net::TcpListener::bind(bind).await {
        Ok(l) => l,
        Err(e) => {
            tracing::error!(error = %e, %bind, "bind failed");
            return std::process::ExitCode::FAILURE;
        }
    };
    tracing::info!(%bind, "api listening");
    let server = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(async move {
            shutdown_signal().await;
            // Every open call wipes in parallel (W6 budget 1 s) and gets its receipt; 5 s overall.
            hub.end_all(zeromemory_api::domain::wipe::EndReason::ServerShutdown);
            if !hub.wait_empty(Duration::from_secs(5)).await {
                tracing::warn!(open = hub.active(), "calls still open at shutdown");
            }
        });
    if let Err(e) = server.await {
        tracing::error!(error = %e, "server error");
        return std::process::ExitCode::FAILURE;
    }
    std::process::ExitCode::SUCCESS
}

/// No core dumps (they would contain call buffers) and no same-uid ptrace (ADR section 7).
fn harden_process() {
    #[cfg(unix)]
    {
        let zero = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
        // SAFETY: setrlimit reads a valid, initialised struct; no memory is shared.
        let core_ok = unsafe { libc::setrlimit(libc::RLIMIT_CORE, &zero) } == 0;
        #[cfg(target_os = "linux")]
        // SAFETY: PR_SET_DUMPABLE takes plain integer arguments.
        let dump_ok = unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0) } == 0;
        #[cfg(not(target_os = "linux"))]
        let dump_ok = true;
        if !(core_ok && dump_ok) {
            eprintln!("warning: could not disable core dumps / ptrace");
        }
    }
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
