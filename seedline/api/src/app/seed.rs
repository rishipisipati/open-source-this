//! Startup seeding: admin user from env, and the demo world (SEED_DEMO=true) when the database is empty.

use chrono::{Duration, DurationRound, Utc};
use rand::Rng;
use sqlx::PgPool;

use super::advance::{advance, Human};
use crate::adapter::SimShop;
use crate::config::Config;
use crate::domain::seeddata::{self, PRODUCTS};
use crate::domain::sim::stream;
use crate::domain::stage::Stage;
use crate::error::{AppError, AppResult};
use crate::store::{self, campaigns::Audience};

pub const SHOP_NAME: &str = "Glowhaus Beauty";
pub const HISTORY_DAYS: i32 = 120;
const UNREVIEWED_DAYS: i32 = 4;

/// Creates the configured admin if it does not exist yet. Returns the admin's id.
pub async fn ensure_admin(pool: &PgPool, cfg: &Config) -> AppResult<Option<i64>> {
    let (Some(email), Some(password)) = (&cfg.admin_email, &cfg.admin_password) else { return Ok(None) };
    let mut conn = pool.acquire().await?;
    if let Some(u) = store::auth::user_by_email(&mut conn, email).await? {
        return Ok(Some(u.id));
    }
    let pw = password.clone();
    let hash = tokio::task::spawn_blocking(move || super::auth::hash_password(&pw))
        .await
        .map_err(AppError::internal)?
        .map_err(AppError::Internal)?;
    let id = store::auth::insert_user(&mut conn, email, &hash, &cfg.admin_display_name).await?;
    tracing::info!(%email, "admin user created");
    Ok(Some(id))
}

fn audience_json(a: &Audience) -> serde_json::Value {
    serde_json::json!({
        "tiers": a.tiers, "stages": a.stages, "categories": a.categories,
        "roi_min_bps": a.roi_min_bps, "roi_max_bps": a.roi_max_bps,
    })
}

/// Loads ~120 days of demo history through the same tick code the API uses. No-op if data exists.
pub async fn seed_demo(pool: &PgPool, cfg: &Config) -> AppResult<bool> {
    seed_world(pool, cfg, 400 * cfg.seed_scale as usize, HISTORY_DAYS).await
}

/// Seeds `creators` creators and `days` (>= 25) days of history. Used by `seed_demo` and by tests.
pub async fn seed_world(pool: &PgPool, cfg: &Config, creators: usize, days: i32) -> AppResult<bool> {
    let days = days.max(UNREVIEWED_DAYS + 21);
    let started = std::time::Instant::now();
    {
        let mut conn = pool.acquire().await?;
        if !store::overview::is_empty(&mut conn).await? {
            tracing::info!("database already has data; skipping demo seed");
            return Ok(false);
        }
    }
    let admin_id = ensure_admin(pool, cfg).await?.ok_or_else(|| AppError::Internal("SEED_DEMO needs an admin user".into()))?;
    let seed = cfg.sim_seed;
    let today = Utc::now().duration_trunc(Duration::days(1)).map_err(AppError::internal)?;
    let epoch = today - Duration::days(i64::from(days));

    let mut tx = pool.begin().await?;
    store::sim::insert_state(&mut tx, seed, epoch, SHOP_NAME).await?;
    store::overview::insert_products(
        &mut tx,
        &PRODUCTS.iter().map(|p| p.sku.to_string()).collect::<Vec<_>>(),
        &PRODUCTS.iter().map(|p| p.name.to_string()).collect::<Vec<_>>(),
        &PRODUCTS.iter().map(|p| p.category.to_string()).collect::<Vec<_>>(),
        &PRODUCTS.iter().map(|p| p.price_cents).collect::<Vec<_>>(),
        &PRODUCTS.iter().map(|p| p.cogs_cents).collect::<Vec<_>>(),
        &PRODUCTS.iter().map(|p| p.shipping_cents).collect::<Vec<_>>(),
        &PRODUCTS.iter().map(|p| p.commission_bps).collect::<Vec<_>>(),
        &PRODUCTS.iter().map(|p| p.sample_stock * i32::try_from(cfg.seed_scale).unwrap_or(1)).collect::<Vec<_>>(),
    )
    .await?;
    let roster = seeddata::creators(seed, creators);
    let ids = store::overview::insert_creators(
        &mut tx,
        &roster.iter().map(|c| c.handle.clone()).collect::<Vec<_>>(),
        &roster.iter().map(|c| c.display_name.clone()).collect::<Vec<_>>(),
        &roster.iter().map(|c| c.followers).collect::<Vec<_>>(),
        &roster.iter().map(|c| c.avg_views).collect::<Vec<_>>(),
        &roster.iter().map(|c| c.categories.join(",")).collect::<Vec<_>>(),
    )
    .await?;
    // existing affiliates (~35%) joined before the history window
    let mut r = stream(seed, 0, "import");
    let mut b = store::sim::StageBatch::default();
    for id in &ids {
        b.push(*id, Stage::Prospect, epoch, None, "Import");
        if r.gen::<f64>() < 0.35 {
            b.push(*id, Stage::Invited, epoch + Duration::minutes(1), None, "Import");
            b.push(*id, Stage::Accepted, epoch + Duration::minutes(2), None, "Import");
        }
    }
    store::sim::apply_stage_events(&mut tx, &b).await?;
    let rules = serde_json::to_value(seeddata::rules_v1()).map_err(AppError::internal)?;
    store::rules::insert_live(&mut tx, 1, &rules, "Initial rules", admin_id, epoch).await?;

    let c1 = Audience {
        tiers: vec!["nano".into(), "micro".into()],
        stages: vec!["prospect".into()],
        categories: vec!["skincare".into(), "makeup".into()],
        ..Default::default()
    };
    let launch1 = epoch + Duration::hours(10);
    let products = store::overview::products(&mut tx, None).await?;
    let pid = |sku: &str| products.iter().find(|p| p.sku == sku).map(|p| p.id).unwrap_or(1);
    let w = store::campaigns::CampaignWrite {
        name: "Spring Skin & Makeup Seeding",
        product_id: pid("HS-30"),
        audience: &audience_json(&c1),
        template: "Hi {{first_name}}! We love your content, @{{handle}}. Want to try {{product}} on us? \
                   You'd earn {{commission}} commission on every sale.",
        daily_cap: 25,
    };
    let k1 = store::campaigns::insert(&mut tx, &w, admin_id, launch1 - Duration::hours(1)).await?;
    store::campaigns::materialize(&mut tx, k1, &c1, launch1).await?;
    store::campaigns::set_status(&mut tx, k1, "running", launch1, true).await?;
    tx.commit().await?;

    let adapter = SimShop { seed };
    let human = Human { user_id: admin_id, label: cfg.admin_display_name.clone() };
    advance(pool, &adapter, days - 21, Some(&human)).await?;

    let mut tx = pool.begin().await?;
    let c2 = Audience {
        tiers: vec!["micro".into(), "mid".into(), "macro".into()],
        stages: vec!["prospect".into()],
        ..Default::default()
    };
    let launch2 = epoch + Duration::days(i64::from(days - 21)) + Duration::hours(15);
    let w2 = store::campaigns::CampaignWrite {
        name: "Haircare Creator Push",
        product_id: pid("BRM-200"),
        audience: &audience_json(&c2),
        template:
            "Hey {{first_name}}, our {{product}} is having a moment. Free sample + {{commission}} commission if you want in?",
        daily_cap: 3,
    };
    let k2 = store::campaigns::insert(&mut tx, &w2, admin_id, launch2 - Duration::days(4)).await?;
    store::campaigns::materialize(&mut tx, k2, &c2, launch2).await?;
    store::campaigns::set_status(&mut tx, k2, "running", launch2, true).await?;
    tx.commit().await?;
    advance(pool, &adapter, 21 - UNREVIEWED_DAYS, Some(&human)).await?;
    // the last few days stay unreviewed so the triage inbox has work in it
    advance(pool, &adapter, UNREVIEWED_DAYS, None).await?;

    sqlx::query("ANALYZE creators, creator_stage_events, sample_requests, videos, orders, outbox_messages, campaigns, products")
        .execute(pool)
        .await?;
    tracing::info!(elapsed_ms = started.elapsed().as_millis() as u64, "demo data seeded");
    Ok(true)
}
