//! #10 create, #11 state, #12 submit, #13 trace, #14 simulate.

use std::collections::HashSet;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, Utc};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::auth::CurrentUser;
use crate::db;
use crate::engine::cat::{self, PoolItem, Selection, StopReason};
use crate::engine::{scale, sim, Domain, TestKind, Tier};
use crate::error::{parse_uuid, ApiError, ApiJson, ApiResult, Problem};
use crate::AppState;

#[derive(Serialize, Clone, utoipa::ToSchema)]
pub struct StudentRef {
    pub id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub grade: i16,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct PresentedItem {
    pub id: Uuid,
    pub stem: String,
    pub choices: Vec<String>,
    #[schema(value_type = Option<Object>)]
    pub visual: Option<Value>,
}

#[derive(Serialize, Clone, utoipa::ToSchema)]
pub struct TraceStep {
    pub seq: i16,
    pub item_id: Uuid,
    pub domain: Domain,
    pub b: f64,
    pub theta_before: f64,
    pub se_before: f64,
    pub info: f64,
    pub pick_rank: i32,
    pub top_k: i32,
    pub pool_size: i32,
    pub previous_domain: Option<Domain>,
    pub reason: String,
    pub choice_index: i16,
    pub correct: bool,
    pub theta_after: f64,
    pub se_after: f64,
    pub cs_after: i32,
    pub true_theta: Option<f64>,
}

/// Student-facing state. Never carries b, θ, SE, domain or the key (except `steps` on request).
#[derive(Serialize, utoipa::ToSchema)]
pub struct SessionState {
    pub id: Uuid,
    pub student: StudentRef,
    pub kind: TestKind,
    pub status: String,
    pub answer_mode: Option<String>,
    pub items_answered: i32,
    pub next_seq: i32,
    pub item: Option<PresentedItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steps: Option<Vec<TraceStep>>,
}

/// Locked/loaded session row.
#[derive(Debug, Clone)]
struct Sess {
    id: Uuid,
    student_id: Uuid,
    kind: String,
    window_id: Option<Uuid>,
    grade: i16,
    status: String,
    answer_mode: Option<String>,
    prior_mean: f64,
    prior_sd: f64,
    se_target: f64,
    min_items: i16,
    max_items: i16,
    selection_seed: i64,
    sim_seed: Option<i64>,
    next_seq: i16,
    current_item_id: Option<Uuid>,
    current_selection: Option<Value>,
}

async fn load_sess(conn: &mut PgConnection, user: &CurrentUser, id: Uuid, lock: bool) -> ApiResult<Sess> {
    // Two static queries (sqlx macros need literal SQL); FOR UPDATE only on writes.
    macro_rules! q {
        ($sql:literal) => {
            sqlx::query_as!(Sess, $sql, id, user.is_admin(), user.id).fetch_optional(&mut *conn).await?
        };
    }
    let row = if lock {
        q!(r#"SELECT t.id, t.student_id, t.kind, t.window_id, t.grade, t.status, t.answer_mode, t.prior_mean, t.prior_sd,
                     t.se_target, t.min_items, t.max_items, t.selection_seed, t.sim_seed, t.next_seq, t.current_item_id,
                     t.current_selection
              FROM test_sessions t JOIN students s ON s.id = t.student_id JOIN classes c ON c.id = s.class_id
              WHERE t.id = $1 AND ($2 OR c.teacher_id = $3) FOR UPDATE OF t"#)
    } else {
        q!(r#"SELECT t.id, t.student_id, t.kind, t.window_id, t.grade, t.status, t.answer_mode, t.prior_mean, t.prior_sd,
                     t.se_target, t.min_items, t.max_items, t.selection_seed, t.sim_seed, t.next_seq, t.current_item_id,
                     t.current_selection
              FROM test_sessions t JOIN students s ON s.id = t.student_id JOIN classes c ON c.id = s.class_id
              WHERE t.id = $1 AND ($2 OR c.teacher_id = $3)"#)
    };
    row.ok_or_else(ApiError::not_found)
}

async fn state_of(conn: &mut PgConnection, s: &Sess, steps: Option<Vec<TraceStep>>) -> ApiResult<SessionState> {
    let st = sqlx::query!("SELECT id, first_name, last_name FROM students WHERE id = $1", s.student_id)
        .fetch_one(&mut *conn)
        .await?;
    let item = match (s.status.as_str(), s.current_item_id) {
        ("in_progress", Some(iid)) => {
            let r = sqlx::query!("SELECT id, stem, choices, visual FROM items WHERE id = $1", iid)
                .fetch_one(&mut *conn)
                .await?;
            Some(PresentedItem { id: r.id, stem: r.stem, choices: r.choices, visual: r.visual })
        }
        _ => None,
    };
    Ok(SessionState {
        id: s.id,
        student: StudentRef { id: st.id, first_name: st.first_name, last_name: st.last_name, grade: s.grade },
        kind: TestKind::parse(&s.kind).unwrap_or(TestKind::Probe),
        status: s.status.clone(),
        answer_mode: s.answer_mode.clone(),
        items_answered: s.next_seq as i32 - 1,
        next_seq: s.next_seq as i32,
        item,
        steps,
    })
}

/// Candidate pool for a student: active items in [g-2, g+1], minus this session's items,
/// flagged when seen (live) in the last 90 days.
async fn load_pool(conn: &mut PgConnection, student_id: Uuid, grade: i16, session_id: Option<Uuid>) -> ApiResult<Vec<PoolItem>> {
    let seen: HashSet<Uuid> = sqlx::query_scalar!(
        r#"SELECT DISTINCT r.item_id FROM responses r JOIN test_sessions t ON t.id = r.session_id
           WHERE t.student_id = $1 AND r.sim_true_theta IS NULL AND r.answered_at > now() - interval '90 days'"#,
        student_id
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .collect();
    let used: HashSet<Uuid> = match session_id {
        Some(sid) => sqlx::query_scalar!("SELECT item_id FROM responses WHERE session_id = $1", sid)
            .fetch_all(&mut *conn)
            .await?
            .into_iter()
            .collect(),
        None => HashSet::new(),
    };
    let rows = sqlx::query!(
        "SELECT id, code, domain, b FROM items WHERE active AND grade_min <= $1::int2 + 1 AND grade_max >= $1::int2 - 2",
        grade
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter(|r| !used.contains(&r.id))
        .filter_map(|r| {
            Domain::parse(&r.domain).map(|d| PoolItem { id: r.id, code: r.code, domain: d, b: r.b, seen_recently: seen.contains(&r.id) })
        })
        .collect())
}

#[allow(clippy::too_many_arguments)]
fn step_from(sel: &Selection, seq: i16, b: f64, choice: i16, correct: bool, theta: f64, se: f64, true_theta: Option<f64>, domain: Domain) -> TraceStep {
    TraceStep {
        seq,
        item_id: sel.item_id,
        domain,
        b,
        theta_before: sel.theta_before,
        se_before: sel.se_before,
        info: sel.info,
        pick_rank: sel.pick_rank,
        top_k: sel.top_k,
        pool_size: sel.pool_size,
        previous_domain: sel.previous_domain,
        reason: cat::reason_sentence(sel),
        choice_index: choice,
        correct,
        theta_after: theta,
        se_after: se,
        cs_after: scale::cs(theta),
        true_theta,
    }
}

/// Answers so far: (b, correct) by seq, plus the domain of the last one.
async fn answered(conn: &mut PgConnection, session_id: Uuid) -> ApiResult<(Vec<(f64, bool)>, Option<Domain>)> {
    let rows = sqlx::query!(
        "SELECT i.b, r.correct, i.domain FROM responses r JOIN items i ON i.id = r.item_id WHERE r.session_id = $1 ORDER BY r.seq",
        session_id
    )
    .fetch_all(&mut *conn)
    .await?;
    let last = rows.last().and_then(|r| Domain::parse(&r.domain));
    Ok((rows.into_iter().map(|r| (r.b, r.correct)).collect(), last))
}

/// Score the pending item with `choice`, then select the next item or complete the session.
/// Caller holds the row lock. `pool` is a lazily loaded cache for multi-step runs.
async fn apply_answer(
    conn: &mut PgConnection,
    s: &mut Sess,
    choice: i16,
    true_theta: Option<f64>,
    answers: &mut Vec<(f64, bool)>,
    pool: &mut Option<Vec<PoolItem>>,
) -> ApiResult<TraceStep> {
    let (Some(item_id), Some(sel_json)) = (s.current_item_id, s.current_selection.clone()) else {
        return Err(ApiError::Internal("in-progress session without a pending item".into()));
    };
    let sel: Selection = serde_json::from_value(sel_json.clone())?;
    let item = sqlx::query!("SELECT b, domain, answer_index FROM items WHERE id = $1", item_id)
        .fetch_one(&mut *conn)
        .await?;
    let domain = Domain::parse(&item.domain).unwrap_or(sel.target_domain);
    let correct = choice == item.answer_index;
    answers.push((item.b, correct));
    let (theta, se) = cat::eap(s.prior_mean, s.prior_sd, answers);
    let seq = s.next_seq;
    sqlx::query!(
        r#"INSERT INTO responses (session_id, seq, item_id, choice_index, correct, theta_before, se_before, info,
                                  theta_after, se_after, reason, sim_true_theta)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)"#,
        s.id,
        seq,
        item_id,
        choice,
        correct,
        sel.theta_before,
        sel.se_before,
        sel.info,
        theta,
        se,
        sel_json,
        true_theta
    )
    .execute(&mut *conn)
    .await?;
    let step = step_from(&sel, seq, item.b, choice, correct, theta, se, true_theta, domain);

    let mut stop = cat::stop_before_selection(seq, se, s.min_items, s.max_items, s.se_target);
    let mut next: Option<Selection> = None;
    if stop.is_none() {
        if pool.is_none() {
            *pool = Some(load_pool(&mut *conn, s.student_id, s.grade, Some(s.id)).await?);
        }
        let p = pool.as_mut().ok_or_else(|| ApiError::Internal("pool".into()))?;
        p.retain(|i| i.id != item_id);
        next = cat::select(p, theta, se, Some(domain), s.selection_seed, seq + 1);
        if next.is_none() {
            stop = Some(StopReason::PoolExhausted);
        }
    } else if let Some(p) = pool.as_mut() {
        p.retain(|i| i.id != item_id);
    }
    s.next_seq = seq + 1;
    match (stop, next) {
        (Some(reason), _) => {
            sqlx::query!(
                r#"UPDATE test_sessions SET status = 'completed', current_item_id = NULL, current_selection = NULL,
                       next_seq = $2, stop_reason = $3, theta = $4, se = $5, cs = $6, cs_se = $7,
                       completed_at = now(),
                       completed_on = (now() AT TIME ZONE COALESCE((SELECT timezone FROM settings WHERE id = 1), 'UTC'))::date,
                       last_activity_at = now()
                   WHERE id = $1"#,
                s.id,
                s.next_seq,
                reason.as_str(),
                theta,
                se,
                scale::cs(theta),
                scale::cs_se(se)
            )
            .execute(&mut *conn)
            .await?;
            s.status = "completed".into();
            s.current_item_id = None;
            s.current_selection = None;
        }
        (None, Some(n)) => {
            let nj = serde_json::to_value(&n)?;
            sqlx::query!(
                r#"UPDATE test_sessions SET next_seq = $2, current_item_id = $3, current_selection = $4, last_activity_at = now()
                   WHERE id = $1"#,
                s.id,
                s.next_seq,
                n.item_id,
                nj
            )
            .execute(&mut *conn)
            .await?;
            s.current_item_id = Some(n.item_id);
            s.current_selection = Some(nj);
        }
        (None, None) => return Err(ApiError::Internal("no stop and no next item".into())),
    }
    Ok(step)
}

// ------------------------------------------------------------------ #10 create

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CreateTestSession {
    pub student_id: Uuid,
    pub kind: TestKind,
    pub window_id: Option<Uuid>,
    #[serde(default)]
    pub restart: bool,
}

#[utoipa::path(post, path = "/api/v1/test-sessions", operation_id = "createTestSession",
    request_body = CreateTestSession,
    responses((status = 200, body = SessionState), (status = 201, body = SessionState), (status = 422, body = Problem), (status = "4XX", body = Problem)))]
pub async fn create_session(
    State(st): State<AppState>,
    user: CurrentUser,
    ApiJson(body): ApiJson<CreateTestSession>,
) -> ApiResult<(StatusCode, Json<SessionState>)> {
    db::check_student(&st.pool, &user, body.student_id).await?;
    let kind = body.kind;
    let window_id = match kind {
        TestKind::Screening => {
            let open = db::current_windows(&st.pool)
                .await?
                .into_iter()
                .find(|w| w.status == db::WindowStatus::Open)
                .ok_or_else(ApiError::no_open_window)?;
            if let Some(w) = body.window_id {
                if w != open.id {
                    return Err(ApiError::no_open_window());
                }
            }
            Some(open.id)
        }
        TestKind::Probe => None,
    };
    let mut tx = st.pool.begin().await?;
    let student = sqlx::query!("SELECT grade FROM students WHERE id = $1 FOR UPDATE", body.student_id)
        .fetch_one(&mut *tx)
        .await?;
    // Abandon idle (> 24 h) sessions, a restart's session, and a screening from another window.
    sqlx::query!(
        r#"UPDATE test_sessions SET status = 'abandoned', current_item_id = NULL, current_selection = NULL
           WHERE student_id = $1 AND kind = $2 AND status = 'in_progress'
             AND (last_activity_at < now() - interval '24 hours' OR $3 OR window_id IS DISTINCT FROM $4)"#,
        body.student_id,
        kind.as_str(),
        body.restart,
        window_id
    )
    .execute(&mut *tx)
    .await?;
    let existing = sqlx::query_scalar!(
        "SELECT id FROM test_sessions WHERE student_id = $1 AND kind = $2 AND status = 'in_progress'",
        body.student_id,
        kind.as_str()
    )
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(sid) = existing {
        let s = load_sess(&mut tx, &user, sid, true).await?;
        let state = state_of(&mut tx, &s, None).await?;
        tx.commit().await?;
        return Ok((StatusCode::OK, Json(state)));
    }

    let grade = student.grade;
    let gm = cat::grade_mean(grade);
    let (prior_mean, prior_source) = match kind {
        TestKind::Screening => (gm, "grade_mean"),
        TestKind::Probe => {
            let last = sqlx::query_scalar!(
                r#"SELECT theta AS "theta!" FROM test_sessions
                   WHERE student_id = $1 AND kind = 'screening' AND status = 'completed' AND answer_mode = 'live'
                   ORDER BY completed_at DESC LIMIT 1"#,
                body.student_id
            )
            .fetch_optional(&mut *tx)
            .await?;
            match last {
                Some(t) => (t, "last_screening"),
                None => (gm, "grade_mean"),
            }
        }
    };
    let start_theta = sqlx::query_scalar!(
        r#"SELECT theta AS "theta!" FROM test_sessions
           WHERE student_id = $1 AND status = 'completed' AND answer_mode = 'live' AND completed_at > now() - interval '365 days'
           ORDER BY completed_at DESC LIMIT 1"#,
        body.student_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .unwrap_or(prior_mean);
    let (min_items, max_items) = cat::limits(kind);
    let prior_sd = 1.0;
    let seed = (rand::rngs::OsRng.next_u64() >> 1) as i64;
    let pool = load_pool(&mut tx, body.student_id, grade, None).await?;
    let sel = cat::select(&pool, start_theta, prior_sd, None, seed, 1)
        .ok_or_else(|| ApiError::validation("student_id", "The item bank has no items for this student's grade."))?;
    let selj = serde_json::to_value(&sel)?;
    let id = sqlx::query_scalar!(
        r#"INSERT INTO test_sessions (student_id, kind, window_id, grade, prior_mean, prior_sd, prior_source, start_theta,
                                      se_target, min_items, max_items, selection_seed, next_seq, current_item_id,
                                      current_selection, created_by)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, 1, $13, $14, $15)
           ON CONFLICT (student_id, kind) WHERE status = 'in_progress' DO NOTHING
           RETURNING id"#,
        body.student_id,
        kind.as_str(),
        window_id,
        grade,
        prior_mean,
        prior_sd,
        prior_source,
        start_theta,
        cat::se_target(kind),
        min_items,
        max_items,
        seed,
        sel.item_id,
        selj,
        user.id
    )
    .fetch_optional(&mut *tx)
    .await?;
    let (status, sid) = match id {
        Some(id) => (StatusCode::CREATED, id),
        None => {
            let sid = sqlx::query_scalar!(
                "SELECT id FROM test_sessions WHERE student_id = $1 AND kind = $2 AND status = 'in_progress'",
                body.student_id,
                kind.as_str()
            )
            .fetch_one(&mut *tx)
            .await?;
            (StatusCode::OK, sid)
        }
    };
    let s = load_sess(&mut tx, &user, sid, false).await?;
    let state = state_of(&mut tx, &s, None).await?;
    tx.commit().await?;
    Ok((status, Json(state)))
}

// ------------------------------------------------------------------ #11 get

#[utoipa::path(get, path = "/api/v1/test-sessions/{sessionId}", operation_id = "getTestSession",
    params(("sessionId" = Uuid, Path)),
    responses((status = 200, body = SessionState), (status = "4XX", body = Problem)))]
pub async fn get_session(State(st): State<AppState>, user: CurrentUser, Path(id): Path<String>) -> ApiResult<Json<SessionState>> {
    let id = parse_uuid(&id)?;
    let mut conn = st.pool.acquire().await?;
    let s = load_sess(&mut conn, &user, id, false).await?;
    Ok(Json(state_of(&mut conn, &s, None).await?))
}

// ------------------------------------------------------------------ #12 submit

#[derive(Deserialize, utoipa::ToSchema)]
pub struct SubmitResponse {
    pub seq: i64,
    pub item_id: Uuid,
    pub choice_index: i64,
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct SubmitQuery {
    pub include: Option<String>,
}

fn not_active() -> ApiError {
    ApiError::conflict("session-not-active", "This test is not in progress", "This test has finished or was stopped.")
}

#[utoipa::path(post, path = "/api/v1/test-sessions/{sessionId}/responses", operation_id = "submitResponse",
    params(("sessionId" = Uuid, Path), SubmitQuery), request_body = SubmitResponse,
    responses((status = 200, body = SessionState), (status = 409, body = Problem), (status = 422, body = Problem), (status = "4XX", body = Problem)))]
pub async fn submit_response(
    State(st): State<AppState>,
    user: CurrentUser,
    Path(id): Path<String>,
    Query(q): Query<SubmitQuery>,
    ApiJson(body): ApiJson<SubmitResponse>,
) -> ApiResult<Json<SessionState>> {
    let id = parse_uuid(&id)?;
    let include_trace = match q.include.as_deref() {
        None | Some("") => false,
        Some("trace") => true,
        Some(_) => return Err(ApiError::validation("include", "Only include=trace is supported.")),
    };
    if !(0..=3).contains(&body.choice_index) {
        return Err(ApiError::validation("choice_index", "Choose one of the 4 answers."));
    }
    if body.seq < 1 || body.seq > i16::MAX as i64 {
        return Err(ApiError::validation("seq", "seq must be a positive integer."));
    }
    let (seq, choice) = (body.seq as i16, body.choice_index as i16);
    let mut tx = st.pool.begin().await?;
    let mut s = load_sess(&mut tx, &user, id, true).await?;
    if s.status != "in_progress" {
        return Err(not_active());
    }
    if s.answer_mode.as_deref() == Some("simulated") {
        return Err(ApiError::conflict("mode-conflict", "This is a simulated test", "A simulated test cannot take live answers."));
    }
    if seq == s.next_seq && Some(body.item_id) == s.current_item_id {
        if s.answer_mode.is_none() {
            sqlx::query!("UPDATE test_sessions SET answer_mode = 'live' WHERE id = $1", s.id).execute(&mut *tx).await?;
            s.answer_mode = Some("live".into());
        }
        let (mut answers, _) = answered(&mut tx, s.id).await?;
        let mut pool = None;
        let step = apply_answer(&mut tx, &mut s, choice, None, &mut answers, &mut pool).await?;
        let state = state_of(&mut tx, &s, include_trace.then(|| vec![step])).await?;
        tx.commit().await?;
        return Ok(Json(state));
    }
    if seq < s.next_seq {
        let prior = sqlx::query!("SELECT item_id, choice_index FROM responses WHERE session_id = $1 AND seq = $2", s.id, seq)
            .fetch_optional(&mut *tx)
            .await?;
        if let Some(p) = prior {
            if p.item_id == body.item_id && p.choice_index == choice {
                let steps = if include_trace {
                    Some(trace_steps(&mut tx, s.id).await?.into_iter().filter(|x| x.seq == seq).collect())
                } else {
                    None
                };
                let state = state_of(&mut tx, &s, steps).await?;
                tx.commit().await?;
                return Ok(Json(state));
            }
        }
    }
    Err(ApiError::conflict(
        "stale-submission",
        "Answer was for an old question",
        format!(
            "Expected seq {} for item {}; reload the session.",
            s.next_seq,
            s.current_item_id.map(|u| u.to_string()).unwrap_or_default()
        ),
    ))
}

// ------------------------------------------------------------------ #13 trace

#[derive(Serialize, utoipa::ToSchema)]
pub struct EngineSnapshot {
    pub prior_mean: f64,
    pub prior_sd: f64,
    pub prior_source: String,
    pub start_theta: f64,
    pub se_target: f64,
    pub min_items: i16,
    pub max_items: i16,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct StopInfo {
    pub reason: String,
    pub message: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct TraceResult {
    pub theta: f64,
    pub se: f64,
    pub cs: i32,
    pub cs_se: i32,
    pub percentile: Option<i32>,
    pub tier: Option<Tier>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Trace {
    pub session_id: Uuid,
    pub kind: TestKind,
    pub status: String,
    pub answer_mode: Option<String>,
    pub student: StudentRef,
    pub window_name: Option<String>,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub engine: EngineSnapshot,
    pub steps: Vec<TraceStep>,
    pub stop: Option<StopInfo>,
    pub result: Option<TraceResult>,
}

async fn trace_steps(conn: &mut PgConnection, session_id: Uuid) -> ApiResult<Vec<TraceStep>> {
    let rows = sqlx::query!(
        r#"SELECT r.seq, r.item_id, i.domain, i.b, r.choice_index, r.correct, r.theta_after, r.se_after, r.reason, r.sim_true_theta
           FROM responses r JOIN items i ON i.id = r.item_id WHERE r.session_id = $1 ORDER BY r.seq"#,
        session_id
    )
    .fetch_all(&mut *conn)
    .await?;
    rows.into_iter()
        .map(|r| {
            let sel: Selection = serde_json::from_value(r.reason)?;
            let domain = Domain::parse(&r.domain).unwrap_or(sel.target_domain);
            Ok(step_from(&sel, r.seq, r.b, r.choice_index, r.correct, r.theta_after, r.se_after, r.sim_true_theta, domain))
        })
        .collect()
}

#[utoipa::path(get, path = "/api/v1/test-sessions/{sessionId}/trace", operation_id = "getTestTrace",
    params(("sessionId" = Uuid, Path)),
    responses((status = 200, body = Trace), (status = "4XX", body = Problem)))]
pub async fn get_trace(State(st): State<AppState>, user: CurrentUser, Path(id): Path<String>) -> ApiResult<Json<Trace>> {
    let id = parse_uuid(&id)?;
    let mut conn = st.pool.acquire().await?;
    let s = load_sess(&mut conn, &user, id, false).await?;
    let extra = sqlx::query!(
        r#"SELECT t.prior_source, t.start_theta, t.created_at, t.completed_at, t.stop_reason, t.theta, t.se, t.cs, t.cs_se,
                  w.name AS "window_name?", st.first_name, st.last_name
           FROM test_sessions t JOIN students st ON st.id = t.student_id LEFT JOIN windows w ON w.id = t.window_id
           WHERE t.id = $1"#,
        id
    )
    .fetch_one(&mut *conn)
    .await?;
    let steps = trace_steps(&mut conn, id).await?;
    drop(conn);
    let n = steps.len() as i64;
    let (stop, result) = match (
        extra.stop_reason.as_deref().and_then(StopReason::parse),
        extra.theta,
        extra.se,
        extra.cs,
        extra.cs_se,
    ) {
        (Some(reason), Some(theta), Some(se), Some(cs), Some(cs_se)) if s.status == "completed" => {
            let (percentile, tier) = match s.window_id {
                Some(w) if s.kind == "screening" => {
                    let cuts = db::load_cuts(&st.pool).await?;
                    let (pr, tier) = db::session_norm(&st.pool, s.id, s.student_id, w, s.grade, cs, &cuts).await?;
                    (Some(pr), Some(tier))
                }
                _ => (None, None),
            };
            (
                Some(StopInfo { reason: reason.as_str().into(), message: cat::stop_message(reason, n, se, s.se_target, s.max_items) }),
                Some(TraceResult { theta, se, cs, cs_se, percentile, tier }),
            )
        }
        _ => (None, None),
    };
    Ok(Json(Trace {
        session_id: s.id,
        kind: TestKind::parse(&s.kind).unwrap_or(TestKind::Probe),
        status: s.status.clone(),
        answer_mode: s.answer_mode.clone(),
        student: StudentRef { id: s.student_id, first_name: extra.first_name, last_name: extra.last_name, grade: s.grade },
        window_name: extra.window_name,
        created_at: extra.created_at,
        completed_at: extra.completed_at,
        engine: EngineSnapshot {
            prior_mean: s.prior_mean,
            prior_sd: s.prior_sd,
            prior_source: extra.prior_source,
            start_theta: extra.start_theta,
            se_target: s.se_target,
            min_items: s.min_items,
            max_items: s.max_items,
        },
        steps,
        stop,
        result,
    }))
}

// ------------------------------------------------------------------ #14 simulate

#[derive(Deserialize, utoipa::ToSchema)]
pub struct SimulateRequest {
    pub true_theta: f64,
    pub mode: String,
    pub seed: Option<i64>,
}

#[utoipa::path(post, path = "/api/v1/test-sessions/{sessionId}/simulate", operation_id = "simulateTestSession",
    params(("sessionId" = Uuid, Path)), request_body = SimulateRequest,
    responses((status = 200, body = SessionState), (status = 409, body = Problem), (status = 422, body = Problem), (status = "4XX", body = Problem)))]
pub async fn simulate(
    State(st): State<AppState>,
    user: CurrentUser,
    Path(id): Path<String>,
    ApiJson(body): ApiJson<SimulateRequest>,
) -> ApiResult<Json<SessionState>> {
    let id = parse_uuid(&id)?;
    if !body.true_theta.is_finite() || !(-4.0..=4.0).contains(&body.true_theta) {
        return Err(ApiError::validation("true_theta", "True θ must be between -4 and 4."));
    }
    let run = match body.mode.as_str() {
        "step" => false,
        "run" => true,
        _ => return Err(ApiError::validation("mode", "Mode must be step or run.")),
    };
    if let Some(seed) = body.seed {
        if !(0..=2_147_483_647).contains(&seed) {
            return Err(ApiError::validation("seed", "Seed must be between 0 and 2147483647."));
        }
    }
    let pool_db: &PgPool = &st.pool;
    let mut tx = pool_db.begin().await?;
    let mut s = load_sess(&mut tx, &user, id, true).await?;
    if s.status != "in_progress" {
        return Err(not_active());
    }
    if s.answer_mode.as_deref() == Some("live") {
        return Err(ApiError::conflict("mode-conflict", "This test has live answers", "A test with live answers cannot be simulated."));
    }
    if s.answer_mode.is_none() {
        let sim_seed = body.seed.unwrap_or(s.selection_seed);
        sqlx::query!("UPDATE test_sessions SET answer_mode = 'simulated', sim_seed = $2 WHERE id = $1", s.id, sim_seed)
            .execute(&mut *tx)
            .await?;
        s.answer_mode = Some("simulated".into());
        s.sim_seed = Some(sim_seed);
    }
    let sim_seed = s.sim_seed.unwrap_or(s.selection_seed);
    let (mut answers, _) = answered(&mut tx, s.id).await?;
    let mut pool = None;
    let mut steps = Vec::new();
    while s.status == "in_progress" {
        let item_id = s.current_item_id.ok_or_else(|| ApiError::Internal("no pending item".into()))?;
        let item = sqlx::query!("SELECT b, answer_index FROM items WHERE id = $1", item_id).fetch_one(&mut *tx).await?;
        let (choice, _) = sim::answer(body.true_theta, item.b, item.answer_index, sim_seed, s.next_seq);
        steps.push(apply_answer(&mut tx, &mut s, choice, Some(body.true_theta), &mut answers, &mut pool).await?);
        if !run {
            break;
        }
    }
    let state = state_of(&mut tx, &s, Some(steps)).await?;
    tx.commit().await?;
    Ok(Json(state))
}
