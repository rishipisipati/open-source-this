//! Persistence: sqlx compile-checked queries (all parameterised). One module per aggregate.
//! Functions take `impl PgExecutor` so they work on a pool, a connection or a transaction.
//! After adding or changing any `query!`, regenerate `.sqlx` (see TEMPLATE.md).
//! Nothing from a call is ever written here: personas and voices are configuration only.

pub mod personas;
pub mod sessions;
pub mod users;
pub mod voices;
pub mod vow;
