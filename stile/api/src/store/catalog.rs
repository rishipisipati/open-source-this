//! Reference data (workspaces, skills with BKT parameters) and the mastery cache.

use chrono::{DateTime, Utc};
use sqlx::PgExecutor;

use crate::domain::bkt::Params;
use crate::error::AppResult;

#[derive(Debug, Clone)]
pub struct SkillRow {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub p_l0: f64,
    pub p_t: f64,
    pub p_g: f64,
    pub p_s: f64,
    pub default_p_l0: f64,
    pub default_p_t: f64,
    pub default_p_g: f64,
    pub default_p_s: f64,
    pub updated_at: DateTime<Utc>,
}

impl SkillRow {
    pub fn params(&self) -> Params {
        Params { p_l0: self.p_l0, p_t: self.p_t, p_g: self.p_g, p_s: self.p_s }
    }
    pub fn defaults(&self) -> Params {
        Params { p_l0: self.default_p_l0, p_t: self.default_p_t, p_g: self.default_p_g, p_s: self.default_p_s }
    }
}

/// All 8 skills ordered by id.
pub async fn skills(db: impl PgExecutor<'_>) -> AppResult<Vec<SkillRow>> {
    Ok(sqlx::query_as!(
        SkillRow,
        "SELECT id, code, name, p_l0, p_t, p_g, p_s, default_p_l0, default_p_t, default_p_g, default_p_s, updated_at
         FROM skills ORDER BY id"
    )
    .fetch_all(db)
    .await?)
}

/// Lock one skill row exclusively (parameter save waits for in-flight steps holding FOR SHARE).
pub async fn skill_for_update(db: impl PgExecutor<'_>, id: i64) -> AppResult<Option<SkillRow>> {
    Ok(sqlx::query_as!(
        SkillRow,
        "SELECT id, code, name, p_l0, p_t, p_g, p_s, default_p_l0, default_p_t, default_p_g, default_p_s, updated_at
         FROM skills WHERE id = $1 FOR UPDATE",
        id
    )
    .fetch_optional(db)
    .await?)
}

/// Parameters of the observed skill, shared-locked for the step transaction.
pub async fn params_for_share(db: impl PgExecutor<'_>, id: i64) -> AppResult<Option<Params>> {
    let row = sqlx::query!("SELECT p_l0, p_t, p_g, p_s FROM skills WHERE id = $1 FOR SHARE", id)
        .fetch_optional(db)
        .await?;
    Ok(row.map(|r| Params { p_l0: r.p_l0, p_t: r.p_t, p_g: r.p_g, p_s: r.p_s }))
}

pub async fn update_params(db: impl PgExecutor<'_>, id: i64, p: &Params) -> AppResult<DateTime<Utc>> {
    Ok(sqlx::query_scalar!(
        "UPDATE skills SET p_l0 = $2, p_t = $3, p_g = $4, p_s = $5, updated_at = now() WHERE id = $1 RETURNING updated_at",
        id,
        p.p_l0,
        p.p_t,
        p.p_g,
        p.p_s
    )
    .fetch_one(db)
    .await?)
}

#[derive(Debug, Clone)]
pub struct WorkspaceRow {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub position: i32,
}

pub async fn workspaces(db: impl PgExecutor<'_>) -> AppResult<Vec<WorkspaceRow>> {
    Ok(sqlx::query_as!(WorkspaceRow, "SELECT id, code, name, position FROM workspaces ORDER BY position")
        .fetch_all(db)
        .await?)
}

/// (workspace_id, skill_id) in rail order.
pub async fn workspace_skills(db: impl PgExecutor<'_>) -> AppResult<Vec<(i64, i64)>> {
    let rows = sqlx::query!("SELECT workspace_id, skill_id FROM workspace_skills ORDER BY workspace_id, position")
        .fetch_all(db)
        .await?;
    Ok(rows.into_iter().map(|r| (r.workspace_id, r.skill_id)).collect())
}

#[derive(Debug, Clone, Copy)]
pub struct MasteryRow {
    pub skill_id: i64,
    pub p_l: f64,
    pub n_obs: i32,
}

pub async fn mastery_of(db: impl PgExecutor<'_>, user_id: i64) -> AppResult<Vec<MasteryRow>> {
    Ok(sqlx::query_as!(MasteryRow, "SELECT skill_id, p_l, n_obs FROM mastery WHERE user_id = $1", user_id)
        .fetch_all(db)
        .await?)
}

pub async fn mastery_one(db: impl PgExecutor<'_>, user_id: i64, skill_id: i64) -> AppResult<Option<MasteryRow>> {
    Ok(sqlx::query_as!(
        MasteryRow,
        "SELECT skill_id, p_l, n_obs FROM mastery WHERE user_id = $1 AND skill_id = $2",
        user_id,
        skill_id
    )
    .fetch_optional(db)
    .await?)
}

/// Record one more observation for (user, skill) with the new P(L).
pub async fn record_observation(
    db: impl PgExecutor<'_>,
    user_id: i64,
    skill_id: i64,
    p_l: f64,
    at: DateTime<Utc>,
) -> AppResult<()> {
    sqlx::query!(
        "INSERT INTO mastery (user_id, skill_id, p_l, n_obs, updated_at) VALUES ($1, $2, $3, 1, $4)
         ON CONFLICT (user_id, skill_id) DO UPDATE SET p_l = EXCLUDED.p_l, n_obs = mastery.n_obs + 1,
             updated_at = EXCLUDED.updated_at",
        user_id,
        skill_id,
        p_l,
        at
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Overwrite many mastery rows in one statement (parameter replay, seed).
pub async fn upsert_many(
    db: impl PgExecutor<'_>,
    user_ids: &[i64],
    skill_ids: &[i64],
    p_ls: &[f64],
    n_obs: &[i32],
) -> AppResult<()> {
    sqlx::query!(
        "INSERT INTO mastery (user_id, skill_id, p_l, n_obs)
         SELECT * FROM UNNEST($1::int8[], $2::int8[], $3::float8[], $4::int4[])
         ON CONFLICT (user_id, skill_id) DO UPDATE SET p_l = EXCLUDED.p_l, n_obs = EXCLUDED.n_obs, updated_at = now()",
        user_ids,
        skill_ids,
        p_ls,
        n_obs
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Every logged observation of one skill, grouped by user in log order (replay).
pub async fn observations_of_skill(db: impl PgExecutor<'_>, skill_id: i64) -> AppResult<Vec<(i64, bool)>> {
    let rows = sqlx::query!(
        r#"SELECT user_id, obs_correct AS "correct!" FROM step_events
           WHERE obs_skill_id = $1 ORDER BY user_id, id"#,
        skill_id
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.user_id, r.correct)).collect())
}

#[derive(Debug, Clone)]
pub struct TraceRow {
    pub id: i64,
    pub kind: String,
    pub display: Option<String>,
    pub hint_level: Option<i16>,
    pub correct: bool,
    pub created_at: DateTime<Utc>,
}

/// One student's observations of one skill in log order (explain trace).
pub async fn trace(db: impl PgExecutor<'_>, user_id: i64, skill_id: i64) -> AppResult<Vec<TraceRow>> {
    Ok(sqlx::query_as!(
        TraceRow,
        r#"SELECT id, kind, display, hint_level, obs_correct AS "correct!", created_at FROM step_events
           WHERE obs_skill_id = $1 AND user_id = $2 ORDER BY id"#,
        skill_id,
        user_id
    )
    .fetch_all(db)
    .await?)
}
