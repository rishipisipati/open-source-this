//! Pure domain logic: no sqlx, axum or tokio. Everything here is unit-tested without a database.

pub mod attribution;
pub mod metrics;
pub mod money;
pub mod replay;
pub mod rules;
pub mod seeddata;
pub mod sim;
pub mod stage;
pub mod template;
