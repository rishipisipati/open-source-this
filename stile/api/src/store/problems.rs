//! Problems (one generated instance per student attempt) and the append-only step_events log.

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::PgExecutor;

use crate::error::AppResult;

#[derive(Debug, Clone)]
pub struct ProblemRow {
    pub id: i64,
    pub user_id: i64,
    pub workspace_id: i64,
    pub template_id: Option<i64>,
    pub seed: i64,
    pub equation_text: String,
    pub equation_display: String,
    pub solution_num: i64,
    pub solution_den: i64,
    pub selection_reason: String,
    pub started_at: DateTime<Utc>,
    pub solved_at: Option<DateTime<Utc>>,
    pub current_line: String,
    pub next_line_no: i32,
    pub steps_count: i32,
    pub errors_count: i32,
    pub bottom_out: bool,
    pub last_event_at: DateTime<Utc>,
}

/// The student's own problem, row-locked for the step/hint transaction.
pub async fn lock_own(db: impl PgExecutor<'_>, id: i64, user_id: i64) -> AppResult<Option<ProblemRow>> {
    Ok(sqlx::query_as!(ProblemRow, "SELECT * FROM problems WHERE id = $1 AND user_id = $2 FOR UPDATE", id, user_id)
        .fetch_optional(db)
        .await?)
}

/// My unsolved problem in a workspace (at most one, unique index).
pub async fn open_in_workspace(db: impl PgExecutor<'_>, user_id: i64, ws: i64) -> AppResult<Option<ProblemRow>> {
    Ok(sqlx::query_as!(
        ProblemRow,
        "SELECT * FROM problems WHERE user_id = $1 AND workspace_id = $2 AND solved_at IS NULL",
        user_id,
        ws
    )
    .fetch_optional(db)
    .await?)
}

/// My latest problem in a workspace (solver load).
pub async fn latest_in_workspace(db: impl PgExecutor<'_>, user_id: i64, ws: i64) -> AppResult<Option<ProblemRow>> {
    Ok(sqlx::query_as!(
        ProblemRow,
        "SELECT * FROM problems WHERE user_id = $1 AND workspace_id = $2 ORDER BY started_at DESC, id DESC LIMIT 1",
        user_id,
        ws
    )
    .fetch_optional(db)
    .await?)
}

/// Most recently active unsolved problem (Continue card).
pub async fn current_open(db: impl PgExecutor<'_>, user_id: i64) -> AppResult<Option<ProblemRow>> {
    Ok(sqlx::query_as!(
        ProblemRow,
        "SELECT * FROM problems WHERE user_id = $1 AND solved_at IS NULL ORDER BY last_event_at DESC LIMIT 1",
        user_id
    )
    .fetch_optional(db)
    .await?)
}

/// Workspaces in which I have started at least one problem.
pub async fn started_workspaces(db: impl PgExecutor<'_>, user_id: i64) -> AppResult<Vec<i64>> {
    Ok(sqlx::query_scalar!("SELECT DISTINCT workspace_id FROM problems WHERE user_id = $1", user_id)
        .fetch_all(db)
        .await?)
}

/// (template_id, unix seconds of my latest problem from it) within a workspace.
pub async fn template_last_seen(db: impl PgExecutor<'_>, user_id: i64, ws: i64) -> AppResult<Vec<(i64, i64)>> {
    let rows = sqlx::query!(
        r#"SELECT template_id AS "template_id!", EXTRACT(EPOCH FROM max(started_at))::int8 AS "seen!"
           FROM problems WHERE user_id = $1 AND workspace_id = $2 AND template_id IS NOT NULL
           GROUP BY template_id"#,
        user_id,
        ws
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.template_id, r.seen)).collect())
}

pub struct NewProblem<'a> {
    pub user_id: i64,
    pub workspace_id: i64,
    pub template_id: i64,
    pub seed: i64,
    pub text: &'a str,
    pub display: &'a str,
    pub solution_num: i64,
    pub solution_den: i64,
    pub reason: &'a str,
    pub at: DateTime<Utc>,
}

pub async fn insert(db: impl PgExecutor<'_>, p: &NewProblem<'_>) -> AppResult<ProblemRow> {
    Ok(sqlx::query_as!(
        ProblemRow,
        "INSERT INTO problems (user_id, workspace_id, template_id, seed, equation_text, equation_display,
                               solution_num, solution_den, selection_reason, started_at, current_line, last_event_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $5, $10)
         RETURNING *",
        p.user_id,
        p.workspace_id,
        p.template_id,
        p.seed,
        p.text,
        p.display,
        p.solution_num,
        p.solution_den,
        p.reason,
        p.at
    )
    .fetch_one(db)
    .await?)
}

/// Counters written in the same transaction as the event.
pub struct ProblemUpdate<'a> {
    pub id: i64,
    pub current_line: &'a str,
    pub next_line_no: i32,
    pub steps_inc: i32,
    pub errors_inc: i32,
    pub bottom_out: bool,
    pub solved_at: Option<DateTime<Utc>>,
    pub at: DateTime<Utc>,
}

pub async fn update_after_event(db: impl PgExecutor<'_>, u: &ProblemUpdate<'_>) -> AppResult<()> {
    sqlx::query!(
        "UPDATE problems SET current_line = $2, next_line_no = $3, steps_count = steps_count + $4,
             errors_count = errors_count + $5, bottom_out = bottom_out OR $6, solved_at = COALESCE(solved_at, $7),
             last_event_at = $8
         WHERE id = $1",
        u.id,
        u.current_line,
        u.next_line_no,
        u.steps_inc,
        u.errors_inc,
        u.bottom_out,
        u.solved_at,
        u.at
    )
    .execute(db)
    .await?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct EventRow {
    pub id: i64,
    pub problem_id: i64,
    pub kind: String,
    pub line_no: i32,
    pub input: Option<String>,
    pub display: Option<String>,
    pub verdict: Option<String>,
    pub step_kind: Option<String>,
    pub skill_id: Option<i64>,
    pub reason: Option<String>,
    pub message: Option<String>,
    pub explain: Option<Value>,
    pub hint_level: Option<i16>,
    pub hint_text: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// A problem's transcript in order.
pub async fn events(db: impl PgExecutor<'_>, problem_id: i64) -> AppResult<Vec<EventRow>> {
    Ok(sqlx::query_as!(
        EventRow,
        "SELECT id, problem_id, kind, line_no, input, display, verdict, step_kind, skill_id, reason, message, explain,
                hint_level, hint_text, created_at
         FROM step_events WHERE problem_id = $1 ORDER BY id",
        problem_id
    )
    .fetch_all(db)
    .await?)
}

/// A student's recent events, newest first (Class live drawer).
pub async fn recent_of_user(db: impl PgExecutor<'_>, user_id: i64, limit: i64) -> AppResult<Vec<EventRow>> {
    Ok(sqlx::query_as!(
        EventRow,
        "SELECT id, problem_id, kind, line_no, input, display, verdict, step_kind, skill_id, reason, message, explain,
                hint_level, hint_text, created_at
         FROM step_events WHERE user_id = $1 ORDER BY id DESC LIMIT $2",
        user_id,
        limit
    )
    .fetch_all(db)
    .await?)
}

/// Events already on this line: (any event, hint levels shown with their text).
pub async fn line_state(db: impl PgExecutor<'_>, problem_id: i64, line_no: i32) -> AppResult<(bool, Vec<(i16, String)>)> {
    let rows = sqlx::query!(
        "SELECT kind, hint_level, hint_text FROM step_events WHERE problem_id = $1 AND line_no = $2 ORDER BY id",
        problem_id,
        line_no
    )
    .fetch_all(db)
    .await?;
    let any = !rows.is_empty();
    let hints = rows
        .into_iter()
        .filter(|r| r.kind == "hint")
        .filter_map(|r| Some((r.hint_level?, r.hint_text?)))
        .collect();
    Ok((any, hints))
}

#[derive(Debug, Clone, Default)]
pub struct NewEvent {
    pub problem_id: i64,
    pub user_id: i64,
    pub kind: &'static str,
    pub line_no: i32,
    pub input: Option<String>,
    pub display: Option<String>,
    pub verdict: Option<&'static str>,
    pub step_kind: Option<&'static str>,
    pub skill_id: Option<i64>,
    pub reason: Option<&'static str>,
    pub message: Option<String>,
    pub explain: Option<Value>,
    pub hint_level: Option<i16>,
    pub hint_text: Option<String>,
    pub obs_skill_id: Option<i64>,
    pub obs_correct: Option<bool>,
    pub created_at: DateTime<Utc>,
}

pub async fn insert_event(db: impl PgExecutor<'_>, e: &NewEvent) -> AppResult<i64> {
    Ok(sqlx::query_scalar!(
        "INSERT INTO step_events (problem_id, user_id, kind, line_no, input, display, verdict, step_kind, skill_id,
                                  reason, message, explain, hint_level, hint_text, obs_skill_id, obs_correct, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17)
         RETURNING id",
        e.problem_id,
        e.user_id,
        e.kind,
        e.line_no,
        e.input,
        e.display,
        e.verdict,
        e.step_kind,
        e.skill_id,
        e.reason,
        e.message,
        e.explain,
        e.hint_level,
        e.hint_text,
        e.obs_skill_id,
        e.obs_correct,
        e.created_at
    )
    .fetch_one(db)
    .await?)
}
