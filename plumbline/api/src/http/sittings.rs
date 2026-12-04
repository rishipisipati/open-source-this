//! Sittings, rosters, access codes and the seeded simulator.

use std::collections::HashMap;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Duration, Utc};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use utoipa::{IntoParams, ToSchema};

use super::{id, Api, ApiJson, ApiPath, ApiQuery, AppState, Created};
use crate::engine::simulate::{item_targets, items_from_stats, simulate, SimCandidate};
use crate::engine::{self, OptionLabel};
use crate::error::{is_unique_violation, AppError, ApiResult, FieldError};
use crate::openapi::{R400, R401, R403, R404, R409, R422};
use crate::security::access_code;
use crate::store;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AttemptStatus {
    NotStarted,
    InProgress,
    Submitted,
}

impl AttemptStatus {
    pub fn of(started: Option<DateTime<Utc>>, submitted: Option<DateTime<Utc>>) -> Self {
        match (started, submitted) {
            (_, Some(_)) => AttemptStatus::Submitted,
            (Some(_), None) => AttemptStatus::InProgress,
            _ => AttemptStatus::NotStarted,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct SittingSummary {
    pub id: i64,
    pub name: String,
    pub form_id: i64,
    pub form_name: String,
    pub opens_at: DateTime<Utc>,
    pub closes_at: DateTime<Utc>,
    pub capacity: i32,
    /// Registered (non-simulated) candidates.
    pub seats_used: i64,
    pub duration_minutes: i32,
    /// Submitted attempts, simulated included.
    pub submitted_count: i64,
    pub simulated_count: i64,
}

#[derive(Serialize, ToSchema)]
pub struct Candidate {
    pub id: i64,
    pub name: String,
    pub email: String,
    /// PLX-XXXX-XXXX, Crockford base32 (no I, L, O, U).
    pub access_code: String,
    /// Time multiplier, 1.00 to 3.00 in steps of 0.25.
    pub accommodation: f64,
    pub attempt_status: AttemptStatus,
    #[schema(required = true)]
    pub started_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    pub submitted_at: Option<DateTime<Utc>>,
}

#[derive(Serialize, ToSchema)]
pub struct Sitting {
    #[serde(flatten)]
    pub summary: SittingSummary,
    pub candidates: Vec<Candidate>,
}

async fn sitting_summaries(conn: &mut PgConnection, sitting_id: Option<i64>, when: Option<&str>) -> ApiResult<Vec<SittingSummary>> {
    let rows = sqlx::query!(
        r#"SELECT s.id, s.name, s.form_id, f.name AS form_name, s.opens_at, s.closes_at, s.capacity, s.duration_minutes,
                  (SELECT count(*) FROM candidates c WHERE c.sitting_id = s.id AND NOT c.simulated) AS "seats_used!",
                  (SELECT count(*) FROM attempts a JOIN candidates c ON c.id = a.candidate_id
                    WHERE c.sitting_id = s.id AND a.submitted_at IS NOT NULL) AS "submitted_count!",
                  (SELECT count(*) FROM candidates c WHERE c.sitting_id = s.id AND c.simulated) AS "simulated_count!"
           FROM sittings s JOIN forms f ON f.id = s.form_id
           WHERE ($1::bigint IS NULL OR s.id = $1)
             AND ($2::text IS NULL OR ($2 = 'upcoming' AND s.closes_at >= now()) OR ($2 = 'past' AND s.closes_at < now()))
           ORDER BY CASE WHEN $2 = 'past' THEN NULL ELSE s.opens_at END ASC,
                    CASE WHEN $2 = 'past' THEN s.opens_at END DESC, s.id"#,
        sitting_id,
        when
    )
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| SittingSummary {
            id: r.id,
            name: r.name,
            form_id: r.form_id,
            form_name: r.form_name,
            opens_at: r.opens_at,
            closes_at: r.closes_at,
            capacity: r.capacity,
            seats_used: r.seats_used,
            duration_minutes: r.duration_minutes,
            submitted_count: r.submitted_count,
            simulated_count: r.simulated_count,
        })
        .collect())
}

pub fn candidate_dto(
    id: i64,
    name: String,
    email: Option<String>,
    code: Option<String>,
    pct: i16,
    started: Option<DateTime<Utc>>,
    submitted: Option<DateTime<Utc>>,
) -> Candidate {
    Candidate {
        id,
        name,
        email: email.unwrap_or_default(),
        access_code: code.unwrap_or_default(),
        accommodation: f64::from(pct) / 100.0,
        attempt_status: AttemptStatus::of(started, submitted),
        started_at: started,
        submitted_at: submitted,
    }
}

async fn load_sitting(conn: &mut PgConnection, sitting_id: i64) -> ApiResult<Sitting> {
    let summary = sitting_summaries(&mut *conn, Some(sitting_id), None)
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| AppError::not_found(format!("Sitting {sitting_id} does not exist.")))?;
    let rows = sqlx::query!(
        r#"SELECT c.id, c.name, c.email, c.access_code, c.time_multiplier_pct, a.started_at AS "started_at?", a.submitted_at
           FROM candidates c LEFT JOIN attempts a ON a.candidate_id = c.id
           WHERE c.sitting_id = $1 AND NOT c.simulated ORDER BY c.id"#,
        sitting_id
    )
    .fetch_all(&mut *conn)
    .await?;
    let candidates =
        rows.into_iter().map(|r| candidate_dto(r.id, r.name, r.email, r.access_code, r.time_multiplier_pct, r.started_at, r.submitted_at)).collect();
    Ok(Sitting { summary, candidates })
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SittingsQuery {
    /// upcoming = closes_at >= now, by opens_at ascending; past = closes_at < now, by opens_at descending.
    pub when: Option<String>,
}

#[utoipa::path(get, path = "/api/sittings", tag = "sittings", operation_id = "listSittings", params(SittingsQuery),
    responses((status = 200, description = "Sittings without rosters.", body = Vec<SittingSummary>), R400, R401))]
pub async fn list_sittings(State(st): State<AppState>, ApiQuery(q): ApiQuery<SittingsQuery>) -> ApiResult<Api<Vec<SittingSummary>>> {
    let when = q.when.unwrap_or_else(|| "upcoming".into());
    if when != "upcoming" && when != "past" {
        return Err(AppError::BadRequest("when: must be upcoming or past".into()));
    }
    Ok(Api(sitting_summaries(&mut *st.pool.acquire().await?, None, Some(&when)).await?))
}

#[utoipa::path(get, path = "/api/sittings/{sittingId}", tag = "sittings", operation_id = "getSitting",
    params(("sittingId" = i64, Path, minimum = 1)),
    responses((status = 200, description = "The sitting and its roster of registered (non-simulated) candidates.", body = Sitting), R401, R404))]
pub async fn get_sitting(State(st): State<AppState>, ApiPath(sitting_id): ApiPath<i64>) -> ApiResult<Api<Sitting>> {
    let sitting_id = id(sitting_id, "sittingId")?;
    store::finalize_expired(&st.pool).await?;
    Ok(Api(load_sitting(&mut *st.pool.acquire().await?, sitting_id).await?))
}

#[derive(Deserialize, ToSchema, Default)]
pub struct SittingFields {
    #[schema(min_length = 1, max_length = 120)]
    pub name: Option<String>,
    pub form_id: Option<i64>,
    pub opens_at: Option<DateTime<Utc>>,
    pub closes_at: Option<DateTime<Utc>>,
    #[schema(minimum = 1, maximum = 10000)]
    pub capacity: Option<i32>,
    #[schema(minimum = 1, maximum = 600)]
    pub duration_minutes: Option<i32>,
}

#[derive(Deserialize, ToSchema)]
pub struct SittingCreate {
    #[schema(min_length = 1, max_length = 120)]
    pub name: String,
    pub form_id: i64,
    pub opens_at: DateTime<Utc>,
    pub closes_at: DateTime<Utc>,
    #[schema(minimum = 1, maximum = 10000)]
    pub capacity: i32,
    #[schema(minimum = 1, maximum = 600)]
    pub duration_minutes: i32,
}

struct SittingValues {
    name: String,
    form_id: i64,
    opens_at: DateTime<Utc>,
    closes_at: DateTime<Utc>,
    capacity: i32,
    duration_minutes: i32,
}

async fn validate_sitting(conn: &mut PgConnection, v: &SittingValues, registered: i64) -> ApiResult<()> {
    let mut errs = Vec::new();
    let n = v.name.trim().chars().count();
    if n == 0 || n > 120 {
        errs.push(FieldError::new("name", "The name must be 1-120 characters."));
    }
    if v.closes_at <= v.opens_at {
        errs.push(FieldError::new("closes_at", "The window must close after it opens."));
    }
    if !(1..=10000).contains(&v.capacity) {
        errs.push(FieldError::new("capacity", "Capacity must be 1-10000 seats."));
    } else if i64::from(v.capacity) < registered {
        errs.push(FieldError::new("capacity", format!("{registered} candidates are registered; capacity cannot be lower.")));
    }
    if !(1..=600).contains(&v.duration_minutes) {
        errs.push(FieldError::new("duration_minutes", "Duration must be 1-600 minutes."));
    }
    let status = sqlx::query_scalar!("SELECT status FROM forms WHERE id = $1", v.form_id).fetch_optional(&mut *conn).await?;
    match status.as_deref() {
        Some("published") => {}
        Some(_) => errs.push(FieldError::new("form_id", "Only published forms can be scheduled.")),
        None => errs.push(FieldError::new("form_id", "This form does not exist.")),
    }
    if errs.is_empty() {
        Ok(())
    } else {
        Err(AppError::Validation(errs))
    }
}

#[utoipa::path(post, path = "/api/sittings", tag = "sittings", operation_id = "createSitting", request_body = SittingCreate,
    responses((status = 201, description = "The new sitting.", body = Sitting), R400, R401, R403, R422))]
pub async fn create_sitting(State(st): State<AppState>, ApiJson(b): ApiJson<SittingCreate>) -> ApiResult<Created<Sitting>> {
    let v = SittingValues {
        name: b.name.trim().to_string(),
        form_id: b.form_id,
        opens_at: b.opens_at,
        closes_at: b.closes_at,
        capacity: b.capacity,
        duration_minutes: b.duration_minutes,
    };
    let mut tx = st.pool.begin().await?;
    validate_sitting(&mut tx, &v, 0).await?;
    let new_id = sqlx::query_scalar!(
        "INSERT INTO sittings (name, form_id, opens_at, closes_at, capacity, duration_minutes) VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
        v.name,
        v.form_id,
        v.opens_at,
        v.closes_at,
        v.capacity,
        v.duration_minutes
    )
    .fetch_one(&mut *tx)
    .await?;
    let s = load_sitting(&mut tx, new_id).await?;
    tx.commit().await?;
    Ok(Created(s))
}

#[utoipa::path(patch, path = "/api/sittings/{sittingId}", tag = "sittings", operation_id = "updateSitting",
    params(("sittingId" = i64, Path, minimum = 1)), request_body = SittingFields,
    responses((status = 200, description = "The updated sitting.", body = Sitting), R400, R401, R403, R404, R409, R422))]
pub async fn update_sitting(State(st): State<AppState>, ApiPath(sitting_id): ApiPath<i64>, ApiJson(b): ApiJson<SittingFields>) -> ApiResult<Api<Sitting>> {
    let sitting_id = id(sitting_id, "sittingId")?;
    let mut tx = st.pool.begin().await?;
    let cur = sqlx::query!(
        r#"SELECT name, form_id, opens_at, closes_at, capacity, duration_minutes,
                  (SELECT count(*) FROM candidates c WHERE c.sitting_id = s.id AND NOT c.simulated) AS "registered!",
                  EXISTS(SELECT 1 FROM attempts a JOIN candidates c ON c.id = a.candidate_id WHERE c.sitting_id = s.id) AS "started!"
           FROM sittings s WHERE id = $1 FOR UPDATE"#,
        sitting_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::not_found(format!("Sitting {sitting_id} does not exist.")))?;
    let v = SittingValues {
        name: b.name.as_deref().map_or(cur.name.clone(), |n| n.trim().to_string()),
        form_id: b.form_id.unwrap_or(cur.form_id),
        opens_at: b.opens_at.unwrap_or(cur.opens_at),
        closes_at: b.closes_at.unwrap_or(cur.closes_at),
        capacity: b.capacity.unwrap_or(cur.capacity),
        duration_minutes: b.duration_minutes.unwrap_or(cur.duration_minutes),
    };
    if cur.started && (v.form_id != cur.form_id || v.duration_minutes != cur.duration_minutes) {
        return Err(AppError::conflict("sitting-started", "Form and duration cannot change once an attempt has started."));
    }
    validate_sitting(&mut tx, &v, cur.registered).await?;
    sqlx::query!(
        "UPDATE sittings SET name = $2, form_id = $3, opens_at = $4, closes_at = $5, capacity = $6, duration_minutes = $7 WHERE id = $1",
        sitting_id,
        v.name,
        v.form_id,
        v.opens_at,
        v.closes_at,
        v.capacity,
        v.duration_minutes
    )
    .execute(&mut *tx)
    .await?;
    let s = load_sitting(&mut tx, sitting_id).await?;
    tx.commit().await?;
    Ok(Api(s))
}

#[derive(Deserialize, ToSchema)]
pub struct CandidateCreate {
    #[schema(min_length = 1, max_length = 120)]
    pub name: String,
    #[schema(format = "email")]
    pub email: String,
    /// 1.00 to 3.00 in steps of 0.25 (default 1).
    #[schema(minimum = 1, maximum = 3, multiple_of = 0.25)]
    pub accommodation: Option<f64>,
}

pub fn valid_email(e: &str) -> bool {
    let Some((local, domain)) = e.split_once('@') else { return false };
    !local.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !domain.contains('@')
        && e.len() <= 254
        && !e.chars().any(char::is_whitespace)
}

/// Accommodation multiplier -> percentage (100..300, step 25).
pub fn accommodation_pct(a: f64) -> Option<i16> {
    let pct = (a * 100.0).round();
    if !(100.0..=300.0).contains(&pct) || (a * 100.0 - pct).abs() > 1e-6 || pct as i64 % 25 != 0 {
        return None;
    }
    Some(pct as i16)
}

#[utoipa::path(post, path = "/api/sittings/{sittingId}/candidates", tag = "sittings", operation_id = "addCandidate",
    params(("sittingId" = i64, Path, minimum = 1)), request_body = CandidateCreate,
    responses((status = 201, description = "Registered; the access code is in the body.", body = Candidate), R400, R401, R403, R404, R409, R422))]
pub async fn add_candidate(State(st): State<AppState>, ApiPath(sitting_id): ApiPath<i64>, ApiJson(b): ApiJson<CandidateCreate>) -> ApiResult<Created<Candidate>> {
    let sitting_id = id(sitting_id, "sittingId")?;
    let name = b.name.trim().to_string();
    let email = b.email.trim().to_string();
    let mut errs = Vec::new();
    if name.is_empty() || name.chars().count() > 120 {
        errs.push(FieldError::new("name", "The name must be 1-120 characters."));
    }
    if !valid_email(&email) {
        errs.push(FieldError::new("email", "Enter a valid email address."));
    }
    let pct = accommodation_pct(b.accommodation.unwrap_or(1.0));
    if pct.is_none() {
        errs.push(FieldError::new("accommodation", "Extended time must be 1.00-3.00 in steps of 0.25."));
    }
    if !errs.is_empty() {
        return Err(AppError::Validation(errs));
    }
    let pct = pct.unwrap_or(100);
    for _ in 0..5 {
        let mut tx = st.pool.begin().await?;
        let s = sqlx::query!(
            r#"SELECT capacity, (SELECT count(*) FROM candidates c WHERE c.sitting_id = s.id AND NOT c.simulated) AS "registered!"
               FROM sittings s WHERE id = $1 FOR UPDATE"#,
            sitting_id
        )
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::not_found(format!("Sitting {sitting_id} does not exist.")))?;
        let exists = sqlx::query_scalar!(
            r#"SELECT EXISTS(SELECT 1 FROM candidates WHERE sitting_id = $1 AND NOT simulated AND lower(email) = lower($2)) AS "e!""#,
            sitting_id,
            email
        )
        .fetch_one(&mut *tx)
        .await?;
        if exists {
            return Err(AppError::conflict("candidate-exists", format!("{email} is already registered for this sitting.")));
        }
        if s.registered >= i64::from(s.capacity) {
            return Err(AppError::conflict("sitting-full", format!("All {} seats are taken.", s.capacity)));
        }
        let code = access_code(&mut rand::thread_rng());
        let res = sqlx::query_scalar!(
            "INSERT INTO candidates (sitting_id, name, email, access_code, time_multiplier_pct) VALUES ($1, $2, $3, $4, $5) RETURNING id",
            sitting_id,
            name,
            email,
            code,
            pct
        )
        .fetch_one(&mut *tx)
        .await;
        match res {
            Ok(cid) => {
                tx.commit().await?;
                return Ok(Created(candidate_dto(cid, name, Some(email), Some(code), pct, None, None)));
            }
            Err(e) if is_unique_violation(&e, "candidates_access_code_uq") => continue,
            Err(e) if is_unique_violation(&e, "candidates_sitting_email_uq") => {
                return Err(AppError::conflict("candidate-exists", format!("{email} is already registered for this sitting.")))
            }
            Err(e) => return Err(e.into()),
        }
    }
    Err(AppError::internal("could not generate a unique access code"))
}

#[utoipa::path(delete, path = "/api/sittings/{sittingId}/candidates/{candidateId}", tag = "sittings", operation_id = "removeCandidate",
    params(("sittingId" = i64, Path, minimum = 1), ("candidateId" = i64, Path, minimum = 1)),
    responses((status = 204, description = "Removed."), R401, R403, R404, R409))]
pub async fn remove_candidate(State(st): State<AppState>, ApiPath((sitting_id, candidate_id)): ApiPath<(i64, i64)>) -> ApiResult<Response> {
    let sitting_id = id(sitting_id, "sittingId")?;
    let candidate_id = id(candidate_id, "candidateId")?;
    let mut tx = st.pool.begin().await?;
    let row = sqlx::query!(
        r#"SELECT a.submitted_at AS "submitted_at?" FROM candidates c LEFT JOIN attempts a ON a.candidate_id = c.id
           WHERE c.id = $1 AND c.sitting_id = $2 AND NOT c.simulated FOR UPDATE OF c"#,
        candidate_id,
        sitting_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::not_found(format!("Candidate {candidate_id} is not registered for this sitting.")))?;
    if row.submitted_at.is_some() {
        return Err(AppError::conflict("attempt-submitted", "This candidate has submitted; their result must be kept."));
    }
    // Cascades to the attempt, its responses and any pl_attempt session.
    sqlx::query!("DELETE FROM candidates WHERE id = $1", candidate_id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

#[derive(Deserialize, ToSchema)]
pub struct SimulateRequest {
    #[schema(minimum = 1, maximum = 2000)]
    pub n: i32,
    /// Defaults to the sitting id.
    pub seed: Option<i64>,
}

#[derive(Serialize, ToSchema)]
pub struct SimulateResult {
    pub simulated: i32,
    /// All submitted attempts in this sitting after the run.
    pub submitted_total: i64,
    pub seed: i64,
}

/// Bulk-insert simulated candidates with submitted, graded attempts (UNNEST, one statement per table).
#[allow(clippy::too_many_arguments)]
pub async fn store_simulation(
    conn: &mut PgConnection,
    sitting_id: i64,
    form_id: i64,
    cut: i32,
    keys: &[OptionLabel],
    sims: &[SimCandidate],
    seed: i64,
    base: DateTime<Utc>,
    duration_minutes: i32,
) -> ApiResult<()> {
    if sims.is_empty() {
        return Ok(());
    }
    let names: Vec<String> = (0..sims.len()).map(|i| format!("Simulated candidate {}-{}", seed, i + 1)).collect();
    let inserted = sqlx::query!(
        "INSERT INTO candidates (sitting_id, name, simulated) SELECT $1, u.name, true FROM UNNEST($2::text[]) AS u(name) RETURNING id, name",
        sitting_id,
        &names
    )
    .fetch_all(&mut *conn)
    .await?;
    let by_name: HashMap<String, i64> = inserted.into_iter().map(|r| (r.name, r.id)).collect();
    let dur = i64::from(duration_minutes);
    let mut cand_ids = Vec::with_capacity(sims.len());
    let (mut starts, mut deadlines, mut submits, mut scores, mut passes) = (vec![], vec![], vec![], vec![], vec![]);
    for (i, s) in sims.iter().enumerate() {
        let cid = by_name.get(&names[i]).copied().ok_or_else(|| AppError::internal("simulated candidate missing"))?;
        let i64i = i as i64;
        let started = base - Duration::minutes(dur + (i64i * 17) % 240);
        let used = (dur * (55 + (i64i * 37) % 45)) / 100;
        let choices: Vec<Option<OptionLabel>> = s.choices.iter().map(|c| Some(*c)).collect();
        let score = engine::score(keys, &choices);
        cand_ids.push(cid);
        starts.push(started);
        deadlines.push(started + Duration::minutes(dur.max(1)));
        submits.push(started + Duration::minutes(used.max(1)).min(Duration::minutes(dur.max(1))));
        scores.push(score);
        passes.push(engine::passed(score, cut));
    }
    let attempts = sqlx::query!(
        "INSERT INTO attempts (candidate_id, form_id, started_at, deadline_at, submitted_at, submit_reason, score, passed)
         SELECT u.cid, $2, u.st, u.dl, u.sub, 'simulated', u.score, u.passed
         FROM UNNEST($1::bigint[], $3::timestamptz[], $4::timestamptz[], $5::timestamptz[], $6::int[], $7::bool[])
              AS u(cid, st, dl, sub, score, passed)
         RETURNING id, candidate_id",
        &cand_ids,
        form_id,
        &starts,
        &deadlines,
        &submits,
        &scores,
        &passes
    )
    .fetch_all(&mut *conn)
    .await?;
    let attempt_of: HashMap<i64, i64> = attempts.into_iter().map(|r| (r.candidate_id, r.id)).collect();
    let total = sims.len() * keys.len();
    let (mut a_ids, mut positions, mut choices, mut saved) =
        (Vec::with_capacity(total), Vec::with_capacity(total), Vec::with_capacity(total), Vec::with_capacity(total));
    for (i, s) in sims.iter().enumerate() {
        let aid = attempt_of.get(&cand_ids[i]).copied().ok_or_else(|| AppError::internal("simulated attempt missing"))?;
        for (p, c) in s.choices.iter().enumerate() {
            a_ids.push(aid);
            positions.push((p + 1) as i16);
            choices.push(c.as_str().to_string());
            saved.push(submits[i]);
        }
    }
    sqlx::query!(
        "INSERT INTO responses (attempt_id, position, choice, flagged, saved_at)
         SELECT u.a, u.p, u.c, false, u.s FROM UNNEST($1::bigint[], $2::smallint[], $3::text[], $4::timestamptz[]) AS u(a, p, c, s)",
        &a_ids,
        &positions,
        &choices,
        &saved
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

#[utoipa::path(post, path = "/api/sittings/{sittingId}/simulate", tag = "sittings", operation_id = "simulateSitting",
    params(("sittingId" = i64, Path, minimum = 1)), request_body = SimulateRequest,
    responses((status = 200, description = "Simulation stored; results are ready.", body = SimulateResult), R400, R401, R403, R404, R422))]
pub async fn simulate_sitting(State(st): State<AppState>, ApiPath(sitting_id): ApiPath<i64>, ApiJson(b): ApiJson<SimulateRequest>) -> ApiResult<Api<SimulateResult>> {
    let sitting_id = id(sitting_id, "sittingId")?;
    if !(1..=2000).contains(&b.n) {
        return Err(AppError::invalid("n", "Simulate between 1 and 2000 candidates."));
    }
    let seed = b.seed.unwrap_or(sitting_id);
    let mut tx = st.pool.begin().await?;
    let s = sqlx::query!(
        "SELECT s.form_id, s.opens_at, s.closes_at, s.duration_minutes, f.cut_score FROM sittings s JOIN forms f ON f.id = s.form_id WHERE s.id = $1 FOR UPDATE OF s",
        sitting_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::not_found(format!("Sitting {sitting_id} does not exist.")))?;
    let rows = sqlx::query!(
        r#"SELECT fi.item_id, fi.snapshot->>'key' AS key, fi.snapshot->>'level' AS level FROM form_items fi WHERE fi.form_id = $1 ORDER BY fi.position"#,
        s.form_id
    )
    .fetch_all(&mut *tx)
    .await?;
    let keys: Vec<OptionLabel> = rows.iter().map(|r| r.key.as_deref().and_then(OptionLabel::parse).unwrap_or(OptionLabel::A)).collect();
    // Generating parameters depend only on the item (not on bank stats), so the same seed gives the same answers.
    let stats: Vec<(f64, f64, OptionLabel)> = rows
        .iter()
        .zip(&keys)
        .map(|(r, k)| {
            let (p, rp) = item_targets(r.item_id, r.level.as_deref().unwrap_or("application"));
            (p, rp, *k)
        })
        .collect();
    let seed_u = seed as u64;
    let n = b.n as usize;
    let sims = tokio::task::spawn_blocking(move || {
        let items = items_from_stats(seed_u, &stats);
        simulate(seed_u, n, &items)
    })
    .await
    .map_err(AppError::internal)?;
    let base = Utc::now().clamp(s.opens_at, s.closes_at);
    store_simulation(&mut tx, sitting_id, s.form_id, s.cut_score, &keys, &sims, seed, base, s.duration_minutes).await?;
    let submitted_total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM attempts a JOIN candidates c ON c.id = a.candidate_id WHERE c.sitting_id = $1 AND a.submitted_at IS NOT NULL"#,
        sitting_id
    )
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    store::refresh_form_stats(&st, s.form_id).await?;
    Ok(Api(SimulateResult { simulated: b.n, submitted_total, seed }))
}

/// Deterministic access code for seeding (same seed, same codes).
pub fn seeded_code(rng: &mut ChaCha8Rng) -> String {
    access_code(rng)
}

pub fn seeded_rng(seed: u64) -> ChaCha8Rng {
    ChaCha8Rng::seed_from_u64(seed)
}
