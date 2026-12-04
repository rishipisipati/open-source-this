//! Plumbline API: item bank, form assembly, delivery and item analysis for one certification program.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

pub mod config;
pub mod engine;
pub mod error;
pub mod http;
pub mod openapi;
pub mod security;
pub mod seed;
pub mod seed_content;
pub mod store;

pub use http::{router, AppState};

/// Embedded migrations (api/migrations).
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");
