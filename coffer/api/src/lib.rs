//! Coffer API: a self-hosted governance plane over storage you own.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod audit;
pub mod auth;
pub mod config;
pub mod dto;
pub mod engine;
pub mod error;
pub mod extract;
pub mod openapi;
pub mod routes;
pub mod scan;
pub mod seed;
pub mod state;
pub mod storage;
pub mod types;
pub mod util;

use uuid::Uuid;

use crate::config::SourceConfig;
use crate::error::ApiResult;
use crate::state::AppState;

pub use routes::router;

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// Registers a configured source (row + root folder item) and returns its id.
pub async fn ensure_source(state: &AppState, sc: &SourceConfig) -> ApiResult<Uuid> {
    let kind = match sc.kind {
        types::SourceKind::Local => "local",
        types::SourceKind::S3 => "s3",
    };
    let mut tx = state.db.begin().await?;
    let existing = sqlx::query_scalar!("SELECT id FROM sources WHERE name = $1 ORDER BY created_at LIMIT 1", sc.name)
        .fetch_optional(&mut *tx)
        .await?;
    let id = match existing {
        Some(id) => {
            sqlx::query!("UPDATE sources SET kind = $2::text::source_kind, root = $3 WHERE id = $1", id, kind, sc.root)
                .execute(&mut *tx)
                .await?;
            id
        }
        None => {
            let id = sqlx::query_scalar!(
                "INSERT INTO sources (name, kind, root) VALUES ($1, $2::text::source_kind, $3) RETURNING id",
                sc.name,
                kind,
                sc.root
            )
            .fetch_one(&mut *tx)
            .await?;
            sqlx::query!("INSERT INTO items (source_id, kind, name, key) VALUES ($1, 'folder', $2, '')", id, sc.name)
                .execute(&mut *tx)
                .await?;
            id
        }
    };
    tx.commit().await?;
    Ok(id)
}

/// Registers every configured source and opens its storage backend.
pub async fn boot_sources(state: &AppState) -> ApiResult<()> {
    for sc in state.cfg.sources.clone() {
        let id = ensure_source(state, &sc).await?;
        let st = storage::open(sc.kind, &sc.root)?;
        state.set_storage(id, st);
        tracing::info!(source = %sc.name, root = %sc.root, "source connected");
    }
    Ok(())
}

/// Hourly purge: login attempts older than 24 h and expired sessions.
pub async fn purge(state: &AppState) -> ApiResult<()> {
    sqlx::query!("DELETE FROM login_attempts WHERE attempted_at < now() - interval '24 hours'").execute(&state.db).await?;
    sqlx::query!(
        "DELETE FROM sessions WHERE expires_at < now() OR last_seen_at < now() - make_interval(secs => $1)",
        auth::SESSION_IDLE_SECS as f64
    )
    .execute(&state.db)
    .await?;
    Ok(())
}
