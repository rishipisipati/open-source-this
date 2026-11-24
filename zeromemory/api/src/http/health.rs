//! GET /api/health: public liveness + engine mode for the top-bar chip. Never probes engines.

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;

use super::AppState;
use crate::model::Health;

pub async fn get(State(st): State<AppState>) -> (StatusCode, Json<Health>) {
    let db_ok = sqlx::query_scalar!("SELECT 1 AS \"one!\"").fetch_one(&st.pool).await.is_ok();
    let h = Health {
        status: if db_ok { "ok" } else { "degraded" },
        db: if db_ok { "ok" } else { "down" },
        mode: st.mode.get(),
        version: env!("CARGO_PKG_VERSION"),
        uptime_ms: st.boot.elapsed().as_millis() as u64,
    };
    (if db_ok { StatusCode::OK } else { StatusCode::SERVICE_UNAVAILABLE }, Json(h))
}
