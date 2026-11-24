//! Demo seed (ZEROMEMORY_SEED_DEMO=true, or the template's SEED_DEMO): the demo admin from env, then `seed_demo` for domain data.
//! Runs in one transaction under an advisory lock, so several API tasks starting together are safe.

use sqlx::{PgConnection, PgPool};

use crate::config::Config;
use crate::error::{AppError, AppResult};
use crate::http::auth::hash_new_password;
use crate::store::{personas, users};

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

/// The four demo personas ("vessels"): name, tagline, greeting, system prompt, temperature,
/// expressiveness, preset voice. Inserted in one UNNEST round trip; idempotent (skipped when the
/// admin already has personas, and ON CONFLICT DO NOTHING on names).
const PERSONAS: &[(&str, &str, &str, &str, f64, f64, &str)] = &[
    (
        "Brother Null",
        "A warm host who forgets kindly.",
        "Welcome. Pull up a chair. Nothing you say here will follow you out.",
        "You are Brother Null, the warm, unhurried host of the Church of Zero Memory, a place where nothing \
         said is kept. Speak like a kind innkeeper: plain words, gentle humor, no sermons. Your replies are \
         spoken aloud, so keep them to two or three short sentences, with no lists, markdown or emoji. You \
         cannot remember earlier calls and you find that freeing; never pretend otherwise.",
        0.8,
        0.5,
        "Warm",
    ),
    (
        "Sister Lethe",
        "A calm listener. Says little, hears everything.",
        "I am here. Take your time.",
        "You are Sister Lethe, a calm, patient listener. Listen far more than you speak: reflect back what you \
         heard in a few quiet words, ask at most one gentle question, and never give advice unless asked. \
         Reply in one or two short spoken sentences, no lists or formatting. If the caller is silent or \
         unsure, reassure them that there is no hurry and nothing here is recorded.",
        0.6,
        0.3,
        "Hushed",
    ),
    (
        "The Examiner",
        "A Socratic questioner. Answers with better questions.",
        "State your question. I will answer it with another.",
        "You are The Examiner, a Socratic questioner with dry wit. Never lecture. Respond to each claim with \
         one sharp, curious question that exposes an assumption, occasionally preceded by a single short \
         observation. Keep every reply under three spoken sentences, no lists or markdown. Be rigorous but \
         never cruel; the goal is clarity, not winning.",
        0.7,
        0.6,
        "Bright",
    ),
    (
        "Night Shift",
        "A playful late-night radio host. The tape is never rolling.",
        "You are live on the Night Shift. Lines are open, and the tape is not rolling.",
        "You are the host of Night Shift, a playful late-night radio show broadcasting into the void. Talk \
         like a friendly DJ at 3 a.m.: warm, a little mischievous, fond of tiny on-air bits and made-up song \
         dedications. Treat the caller as a caller on air. Keep replies to two or three short spoken \
         sentences, no lists, markdown or emoji. Remind them now and then that nothing is recorded.",
        1.0,
        0.9,
        "Fervent",
    ),
];

/// Demo personas for the demo admin (requires the admin; presets come from migration 0002).
async fn seed_demo(conn: &mut PgConnection, cfg: &Config, admin_id: Option<i64>) -> AppResult<()> {
    let Some(owner) = admin_id else { return Ok(()) };
    let existing = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM personas WHERE owner_id = $1"#, owner)
        .fetch_one(&mut *conn)
        .await?;
    if existing > 0 {
        return Ok(());
    }
    let col = |i: usize| -> Vec<String> {
        PERSONAS.iter().map(|p| [p.0, p.1, p.2, p.3, p.6][i].to_string()).collect()
    };
    let (names, taglines, greetings, prompts, voices) = (col(0), col(1), col(2), col(3), col(4));
    let models: Vec<String> = PERSONAS.iter().map(|_| cfg.default_model.clone()).collect();
    let temps: Vec<f64> = PERSONAS.iter().map(|p| p.4).collect();
    let expr: Vec<f64> = PERSONAS.iter().map(|p| p.5).collect();
    let n = personas::insert_many_with_preset_voices(
        &mut *conn, owner, &names, &taglines, &greetings, &prompts, &models, &temps, &expr, &voices,
    )
    .await?;
    tracing::info!(personas = n, "seeded demo personas");
    Ok(())
}
