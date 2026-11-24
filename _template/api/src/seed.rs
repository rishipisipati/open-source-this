//! Demo seed (SEED_DEMO=true): the demo admin from env, then `seed_demo` for domain data.
//! Runs in one transaction under an advisory lock, so several API tasks starting together are safe.

use sqlx::{PgConnection, PgPool};

use crate::config::Config;
use crate::error::{AppError, AppResult};
use crate::http::auth::hash_new_password;
use crate::store::users;

pub async fn ensure_seeded(pool: &PgPool, cfg: &Config) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    sqlx::query!("SELECT pg_advisory_xact_lock(4242)").execute(&mut *tx).await?;
    let admin_id = ensure_admin(&mut tx, cfg).await?;
    seed_demo(&mut tx, cfg, admin_id).await?;
    tx.commit().await?;
    Ok(())
}

/// Create the demo admin when DEMO_ADMIN_EMAIL + DEMO_ADMIN_PASSWORD are set and the user is
/// missing. The password policy (>= 12 chars) is enforced by `hash_new_password`.
async fn ensure_admin(conn: &mut PgConnection, cfg: &Config) -> AppResult<Option<i64>> {
    let (Some(email), Some(password)) = (&cfg.demo_admin_email, &cfg.demo_admin_password) else {
        return Ok(None);
    };
    if let Some(id) = users::id_by_email(&mut *conn, email).await? {
        return Ok(Some(id));
    }
    let pw = password.clone();
    let hash = tokio::task::spawn_blocking(move || hash_new_password(&pw))
        .await
        .map_err(AppError::internal)??;
    let id = users::insert(&mut *conn, email, &cfg.demo_admin_name, &hash).await?;
    tracing::info!(email = %email, "created demo admin");
    Ok(Some(id))
}

/// Domain demo data hook. Keep it deterministic and idempotent: check a sentinel first
/// (e.g. `SELECT COUNT(*) FROM things`) and return when already seeded.
///
/// Bulk inserts: build one Vec per column and insert them in a single round trip with UNNEST:
///
/// ```ignore
/// let (names, sizes): (Vec<String>, Vec<i32>) = ROWS.iter().map(|r| (r.0.to_string(), r.1)).unzip();
/// let ids: Vec<i64> = sqlx::query_scalar!(
///     "INSERT INTO things (name, size) SELECT * FROM UNNEST($1::text[], $2::int4[]) RETURNING id",
///     &names, &sizes
/// )
/// .fetch_all(&mut *conn)
/// .await?;
/// ```
async fn seed_demo(_conn: &mut PgConnection, _cfg: &Config, _admin_id: Option<i64>) -> AppResult<()> {
    Ok(())
}
