//! Personas ("vessels"), owned by a user. Voice visibility (preset or same owner) is checked by
//! `voices::visible` before every insert/update.

use chrono::{DateTime, Utc};
use sqlx::PgExecutor;

use crate::error::AppResult;

/// Max personas per user (409 limit-reached).
pub const MAX_PER_USER: i64 = 100;

#[derive(Debug, Clone)]
pub struct PersonaRow {
    pub id: i64,
    pub name: String,
    pub tagline: String,
    pub greeting: String,
    pub system_prompt: String,
    pub model: String,
    pub temperature: f64,
    pub expressiveness: f64,
    pub voice_id: i64,
    pub voice_name: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Validated values for an insert.
pub struct NewPersona<'a> {
    pub name: &'a str,
    pub tagline: &'a str,
    pub greeting: &'a str,
    pub system_prompt: &'a str,
    pub model: &'a str,
    pub temperature: f64,
    pub expressiveness: f64,
    pub voice_id: i64,
}

/// Validated values for a patch (None = unchanged).
#[derive(Default)]
pub struct PersonaChanges<'a> {
    pub name: Option<&'a str>,
    pub tagline: Option<&'a str>,
    pub greeting: Option<&'a str>,
    pub system_prompt: Option<&'a str>,
    pub model: Option<&'a str>,
    pub temperature: Option<f64>,
    pub expressiveness: Option<f64>,
    pub voice_id: Option<i64>,
}

pub async fn list(db: impl PgExecutor<'_>, owner: i64) -> AppResult<Vec<PersonaRow>> {
    Ok(sqlx::query_as!(
        PersonaRow,
        "SELECT p.id, p.name, p.tagline, p.greeting, p.system_prompt, p.model, p.temperature,
                p.expressiveness, p.voice_id, v.name AS voice_name, p.created_at, p.updated_at
         FROM personas p JOIN voices v ON v.id = p.voice_id
         WHERE p.owner_id = $1
         ORDER BY lower(p.name), p.id
         LIMIT 100",
        owner
    )
    .fetch_all(db)
    .await?)
}

pub async fn get(db: impl PgExecutor<'_>, owner: i64, id: i64) -> AppResult<Option<PersonaRow>> {
    Ok(sqlx::query_as!(
        PersonaRow,
        "SELECT p.id, p.name, p.tagline, p.greeting, p.system_prompt, p.model, p.temperature,
                p.expressiveness, p.voice_id, v.name AS voice_name, p.created_at, p.updated_at
         FROM personas p JOIN voices v ON v.id = p.voice_id
         WHERE p.owner_id = $1 AND p.id = $2",
        owner,
        id
    )
    .fetch_optional(db)
    .await?)
}

pub async fn count(db: impl PgExecutor<'_>, owner: i64) -> AppResult<i64> {
    Ok(sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM personas WHERE owner_id = $1"#, owner)
        .fetch_one(db)
        .await?)
}

pub async fn insert(db: impl PgExecutor<'_>, owner: i64, p: &NewPersona<'_>) -> AppResult<i64> {
    Ok(sqlx::query_scalar!(
        "INSERT INTO personas (owner_id, name, tagline, greeting, system_prompt, model, temperature, expressiveness, voice_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING id",
        owner,
        p.name,
        p.tagline,
        p.greeting,
        p.system_prompt,
        p.model,
        p.temperature,
        p.expressiveness,
        p.voice_id
    )
    .fetch_one(db)
    .await?)
}

pub async fn update(db: impl PgExecutor<'_>, owner: i64, id: i64, c: &PersonaChanges<'_>) -> AppResult<bool> {
    let r = sqlx::query!(
        "UPDATE personas SET
            name = COALESCE($3, name),
            tagline = COALESCE($4, tagline),
            greeting = COALESCE($5, greeting),
            system_prompt = COALESCE($6, system_prompt),
            model = COALESCE($7, model),
            temperature = COALESCE($8, temperature),
            expressiveness = COALESCE($9, expressiveness),
            voice_id = COALESCE($10, voice_id),
            updated_at = now()
         WHERE id = $1 AND owner_id = $2",
        id,
        owner,
        c.name,
        c.tagline,
        c.greeting,
        c.system_prompt,
        c.model,
        c.temperature,
        c.expressiveness,
        c.voice_id
    )
    .execute(db)
    .await?;
    Ok(r.rows_affected() == 1)
}

pub async fn delete(db: impl PgExecutor<'_>, owner: i64, id: i64) -> AppResult<bool> {
    let r = sqlx::query!("DELETE FROM personas WHERE id = $1 AND owner_id = $2", id, owner)
        .execute(db)
        .await?;
    Ok(r.rows_affected() == 1)
}

/// Seed: insert many personas in one round trip; voices are referenced by preset name.
#[allow(clippy::too_many_arguments)]
pub async fn insert_many_with_preset_voices(
    db: impl PgExecutor<'_>,
    owner: i64,
    names: &[String],
    taglines: &[String],
    greetings: &[String],
    prompts: &[String],
    models: &[String],
    temperatures: &[f64],
    expressiveness: &[f64],
    voice_names: &[String],
) -> AppResult<u64> {
    let r = sqlx::query!(
        "INSERT INTO personas (owner_id, name, tagline, greeting, system_prompt, model, temperature, expressiveness, voice_id)
         SELECT $1, s.name, s.tagline, s.greeting, s.prompt, s.model, s.temperature, s.expressiveness, v.id
         FROM UNNEST($2::text[], $3::text[], $4::text[], $5::text[], $6::text[], $7::float8[], $8::float8[], $9::text[])
              AS s(name, tagline, greeting, prompt, model, temperature, expressiveness, voice_name)
         JOIN voices v ON v.owner_id IS NULL AND lower(v.name) = lower(s.voice_name)
         ON CONFLICT DO NOTHING",
        owner,
        names,
        taglines,
        greetings,
        prompts,
        models,
        temperatures,
        expressiveness,
        voice_names
    )
    .execute(db)
    .await?;
    Ok(r.rows_affected())
}
