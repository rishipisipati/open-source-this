//! tells-host [--dir web/dist] [--addr 0.0.0.0:8080]  (or TELLS_DIR / TELLS_ADDR)
//! Serves the built app. No request logging: nothing here records visitor IPs.

use std::process::ExitCode;

fn setting(flag: &str, env: &str, default: &str) -> String {
    let args: Vec<String> = std::env::args().collect();
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1).cloned())
        .or_else(|| std::env::var(env).ok())
        .unwrap_or_else(|| default.to_owned())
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
    tokio::select! { () = ctrl_c => {}, () = term => {} }
}

/// `tells-host --check http://127.0.0.1:8080/` style health probe for distroless images
/// (no curl/wget there): exits 0 if a GET / answers 200.
async fn health(addr: &str) -> ExitCode {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let addr = addr.replace("0.0.0.0", "127.0.0.1");
    let Ok(mut s) = tokio::net::TcpStream::connect(&addr).await else { return ExitCode::FAILURE };
    let req = format!("HEAD / HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    if s.write_all(req.as_bytes()).await.is_err() {
        return ExitCode::FAILURE;
    }
    let mut buf = [0u8; 16];
    match s.read(&mut buf).await {
        Ok(n) if buf[..n].starts_with(b"HTTP/1.1 200") => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let dir = setting("--dir", "TELLS_DIR", "web/dist");
    let addr = setting("--addr", "TELLS_ADDR", "0.0.0.0:8080");
    if std::env::args().any(|a| a == "--health") {
        return health(&addr).await;
    }
    let policy = match tells_host::policy() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("tells-host: {e}");
            return ExitCode::FAILURE;
        }
    };
    let listener = match tokio::net::TcpListener::bind(&addr).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("tells-host: cannot bind {addr}: {e}");
            return ExitCode::FAILURE;
        }
    };
    eprintln!("tells-host: serving {dir} on http://{addr} (no request logging)");
    match axum::serve(listener, tells_host::app(&dir, policy)).with_graceful_shutdown(shutdown()).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("tells-host: {e}");
            ExitCode::FAILURE
        }
    }
}
