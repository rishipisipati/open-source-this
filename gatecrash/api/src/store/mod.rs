//! Persistence: sqlx compile-checked queries (all parameterised). One module per aggregate.
//! Functions take `impl PgExecutor` so they work on a pool, a connection or a transaction.
//! After adding or changing any `query!`, regenerate `.sqlx` (see TEMPLATE.md).

pub mod banks;
pub mod records;
pub mod rides;
pub mod sessions;
pub mod users;
