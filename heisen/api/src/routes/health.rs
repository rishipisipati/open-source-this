use std::time::Duration;

use axum::extract::State;
use axum::Json;
use serde::Serialize;

use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

#[derive(Serialize)]
pub struct Health {
    status: &'static str,
    database: &'static str,
    version: &'static str,
}

/// `GET /api/v1/health`: 200 when the database answers within 2 s, else 503.
pub async fn health(State(state): State<AppState>) -> ApiResult<Json<Health>> {
    let ping = sqlx::query_scalar!("SELECT 1 AS \"one!\"").fetch_one(&state.pool);
    match tokio::time::timeout(Duration::from_secs(2), ping).await {
        Ok(Ok(_)) => Ok(Json(Health {
            status: "ok",
            database: "ok",
            version: env!("CARGO_PKG_VERSION"),
        })),
        Ok(Err(e)) => {
            tracing::warn!(error = %e, "health check: database error");
            Err(ApiError::Unavailable(
                "Database is not reachable.".to_string(),
            ))
        }
        Err(_) => Err(ApiError::Unavailable(
            "Database did not answer within 2 s.".to_string(),
        )),
    }
}
