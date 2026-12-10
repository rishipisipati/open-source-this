//! Problem templates.

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::PgExecutor;

use crate::error::AppResult;

#[derive(Debug, Clone)]
pub struct TemplateRow {
    pub id: i64,
    pub workspace_id: i64,
    pub pattern: String,
    pub params: Value,
    pub derived: String,
    pub solution_min: i32,
    pub solution_max: i32,
    pub skill_ids: Vec<i64>,
    pub problem_count: i64,
    pub updated_at: DateTime<Utc>,
}

/// All templates with their problem counts (one grouped query).
pub async fn all(db: impl PgExecutor<'_>) -> AppResult<Vec<TemplateRow>> {
    Ok(sqlx::query_as!(
        TemplateRow,
        r#"SELECT t.id, t.workspace_id, t.pattern, t.params, t.derived, t.solution_min, t.solution_max, t.skill_ids,
                  count(p.id) AS "problem_count!", t.updated_at
           FROM templates t LEFT JOIN problems p ON p.template_id = t.id
           GROUP BY t.id ORDER BY t.workspace_id, t.id"#
    )
    .fetch_all(db)
    .await?)
}

pub async fn one(db: impl PgExecutor<'_>, id: i64) -> AppResult<Option<TemplateRow>> {
    Ok(sqlx::query_as!(
        TemplateRow,
        r#"SELECT t.id, t.workspace_id, t.pattern, t.params, t.derived, t.solution_min, t.solution_max, t.skill_ids,
                  (SELECT count(*) FROM problems p WHERE p.template_id = t.id) AS "problem_count!", t.updated_at
           FROM templates t WHERE t.id = $1"#,
        id
    )
    .fetch_optional(db)
    .await?)
}

/// Templates of one workspace (problem selection).
pub async fn of_workspace(db: impl PgExecutor<'_>, ws: i64) -> AppResult<Vec<TemplateRow>> {
    Ok(sqlx::query_as!(
        TemplateRow,
        r#"SELECT id, workspace_id, pattern, params, derived, solution_min, solution_max, skill_ids,
                  0::int8 AS "problem_count!", updated_at
           FROM templates WHERE workspace_id = $1 ORDER BY id"#,
        ws
    )
    .fetch_all(db)
    .await?)
}

pub struct TemplateWrite<'a> {
    pub workspace_id: i64,
    pub pattern: &'a str,
    pub params: &'a Value,
    pub derived: &'a str,
    pub solution_min: i32,
    pub solution_max: i32,
    pub skill_ids: &'a [i64],
}

pub async fn insert(db: impl PgExecutor<'_>, t: &TemplateWrite<'_>, created_by: i64) -> AppResult<i64> {
    Ok(sqlx::query_scalar!(
        "INSERT INTO templates (workspace_id, pattern, params, derived, solution_min, solution_max, skill_ids, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING id",
        t.workspace_id,
        t.pattern,
        t.params,
        t.derived,
        t.solution_min,
        t.solution_max,
        t.skill_ids,
        created_by
    )
    .fetch_one(db)
    .await?)
}

/// Returns false when the template does not exist.
pub async fn update(db: impl PgExecutor<'_>, id: i64, t: &TemplateWrite<'_>) -> AppResult<bool> {
    let r = sqlx::query!(
        "UPDATE templates SET workspace_id = $2, pattern = $3, params = $4, derived = $5, solution_min = $6,
             solution_max = $7, skill_ids = $8, updated_at = now()
         WHERE id = $1",
        id,
        t.workspace_id,
        t.pattern,
        t.params,
        t.derived,
        t.solution_min,
        t.solution_max,
        t.skill_ids
    )
    .execute(db)
    .await?;
    Ok(r.rows_affected() == 1)
}

pub async fn delete(db: impl PgExecutor<'_>, id: i64) -> AppResult<bool> {
    let r = sqlx::query!("DELETE FROM templates WHERE id = $1", id).execute(db).await?;
    Ok(r.rows_affected() == 1)
}
