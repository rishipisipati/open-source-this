//! Quarantines: tabs, create, extend, release, and the CI list.

use std::collections::BTreeSet;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgExecutor;

use super::{project_id, UserRef};
use crate::auth::{authenticate_ingest, authenticate_session, bearer, CurrentUser};
use crate::error::{ApiError, ApiResult, FieldError};
use crate::extract::{ApiJson, ApiPath, ApiQuery};
use crate::state::AppState;
use crate::util::quarantine_state;

const MAX_IDS: usize = 500;
const MAX_DAYS: i64 = 90;

#[derive(Serialize, Debug)]
pub struct TestRef {
    id: i64,
    suite: String,
    name: String,
}

#[derive(Serialize, Debug)]
pub struct QuarantineItem {
    id: i64,
    test: TestRef,
    owner: Option<String>,
    reason: String,
    source: String,
    state: &'static str,
    created_by: Option<UserRef>,
    created_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
}

/// Which open quarantines to load.
pub enum QuarantineFilter {
    Active,
    Expiring,
    Expired,
    OpenForTest(i64),
    Ids(Vec<i64>),
}

/// Open (unreleased) quarantines of a project. Unowned first, then soonest expiry.
pub async fn load_quarantines<'e>(
    db: impl PgExecutor<'e>,
    project: i32,
    filter: &QuarantineFilter,
) -> Result<Vec<QuarantineItem>, sqlx::Error> {
    let (state, test, ids): (Option<&str>, Option<i64>, Option<&[i64]>) = match filter {
        QuarantineFilter::Active => (Some("active"), None, None),
        QuarantineFilter::Expiring => (Some("expiring"), None, None),
        QuarantineFilter::Expired => (Some("expired"), None, None),
        QuarantineFilter::OpenForTest(t) => (None, Some(*t), None),
        QuarantineFilter::Ids(ids) => (None, None, Some(ids.as_slice())),
    };
    let rows = sqlx::query!(
        r#"SELECT q.id, q.test_case_id, tc.suite, tc.name, q.owner, q.reason, q.source,
                  q.created_by, u.display_name AS "created_by_name?", q.created_at, q.expires_at, now() AS "now!"
           FROM quarantines q
           JOIN test_cases tc ON tc.id = q.test_case_id
           LEFT JOIN users u ON u.id = q.created_by
           WHERE q.project_id = $1 AND q.released_at IS NULL
             AND ($2::text IS NULL
                  OR ($2 = 'active' AND q.expires_at > now())
                  OR ($2 = 'expiring' AND q.expires_at > now() AND q.expires_at <= now() + interval '3 days')
                  OR ($2 = 'expired' AND q.expires_at <= now()))
             AND ($3::bigint IS NULL OR q.test_case_id = $3)
             AND ($4::bigint[] IS NULL OR q.id = ANY($4))
           ORDER BY (q.owner IS NULL) DESC, q.expires_at, q.id"#,
        project,
        state,
        test,
        ids
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| QuarantineItem {
            id: r.id,
            test: TestRef {
                id: r.test_case_id,
                suite: r.suite,
                name: r.name,
            },
            owner: r.owner,
            reason: r.reason,
            source: r.source,
            state: quarantine_state(r.expires_at, r.now),
            created_by: UserRef::from_parts(r.created_by, r.created_by_name),
            created_at: r.created_at,
            expires_at: r.expires_at,
        })
        .collect())
}

#[derive(Deserialize)]
pub struct ListQuery {
    state: Option<String>,
}

#[derive(Serialize)]
pub struct Counts {
    active: i64,
    expiring: i64,
    expired: i64,
}

#[derive(Serialize)]
pub struct QuarantineList {
    counts: Counts,
    items: Vec<QuarantineItem>,
}

/// `GET /api/v1/projects/{p}/quarantines?state=`
pub async fn list(
    State(state): State<AppState>,
    ApiPath(slug): ApiPath<String>,
    ApiQuery(q): ApiQuery<ListQuery>,
) -> ApiResult<Json<QuarantineList>> {
    let filter = match q.state.as_deref() {
        None | Some("" | "active") => QuarantineFilter::Active,
        Some("expiring") => QuarantineFilter::Expiring,
        Some("expired") => QuarantineFilter::Expired,
        Some(_) => {
            return Err(ApiError::bad_request(
                "state must be active, expiring or expired.",
            ))
        }
    };
    let project = project_id(&state.pool, &slug).await?;
    let c = sqlx::query!(
        r#"SELECT count(*) FILTER (WHERE expires_at > now()) AS "active!",
                  count(*) FILTER (WHERE expires_at > now() AND expires_at <= now() + interval '3 days') AS "expiring!",
                  count(*) FILTER (WHERE expires_at <= now()) AS "expired!"
           FROM quarantines WHERE project_id = $1 AND released_at IS NULL"#,
        project
    )
    .fetch_one(&state.pool)
    .await?;
    let items = load_quarantines(&state.pool, project, &filter).await?;
    Ok(Json(QuarantineList {
        counts: Counts {
            active: c.active,
            expiring: c.expiring,
            expired: c.expired,
        },
        items,
    }))
}

#[derive(Serialize)]
pub struct QuarantineItems {
    items: Vec<QuarantineItem>,
}

#[derive(Deserialize)]
pub struct CreateBody {
    test_ids: Vec<i64>,
    owner: String,
    reason: String,
    expires_at: DateTime<Utc>,
}

fn check_ids(field: &str, ids: &[i64], errors: &mut Vec<FieldError>) -> Vec<i64> {
    let unique: BTreeSet<i64> = ids.iter().copied().collect();
    if ids.is_empty() || ids.len() > MAX_IDS {
        errors.push(FieldError::new(field, "must contain 1-500 ids"));
    }
    unique.into_iter().collect()
}

fn check_reason(reason: &str, errors: &mut Vec<FieldError>) {
    let n = reason.trim().chars().count();
    if n == 0 || n > 140 {
        errors.push(FieldError::new("reason", "must be 1-140 characters"));
    }
}

fn check_expiry(
    expires_at: DateTime<Utc>,
    now: DateTime<Utc>,
    require_future: bool,
    errors: &mut Vec<FieldError>,
) {
    if require_future && expires_at <= now {
        errors.push(FieldError::new("expires_at", "must be in the future"));
    }
    if expires_at > now + Duration::days(MAX_DAYS) {
        errors.push(FieldError::new("expires_at", "must be within 90 days"));
    }
}

/// `POST /api/v1/projects/{p}/quarantines`: manual quarantine with owner, reason and expiry.
pub async fn create(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(slug): ApiPath<String>,
    ApiJson(body): ApiJson<CreateBody>,
) -> ApiResult<(StatusCode, Json<QuarantineItems>)> {
    let now = Utc::now();
    let mut errors = Vec::new();
    let ids = check_ids("test_ids", &body.test_ids, &mut errors);
    let owner = body.owner.trim();
    if owner.is_empty() || owner.chars().count() > 64 {
        errors.push(FieldError::new("owner", "must be 1-64 characters"));
    }
    check_reason(&body.reason, &mut errors);
    check_expiry(body.expires_at, now, true, &mut errors);
    if !errors.is_empty() {
        return Err(ApiError::validation(errors));
    }

    let mut tx = state.pool.begin().await?;
    let project = project_id(&mut *tx, &slug).await?;
    let known = sqlx::query_scalar!(
        "SELECT id FROM test_cases WHERE project_id = $1 AND id = ANY($2)",
        project,
        &ids
    )
    .fetch_all(&mut *tx)
    .await?;
    if let Some(missing) = ids.iter().find(|id| !known.contains(id)) {
        return Err(ApiError::not_found(format!(
            "No test {missing} in this project."
        )));
    }
    let open = sqlx::query!(
        "SELECT id, test_case_id FROM quarantines WHERE test_case_id = ANY($1) AND released_at IS NULL ORDER BY test_case_id",
        &ids
    )
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(o) = open {
        return Err(already_quarantined(o.test_case_id, Some(o.id)));
    }
    let created = sqlx::query_scalar!(
        r#"INSERT INTO quarantines (project_id, test_case_id, owner, reason, source, created_by, created_at, expires_at)
           SELECT $1, t, $3, $4, 'manual', $5, $6, $7 FROM UNNEST($2::bigint[]) AS u(t)
           RETURNING id"#,
        project,
        &ids,
        owner,
        body.reason.trim(),
        user.id,
        now,
        body.expires_at
    )
    .fetch_all(&mut *tx)
    .await
    .map_err(|e| match &e {
        // Lost a race with another request for the same test.
        sqlx::Error::Database(db) if db.is_unique_violation() => already_quarantined(ids[0], None),
        _ => ApiError::from(e),
    })?;
    let items = load_quarantines(&mut *tx, project, &QuarantineFilter::Ids(created)).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(QuarantineItems { items })))
}

fn already_quarantined(test: i64, quarantine: Option<i64>) -> ApiError {
    let which = quarantine.map(|q| format!(" ({q})")).unwrap_or_default();
    ApiError::Conflict {
        kind: "already-quarantined",
        title: "Already quarantined",
        detail: format!("Test {test} already has an open quarantine{which}. Extend it instead."),
    }
}

#[derive(Deserialize)]
pub struct ExtendBody {
    ids: Vec<i64>,
    expires_at: DateTime<Utc>,
    reason: Option<String>,
}

/// `POST /api/v1/projects/{p}/quarantines/extend`: new expiry (and reason); works on expired
/// ones and serves Undo (a past expiry after creation is allowed).
pub async fn extend(
    State(state): State<AppState>,
    ApiPath(slug): ApiPath<String>,
    ApiJson(body): ApiJson<ExtendBody>,
) -> ApiResult<Json<QuarantineItems>> {
    let now = Utc::now();
    let mut errors = Vec::new();
    let ids = check_ids("ids", &body.ids, &mut errors);
    if let Some(r) = &body.reason {
        check_reason(r, &mut errors);
    }
    check_expiry(body.expires_at, now, false, &mut errors);
    if !errors.is_empty() {
        return Err(ApiError::validation(errors));
    }
    let mut tx = state.pool.begin().await?;
    let project = project_id(&mut *tx, &slug).await?;
    let updated = sqlx::query_scalar!(
        r#"UPDATE quarantines SET expires_at = $3, reason = coalesce($4, reason)
           WHERE project_id = $1 AND id = ANY($2) AND released_at IS NULL
           RETURNING id"#,
        project,
        &ids,
        body.expires_at,
        body.reason.as_deref().map(str::trim)
    )
    .fetch_all(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.is_check_violation() => {
            ApiError::invalid("expires_at", "must be after the quarantine was created")
        }
        _ => ApiError::from(e),
    })?;
    if let Some(missing) = ids.iter().find(|id| !updated.contains(id)) {
        return Err(ApiError::not_found(format!(
            "No open quarantine {missing} in this project."
        )));
    }
    let items = load_quarantines(&mut *tx, project, &QuarantineFilter::Ids(updated)).await?;
    tx.commit().await?;
    Ok(Json(QuarantineItems { items }))
}

#[derive(Deserialize)]
pub struct IdList {
    ids: Vec<i64>,
}

#[derive(Serialize)]
pub struct ReleaseResult {
    released: u64,
}

/// `POST /api/v1/projects/{p}/quarantines/release`: idempotent for already released ids.
pub async fn release(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(slug): ApiPath<String>,
    ApiJson(body): ApiJson<IdList>,
) -> ApiResult<Json<ReleaseResult>> {
    let mut errors = Vec::new();
    let ids = check_ids("ids", &body.ids, &mut errors);
    if !errors.is_empty() {
        return Err(ApiError::validation(errors));
    }
    let mut tx = state.pool.begin().await?;
    let project = project_id(&mut *tx, &slug).await?;
    let known = sqlx::query_scalar!(
        "SELECT id FROM quarantines WHERE project_id = $1 AND id = ANY($2)",
        project,
        &ids
    )
    .fetch_all(&mut *tx)
    .await?;
    if let Some(missing) = ids.iter().find(|id| !known.contains(id)) {
        return Err(ApiError::not_found(format!(
            "No quarantine {missing} in this project."
        )));
    }
    let released = sqlx::query!(
        r#"UPDATE quarantines SET released_at = now(), released_by = $3
           WHERE project_id = $1 AND id = ANY($2) AND released_at IS NULL"#,
        project,
        &ids,
        user.id
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    tx.commit().await?;
    Ok(Json(ReleaseResult { released }))
}

#[derive(Serialize)]
pub struct CiTest {
    suite: String,
    name: String,
    owner: Option<String>,
    expires_at: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct CiQuarantineList {
    project: String,
    generated_at: DateTime<Utc>,
    tests: Vec<CiTest>,
}

/// `GET /api/v1/projects/{p}/quarantine`: open, unexpired only. Bearer token or session.
pub async fn ci_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    ApiPath(slug): ApiPath<String>,
) -> ApiResult<Json<CiQuarantineList>> {
    let project = if bearer(&headers).is_some() {
        authenticate_ingest(&state.pool, &headers, &slug)
            .await?
            .project_id
    } else {
        authenticate_session(&state, &headers).await?;
        project_id(&state.pool, &slug).await?
    };
    let tests = sqlx::query_as!(
        CiTest,
        r#"SELECT tc.suite, tc.name, q.owner, q.expires_at
           FROM quarantines q JOIN test_cases tc ON tc.id = q.test_case_id
           WHERE q.project_id = $1 AND q.released_at IS NULL AND q.expires_at > now()
           ORDER BY tc.suite, tc.name"#,
        project
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(CiQuarantineList {
        project: slug,
        generated_at: Utc::now(),
        tests,
    }))
}
