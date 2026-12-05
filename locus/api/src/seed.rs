//! Demo seed (SEED_DEMO=true): the demo admin from env, then `seed_demo` for the demo graphs.
//! Runs in one transaction under an advisory lock, so several API tasks starting together are safe.

use chrono::{Duration, Utc};
use sqlx::{PgConnection, PgPool};

use crate::config::Config;
use crate::error::{AppError, AppResult};
use crate::http::auth::hash_new_password;
use crate::domain::examples::seed_graphs;
use crate::http::graphs::new_slug;
use crate::store::{graphs, users, versions};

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

/// Demo graphs for the admin (brief: 10-12 graphs covering every form; 3 with 3-5 versions;
/// 3 shared publicly (one with an explore profile, POIs + regressions off); the tea regression is labelled sample data). Idempotent: skipped when the
/// admin already has graphs. Two bulk inserts (UNNEST), one per table.
async fn seed_demo(conn: &mut PgConnection, _cfg: &Config, admin_id: Option<i64>) -> AppResult<()> {
    let Some(owner) = admin_id else { return Ok(()) };
    let existing = sqlx::query_scalar!(r#"SELECT COUNT(*) AS "n!" FROM graphs WHERE owner_id = $1"#, owner)
        .fetch_one(&mut *conn)
        .await?;
    if existing > 0 {
        return Ok(());
    }
    let seeds = seed_graphs();
    let now = Utc::now();
    let mut owners = Vec::new();
    let mut titles = Vec::new();
    let mut states = Vec::new();
    let mut samples = Vec::new();
    let mut slugs = Vec::new();
    let mut updated = Vec::new();
    let mut next_seq = Vec::new();
    let mut profiles = Vec::new();
    for g in &seeds {
        owners.push(owner);
        titles.push(g.title.to_string());
        states.push(serde_json::to_value(&g.state).map_err(AppError::internal)?);
        samples.push(g.sample);
        slugs.push(if g.share.is_some() { Some(new_slug()?) } else { None });
        profiles.push(serde_json::to_value(g.share.clone().unwrap_or_default()).map_err(AppError::internal)?);
        updated.push(now - Duration::minutes(g.minutes_ago));
        next_seq.push(g.versions.len() as i32 + 1);
    }
    let ids = graphs::insert_many(&mut *conn, &owners, &titles, &states, &samples, &slugs, &updated, &next_seq, &profiles).await?;
    let (mut gids, mut seqs, mut kinds, mut labels, mut vstates, mut created) = (vec![], vec![], vec![], vec![], vec![], vec![]);
    for g in &seeds {
        let Some((id, _)) = ids.iter().find(|(_, t)| t == g.title) else { continue };
        for (k, v) in g.versions.iter().enumerate() {
            gids.push(*id);
            seqs.push(k as i32 + 1);
            kinds.push(v.kind.to_string());
            labels.push(v.label.map(str::to_string));
            vstates.push(serde_json::to_value(&v.state).map_err(AppError::internal)?);
            created.push(now - Duration::minutes(v.minutes_ago));
        }
    }
    let n = versions::insert_many(&mut *conn, &gids, &seqs, &kinds, &labels, &vstates, &created).await?;
    tracing::info!(graphs = ids.len(), versions = n, "seeded demo graphs");
    Ok(())
}
