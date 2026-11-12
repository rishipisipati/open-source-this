use porchlight_api::{db, router, AppState};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,tower_http=info".into()),
        )
        .init();

    let url = std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite://porchlight.db".into());
    let addr = std::env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".into());

    let pool = db::connect(&url).await?;
    if std::env::var("SEED_DEMO")
        .map(|v| v != "false")
        .unwrap_or(true)
    {
        db::seed_if_empty(&pool).await?;
    }

    let app = router(AppState { pool });
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("porchlight api listening on {addr}");
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
