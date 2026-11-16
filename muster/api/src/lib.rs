//! Muster API: an open-source RMM inspired by MSP fleet consoles.
//!
//! One process: Axum HTTP API, SSE fan-out, background ticker and the built-in fleet simulator,
//! backed by Postgres via sqlx.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod alerts;
pub mod app;
pub mod auth;
pub mod config;
pub mod devices;
pub mod error;
pub mod events;
pub mod extract;
pub mod fleet;
pub mod ingest;
pub mod models;
pub mod monitors;
pub mod openapi;
pub mod patches;
pub mod runs;
pub mod scripts;
pub mod seed;
pub mod simulator;
pub mod state;
pub mod ticker;

pub use app::router;
pub use state::AppState;

/// Embedded migrations (generated from handoff/arch/schema.sql).
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");
