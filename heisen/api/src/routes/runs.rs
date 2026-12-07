//! CI runs: list, run drawer, and JUnit ingest (bearer token).

use axum::body::Bytes;
use axum::extract::{FromRequest, RawQuery, Request, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::Json;
use chrono::{DateTime, Utc};
use serde::Serialize;

use super::{next_offset, project_id};
use crate::auth::authenticate_ingest;
use crate::error::{ApiError, ApiResult};
use crate::extract::{bounded, query_pairs, ApiPath};
use crate::ingest::{self, RunMeta};
use crate::junit::{self, JunitError};
use crate::state::AppState;

#[derive(Serialize)]
pub struct Run {
    id: i64,
    ci_run_id: String,
    sha: String,
    branch: String,
    status: String,
    attempts: i16,
    tests: i32,
    failures: i32,
    retries: i32,
    duration_ms: i64,
    started_at: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct RunList {
    total: i64,
    next_offset: Option<i64>,
    items: Vec<Run>,
}

/// `GET /api/v1/projects/{p}/runs?branch=&offset=&limit=`
pub async fn list(
    State(state): State<AppState>,
    ApiPath(slug): ApiPath<String>,
    RawQuery(raw): RawQuery,
) -> ApiResult<Json<RunList>> {
    let params = query_pairs(raw.as_deref());
    let get = |k: &str| {
        params
            .iter()
            .find(|(key, _)| key == k)
            .map(|(_, v)| v.as_str())
    };
    let branch = get("branch").filter(|b| !b.is_empty()).map(str::to_string);
    if branch.as_ref().is_some_and(|b| b.len() > 255) {
        return Err(ApiError::bad_request(
            "branch must be at most 255 characters.",
        ));
    }
    let offset = bounded("offset", get("offset"), 0, 0, i64::from(i32::MAX))?;
    let limit = bounded("limit", get("limit"), 100, 1, 200)?;
    let project = project_id(&state.pool, &slug).await?;
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM runs WHERE project_id = $1 AND ($2::text IS NULL OR branch = $2)"#,
        project,
        branch
    )
    .fetch_one(&state.pool)
    .await?;
    let items = sqlx::query_as!(
        Run,
        r#"SELECT id, ci_run_id, sha, branch, status, attempts, tests, failures, retries, duration_ms, started_at
           FROM runs WHERE project_id = $1 AND ($2::text IS NULL OR branch = $2)
           ORDER BY started_at DESC, id DESC LIMIT $3 OFFSET $4"#,
        project,
        branch,
        limit,
        offset
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(RunList {
        total,
        next_offset: next_offset(offset, items.len(), total),
        items,
    }))
}

#[derive(Serialize)]
pub struct FailedTest {
    test_id: i64,
    suite: String,
    name: String,
    retry_passed: bool,
    quarantined: bool,
    message: Option<String>,
}

#[derive(Serialize)]
pub struct RunAttempt {
    attempt: i16,
    received_at: DateTime<Utc>,
    tests: i32,
    failures: i32,
    skipped: i32,
    duration_ms: i64,
    failed_tests: Vec<FailedTest>,
}

#[derive(Serialize)]
pub struct RunDetail {
    #[serde(flatten)]
    run: Run,
    attempt_details: Vec<RunAttempt>,
}

/// `GET /api/v1/projects/{p}/runs/{runId}`
pub async fn detail(
    State(state): State<AppState>,
    ApiPath((slug, run_id)): ApiPath<(String, i64)>,
) -> ApiResult<Json<RunDetail>> {
    let project = project_id(&state.pool, &slug).await?;
    let run = sqlx::query_as!(
        Run,
        r#"SELECT id, ci_run_id, sha, branch, status, attempts, tests, failures, retries, duration_ms, started_at
           FROM runs WHERE id = $1 AND project_id = $2"#,
        run_id,
        project
    )
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| ApiError::not_found(format!("No run {run_id} in this project.")))?;
    let attempts = sqlx::query!(
        "SELECT attempt, received_at, tests, failures, skipped, duration_ms FROM run_attempts WHERE run_id = $1 ORDER BY attempt",
        run_id
    )
    .fetch_all(&state.pool)
    .await?;
    let failed = sqlx::query!(
        r#"SELECT r.attempt, r.test_case_id, tc.suite, tc.name, r.quarantined, fm.normalized AS "message?",
                  EXISTS (SELECT 1 FROM results r2 WHERE r2.test_case_id = r.test_case_id AND r2.run_id = r.run_id
                          AND r2.attempt > r.attempt AND r2.outcome = 0) AS "retry_passed!"
           FROM results r
           JOIN test_cases tc ON tc.id = r.test_case_id
           LEFT JOIN failure_messages fm ON fm.id = r.failure_message_id
           WHERE r.run_id = $1 AND r.outcome = 1
           ORDER BY r.attempt, 7 DESC, tc.suite, tc.name"#,
        run_id
    )
    .fetch_all(&state.pool)
    .await?;
    let attempt_details = attempts
        .into_iter()
        .map(|a| RunAttempt {
            failed_tests: failed
                .iter()
                .filter(|f| f.attempt == a.attempt)
                .map(|f| FailedTest {
                    test_id: f.test_case_id,
                    suite: f.suite.clone(),
                    name: f.name.clone(),
                    retry_passed: f.retry_passed,
                    quarantined: f.quarantined,
                    message: f.message.clone(),
                })
                .collect(),
            attempt: a.attempt,
            received_at: a.received_at,
            tests: a.tests,
            failures: a.failures,
            skipped: a.skipped,
            duration_ms: a.duration_ms,
        })
        .collect();
    Ok(Json(RunDetail {
        run,
        attempt_details,
    }))
}

fn header_str<'a>(headers: &'a HeaderMap, name: &str) -> ApiResult<Option<&'a str>> {
    match headers.get(name) {
        None => Ok(None),
        Some(v) => v
            .to_str()
            .map(|s| Some(s.trim()))
            .map_err(|_| ApiError::bad_request(format!("Header {name} must be visible ASCII."))),
    }
}

fn required<'a>(headers: &'a HeaderMap, name: &str) -> ApiResult<&'a str> {
    header_str(headers, name)?
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ApiError::bad_request(format!("Header {name} is required.")))
}

/// Validate the X-Heisen-* headers.
pub fn run_meta(headers: &HeaderMap) -> ApiResult<RunMeta> {
    let sha = required(headers, "x-heisen-sha")?;
    if !(7..=40).contains(&sha.len())
        || !sha
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(ApiError::bad_request(
            "Header X-Heisen-Sha must be 7-40 lowercase hex characters.",
        ));
    }
    let branch = required(headers, "x-heisen-branch")?;
    if branch.len() > 255 {
        return Err(ApiError::bad_request(
            "Header X-Heisen-Branch must be at most 255 characters.",
        ));
    }
    let ci_run_id = required(headers, "x-heisen-run-id")?;
    if ci_run_id.len() > 128 {
        return Err(ApiError::bad_request(
            "Header X-Heisen-Run-Id must be at most 128 characters.",
        ));
    }
    let attempt = match header_str(headers, "x-heisen-attempt")? {
        None | Some("") => 1,
        Some(a) => a
            .parse::<i16>()
            .ok()
            .filter(|a| (1..=100).contains(a))
            .ok_or_else(|| {
                ApiError::bad_request("Header X-Heisen-Attempt must be an integer 1-100.")
            })?,
    };
    let duration_ms = match header_str(headers, "x-heisen-duration-ms")? {
        None | Some("") => None,
        Some(d) => Some(d.parse::<i64>().ok().filter(|d| *d >= 0).ok_or_else(|| {
            ApiError::bad_request("Header X-Heisen-Duration-Ms must be a non-negative integer.")
        })?),
    };
    Ok(RunMeta {
        sha: sha.to_string(),
        branch: branch.to_string(),
        ci_run_id: ci_run_id.to_string(),
        attempt,
        duration_ms,
    })
}

#[derive(Serialize)]
pub struct IngestResult {
    run_id: i64,
    attempt: i16,
    tests: i32,
    failures: i32,
    skipped: i32,
    new_tests: i32,
    stats_computed_at: DateTime<Utc>,
}

/// `POST /api/v1/projects/{p}/runs`: raw JUnit XML body (<= 10 MB), bearer ingest token.
pub async fn ingest(
    State(state): State<AppState>,
    ApiPath(slug): ApiPath<String>,
    req: Request,
) -> ApiResult<(StatusCode, Json<IngestResult>)> {
    // Authenticate before buffering up to 10 MB of body.
    let headers = req.headers().clone();
    let token = authenticate_ingest(&state.pool, &headers, &slug).await?;
    let body = Bytes::from_request(req, &state).await.map_err(|e| {
        if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
            ApiError::TooLarge("JUnit body exceeds 10 MB. Split the report per job.".to_string())
        } else {
            ApiError::bad_request(e.body_text())
        }
    })?;
    let media = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .map(|v| v.trim().to_ascii_lowercase());
    if !matches!(media.as_deref(), Some("application/xml" | "text/xml")) {
        return Err(ApiError::UnsupportedMediaType(
            "Send JUnit XML with Content-Type application/xml.".to_string(),
        ));
    }
    let meta = run_meta(&headers)?;
    let report = tokio::task::spawn_blocking(move || junit::parse(&body))
        .await
        .map_err(|e| ApiError::Internal(e.to_string()))?
        .map_err(|e| match e {
            JunitError::Malformed(m) => ApiError::bad_request(m),
            JunitError::Empty => ApiError::invalid("body", "contains no <testcase> elements"),
        })?;
    let s = ingest::ingest(&state.pool, token.project_id, &meta, report).await?;
    Ok((
        StatusCode::CREATED,
        Json(IngestResult {
            run_id: s.run_id,
            attempt: s.attempt,
            tests: s.tests,
            failures: s.failures,
            skipped: s.skipped,
            new_tests: s.new_tests,
            stats_computed_at: s.stats_computed_at,
        }),
    ))
}
