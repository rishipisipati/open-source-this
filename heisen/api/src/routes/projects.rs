//! Project meta and ingest tokens.

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, Utc};
use serde::Serialize;

use super::project_id;
use crate::auth::{new_ingest_token, token_prefix, CurrentUser};
use crate::error::{ApiError, ApiResult};
use crate::extract::ApiPath;
use crate::state::AppState;
use crate::util::sha256;

#[derive(Serialize)]
pub struct IngestToken {
    id: i64,
    prefix: String,
    created_at: DateTime<Utc>,
    last_used_at: Option<DateTime<Utc>>,
}

#[derive(Serialize)]
pub struct Project {
    id: i32,
    slug: String,
    name: String,
    created_at: DateTime<Utc>,
    runs_count: i64,
    tests_count: i64,
    last_run_at: Option<DateTime<Utc>>,
    stats_computed_at: Option<DateTime<Utc>>,
    ingest_tokens: Vec<IngestToken>,
}

/// `GET /api/v1/projects/{p}`
pub async fn get_project(
    State(state): State<AppState>,
    ApiPath(slug): ApiPath<String>,
) -> ApiResult<Json<Project>> {
    let p = sqlx::query!(
        r#"SELECT p.id, p.slug, p.name, p.created_at, p.stats_computed_at,
                  (SELECT count(*) FROM runs r WHERE r.project_id = p.id) AS "runs_count!",
                  (SELECT count(*) FROM test_cases t WHERE t.project_id = p.id) AS "tests_count!",
                  (SELECT max(r.started_at) FROM runs r WHERE r.project_id = p.id) AS last_run_at
           FROM projects p WHERE p.slug = $1"#,
        slug
    )
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| ApiError::not_found(format!("No project with slug \"{slug}\".")))?;
    let ingest_tokens = sqlx::query_as!(
        IngestToken,
        r#"SELECT id, prefix, created_at, last_used_at FROM ingest_tokens
           WHERE project_id = $1 AND revoked_at IS NULL ORDER BY id"#,
        p.id
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(Project {
        id: p.id,
        slug: p.slug,
        name: p.name,
        created_at: p.created_at,
        runs_count: p.runs_count,
        tests_count: p.tests_count,
        last_run_at: p.last_run_at,
        stats_computed_at: p.stats_computed_at,
        ingest_tokens,
    }))
}

#[derive(Serialize)]
pub struct CreatedIngestToken {
    id: i64,
    prefix: String,
    token: String,
    created_at: DateTime<Utc>,
}

/// `POST /api/v1/projects/{p}/ingest-tokens`: the plaintext is returned exactly once.
pub async fn create_ingest_token(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(slug): ApiPath<String>,
) -> ApiResult<(StatusCode, Json<CreatedIngestToken>)> {
    let project = project_id(&state.pool, &slug).await?;
    let token = new_ingest_token();
    let prefix = token_prefix(&token);
    let row = sqlx::query!(
        r#"INSERT INTO ingest_tokens (project_id, token_hash, prefix, created_by)
           VALUES ($1, $2, $3, $4) RETURNING id, created_at"#,
        project,
        sha256(token.as_bytes()),
        prefix,
        user.id
    )
    .fetch_one(&state.pool)
    .await?;
    tracing::info!(
        project_id = project,
        token_id = row.id,
        "ingest token created"
    );
    Ok((
        StatusCode::CREATED,
        Json(CreatedIngestToken {
            id: row.id,
            prefix,
            token,
            created_at: row.created_at,
        }),
    ))
}
