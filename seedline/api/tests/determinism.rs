//! Property: given the same seed, advance(2) == advance(1); advance(1). Uses two scratch databases.

use std::str::FromStr;

use seedline::adapter::SimShop;
use seedline::app::advance::advance;
use seedline::config::{Config, DEMO_EMAIL, DEMO_PASSWORD};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{PgPool, Row};

async fn world(url: &str, name: &str) -> PgPool {
    let admin = PgPool::connect(url).await.expect("connect");
    sqlx::query(&format!("DROP DATABASE IF EXISTS {name}")).execute(&admin).await.expect("drop");
    sqlx::query(&format!("CREATE DATABASE {name}")).execute(&admin).await.expect("create");
    let opts = PgConnectOptions::from_str(url).expect("url").database(name);
    let pool = PgPoolOptions::new().max_connections(3).connect_with(opts).await.expect("connect scratch");
    seedline::MIGRATOR.run(&pool).await.expect("migrate");
    let mut cfg = Config::for_tests(url);
    cfg.admin_email = Some(DEMO_EMAIL.into());
    cfg.admin_password = Some(DEMO_PASSWORD.into());
    seedline::app::seed::seed_world(&pool, &cfg, 60, 30).await.expect("seed");
    pool
}

async fn fingerprint(pool: &PgPool) -> Vec<String> {
    let mut out = Vec::new();
    for q in [
        "SELECT concat_ws('|', creator_id, product_id, requested_at, status, shipped_at, snap_gmv_30d_cents, snap_est_roi_bps) AS f FROM sample_requests ORDER BY id",
        "SELECT concat_ws('|', creator_id, sample_request_id, posted_at, views) AS f FROM videos ORDER BY id",
        "SELECT concat_ws('|', video_id, ordered_at, qty, gmv_cents, commission_cents, attributed) AS f FROM orders ORDER BY id",
        "SELECT concat_ws('|', id, stage, last_activity_at) AS f FROM creators ORDER BY id",
        "SELECT concat_ws('|', id, state, sent_at, resolved_at) AS f FROM outbox_messages ORDER BY id",
        "SELECT concat_ws('|', id, sample_stock) AS f FROM products ORDER BY id",
    ] {
        for row in sqlx::query(q).fetch_all(pool).await.expect("query") {
            out.push(row.get::<String, _>("f"));
        }
    }
    out
}

#[tokio::test]
async fn advance_two_equals_one_plus_one() {
    let Ok(url) = std::env::var("DATABASE_URL") else {
        eprintln!("DATABASE_URL not set; skipping");
        return;
    };
    let suffix = std::process::id();
    let (a_name, b_name) = (format!("seedline_det_a_{suffix}"), format!("seedline_det_b_{suffix}"));
    let a = world(&url, &a_name).await;
    let b = world(&url, &b_name).await;
    assert_eq!(fingerprint(&a).await, fingerprint(&b).await, "same seed must give the same seeded world");
    let seed: i64 = sqlx::query_scalar("SELECT seed FROM sim_state").fetch_one(&a).await.expect("seed");
    let shop = SimShop { seed };
    let ta = advance(&a, &shop, 2, None).await.expect("advance a");
    advance(&b, &shop, 1, None).await.expect("advance b1");
    advance(&b, &shop, 1, None).await.expect("advance b2");
    assert_eq!(ta.sim_day, 32);
    let (fa, fb) = (fingerprint(&a).await, fingerprint(&b).await);
    assert!(fa.len() > 100);
    assert_eq!(fa, fb);
    a.close().await;
    b.close().await;
    let admin = PgPool::connect(&url).await.expect("connect");
    for n in [a_name, b_name] {
        sqlx::query(&format!("DROP DATABASE IF EXISTS {n}")).execute(&admin).await.expect("drop");
    }
}
