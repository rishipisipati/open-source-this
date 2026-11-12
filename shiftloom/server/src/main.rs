use shiftloom_server::{connect, routes};
use tower_http::{cors::CorsLayer, trace::TraceLayer};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "shiftloom_server=info,tower_http=info".into()))
        .init();

    let db_url = std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite://data/shiftloom.db".into());
    if let Some(path) = db_url.strip_prefix("sqlite://") {
        if let Some(dir) = std::path::Path::new(path.split('?').next().unwrap_or(path)).parent() {
            if !dir.as_os_str().is_empty() {
                std::fs::create_dir_all(dir)?;
            }
        }
    }
    let db = connect(&db_url).await?;

    let mut app = routes::router(routes::AppState { db }).layer(TraceLayer::new_for_http());
    if let Ok(origin) = std::env::var("CORS_ORIGIN") {
        app = app.layer(CorsLayer::new().allow_origin(origin.parse::<axum::http::HeaderValue>()?).allow_methods(tower_http::cors::Any).allow_headers(tower_http::cors::Any));
    }

    let addr = std::env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".into());
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("shiftloom api listening on {addr}");
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
