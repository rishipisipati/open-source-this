//! Persistence: sqlx compile-checked queries (all parameterised). One module per aggregate.
//! Functions take `impl PgExecutor` so they work on a pool, a connection or a transaction.
//! After adding or changing any `query!`, regenerate `.sqlx` (see TEMPLATE.md).

pub mod catalog;
pub mod classes;
pub mod problems;
pub mod sessions;
pub mod templates;
pub mod users;
