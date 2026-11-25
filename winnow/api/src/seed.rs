//! Demo seed (SEED_DEMO=true): the demo admin from env, then `seed_demo` for domain data.
//! Runs in one transaction under an advisory lock, so several API tasks starting together are safe.

use sqlx::{PgConnection, PgPool};

use crate::config::Config;
use crate::error::{AppError, AppResult};
use crate::http::auth::hash_new_password;
use crate::http::searching::SearchRequest;
use crate::http::AppState;
use crate::store::users;

pub async fn ensure_seeded(pool: &PgPool, cfg: &Config) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    sqlx::query!("SELECT pg_advisory_xact_lock(4242)")
        .execute(&mut *tx)
        .await?;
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
    tracing::info!(user_id = id, "created demo admin");
    Ok(Some(id))
}

/// Demo reviewers and the generated corpus (idempotent: skipped when a matter exists).
async fn seed_demo(conn: &mut PgConnection, cfg: &Config, admin_id: Option<i64>) -> AppResult<()> {
    if let Some(id) = admin_id {
        sqlx::query("UPDATE users SET role = 'admin' WHERE id = $1")
            .bind(id)
            .execute(&mut *conn)
            .await?;
    }
    if let Some(pw) = &cfg.demo_reviewer_password {
        for (email, name) in &cfg.demo_reviewers {
            if users::id_by_email(&mut *conn, email).await?.is_none() {
                let pw = pw.clone();
                let hash = tokio::task::spawn_blocking(move || hash_new_password(&pw))
                    .await
                    .map_err(AppError::internal)??;
                users::insert(&mut *conn, email, name, &hash).await?;
            }
        }
    }
    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM matters)")
        .fetch_one(&mut *conn)
        .await?;
    if exists {
        return Ok(());
    }
    let t0 = std::time::Instant::now();
    let (seed, size) = (cfg.corpus_seed, cfg.corpus_size);
    let corpus =
        tokio::task::spawn_blocking(move || crate::domain::generator::generate(seed, size))
            .await
            .map_err(AppError::internal)?;
    let gen_ms = t0.elapsed().as_millis() as u64;
    let stats = crate::ingest::ingest(conn, &corpus, true, Some(seed as i64)).await?;
    tracing::info!(
        size,
        gen_ms,
        total_ms = t0.elapsed().as_millis() as u64,
        documents = stats.documents,
        "demo corpus generated and ingested"
    );
    Ok(())
}

/// Second seed phase (needs the search index): saved searches, a batch partly coded by the demo
/// reviewer, a trained model and one finished production. Idempotent (sentinel: saved searches).
pub async fn seed_review_state(st: &AppState) -> AppResult<()> {
    let Ok(ctx) = crate::http::common::matter(st).await else {
        return Ok(());
    };
    if !ctx.is_demo {
        return Ok(());
    }
    let mut tx = st.pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(4243)")
        .execute(&mut *tx)
        .await?;
    let done: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM saved_searches WHERE matter_id = $1)")
            .bind(ctx.id)
            .fetch_one(&mut *tx)
            .await?;
    if done {
        return Ok(());
    }
    let admin: Option<i64> =
        sqlx::query_scalar("SELECT id FROM users WHERE role = 'admin' ORDER BY id LIMIT 1")
            .fetch_optional(&mut *tx)
            .await?;
    let reviewer: Option<i64> =
        sqlx::query_scalar("SELECT id FROM users WHERE role = 'reviewer' ORDER BY id LIMIT 1")
            .fetch_optional(&mut *tx)
            .await?;
    let searches = [
        (
            "Shipment delays",
            "containers OR delay OR \"delivery window\"",
            serde_json::json!({}),
        ),
        (
            "Penalty clause",
            "\"penalty clause\" OR \"liquidated damages\"",
            serde_json::json!({}),
        ),
        (
            "Disputed invoices",
            "invoice AND (disputed OR \"short-paid\" OR deduction)",
            serde_json::json!({}),
        ),
        (
            "Outside counsel",
            "",
            serde_json::json!({"to": "pellmaw-law.example"}),
        ),
    ];
    let mut first = None;
    for (name, q, filters) in &searches {
        let id: i64 = sqlx::query_scalar("INSERT INTO saved_searches (matter_id, name, query, filters, options, created_by) VALUES ($1, $2, $3, $4, $5, $6) RETURNING id")
            .bind(ctx.id)
            .bind(name)
            .bind(q)
            .bind(filters)
            .bind(serde_json::json!({"collapse_duplicates": true, "inclusive_only": false}))
            .bind(admin)
            .fetch_one(&mut *tx)
            .await?;
        first.get_or_insert(id);
    }
    let first = first.unwrap_or_default();
    let req = SearchRequest {
        q: searches[0].1.to_string(),
        ..Default::default()
    };
    let ids =
        crate::http::searching::primaries(&crate::http::searching::execute(st, &ctx, &req).await?);
    let ids: Vec<i64> = ids.into_iter().take(400).collect();
    let bid = crate::http::searching::insert_batch(
        &mut tx,
        ctx.id,
        "Shipment delays - first pass",
        "search",
        Some(first),
        &ids,
        admin,
    )
    .await?;
    let coded = (ids.len() * 3 / 5).max(1);
    crate::http::matter::demo_code(
        &mut tx,
        ctx.id,
        reviewer,
        &ids[..coded.min(ids.len())],
        0.05,
        4242,
        Some(bid),
    )
    .await?;
    // Some ordinary documents too, so the first model sees both classes.
    let noise = crate::http::matter::queue_ids(&mut tx, ctx.id, None, None, 60).await?;
    crate::http::matter::demo_code(&mut tx, ctx.id, reviewer, &noise, 0.05, 4243, None).await?;
    tx.commit().await?;
    match crate::train::train(&st.pool, ctx.id, None, admin).await {
        Ok(_) => {}
        Err(AppError::Validation(_)) => tracing::warn!("seed: not enough codes to train"),
        Err(e) => return Err(e),
    }
    // One finished production from the first saved search.
    let ctx = crate::http::common::matter(st).await?;
    let src: crate::http::productions::Source = serde_json::from_value(
        serde_json::json!({"kind": "saved_search", "saved_search_id": first}),
    )
    .map_err(AppError::internal)?;
    let plan = crate::http::productions::plan(st, &ctx, &src, "WIN", 1).await?;
    let mut tx = st.pool.begin().await?;
    let (pid, job) = crate::http::productions::insert(
        &mut tx,
        &ctx,
        "Volume 001 - shipment delays",
        &src,
        &plan,
        admin,
    )
    .await?;
    sqlx::query("UPDATE jobs SET status = 'running', started_at = now() WHERE id = $1")
        .bind(job)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    let msg =
        crate::http::productions::build(&st.pool, &st.cfg.export_dir, ctx.id, pid, plan, None)
            .await?;
    sqlx::query(
        "UPDATE jobs SET status = 'succeeded', finished_at = now(), message = $2 WHERE id = $1",
    )
    .bind(job)
    .bind(msg)
    .execute(&st.pool)
    .await?;
    tracing::info!(
        matter_id = ctx.id,
        batch_id = bid,
        production_id = pid,
        "seeded review state"
    );
    Ok(())
}
