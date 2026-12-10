//! Classes, enrollments, the live view, the heatmap, and simulator rows. Every teacher view is a
//! few set-based queries (no per-student round trips).

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::PgExecutor;

use crate::error::AppResult;

#[derive(Debug, Clone)]
pub struct ClassRow {
    pub id: i64,
    pub name: String,
    pub student_count: i64,
}

pub async fn of_teacher(db: impl PgExecutor<'_>, teacher_id: i64) -> AppResult<Vec<ClassRow>> {
    Ok(sqlx::query_as!(
        ClassRow,
        r#"SELECT c.id, c.name, count(e.student_id) AS "student_count!"
           FROM classes c LEFT JOIN enrollments e ON e.class_id = c.id
           WHERE c.teacher_id = $1 GROUP BY c.id ORDER BY c.name"#,
        teacher_id
    )
    .fetch_all(db)
    .await?)
}

/// The class if this teacher owns it.
pub async fn owned(db: impl PgExecutor<'_>, class_id: i64, teacher_id: i64) -> AppResult<Option<ClassRow>> {
    Ok(sqlx::query_as!(
        ClassRow,
        r#"SELECT c.id, c.name, (SELECT count(*) FROM enrollments e WHERE e.class_id = c.id) AS "student_count!"
           FROM classes c WHERE c.id = $1 AND c.teacher_id = $2"#,
        class_id,
        teacher_id
    )
    .fetch_optional(db)
    .await?)
}

/// Name of a student enrolled in the class.
pub async fn enrolled_name(db: impl PgExecutor<'_>, class_id: i64, student_id: i64) -> AppResult<Option<String>> {
    Ok(sqlx::query_scalar!(
        "SELECT u.name FROM enrollments e JOIN users u ON u.id = e.student_id WHERE e.class_id = $1 AND e.student_id = $2",
        class_id,
        student_id
    )
    .fetch_optional(db)
    .await?)
}

/// Name of a student enrolled in any class of this teacher.
pub async fn student_of_teacher(db: impl PgExecutor<'_>, teacher_id: i64, student_id: i64) -> AppResult<Option<String>> {
    Ok(sqlx::query_scalar!(
        "SELECT u.name FROM users u
         WHERE u.id = $2 AND EXISTS (SELECT 1 FROM enrollments e JOIN classes c ON c.id = e.class_id
                                     WHERE e.student_id = u.id AND c.teacher_id = $1)",
        teacher_id,
        student_id
    )
    .fetch_optional(db)
    .await?)
}

#[derive(Debug, Clone)]
pub struct LiveRow {
    pub student_id: i64,
    pub student_name: String,
    pub simulated: bool,
    pub problem_id: i64,
    pub workspace_id: i64,
    pub workspace_code: String,
    pub workspace_name: String,
    pub workspace_position: i32,
    pub equation_text: String,
    pub equation_display: String,
    pub solved: bool,
    pub steps_count: i32,
    pub errors_count: i32,
    pub bottom_out: bool,
    pub last_event_at: DateTime<Utc>,
}

/// Latest problem of every enrolled student active since `since` (one query, LATERAL on the
/// (user_id, last_event_at DESC) index).
pub async fn live(db: impl PgExecutor<'_>, class_id: i64, since: DateTime<Utc>) -> AppResult<Vec<LiveRow>> {
    Ok(sqlx::query_as!(
        LiveRow,
        r#"SELECT u.id AS student_id, u.name AS student_name, u.is_simulated AS simulated,
                  p.id AS "problem_id!", w.id AS workspace_id, w.code AS workspace_code, w.name AS workspace_name,
                  w.position AS workspace_position, p.equation_text AS "equation_text!",
                  p.equation_display AS "equation_display!", (p.solved_at IS NOT NULL) AS "solved!",
                  p.steps_count AS "steps_count!", p.errors_count AS "errors_count!", p.bottom_out AS "bottom_out!",
                  p.last_event_at AS "last_event_at!"
           FROM enrollments e
           JOIN users u ON u.id = e.student_id
           JOIN LATERAL (SELECT * FROM problems p WHERE p.user_id = u.id ORDER BY p.last_event_at DESC LIMIT 1) p ON true
           JOIN workspaces w ON w.id = p.workspace_id
           WHERE e.class_id = $1 AND p.last_event_at >= $2"#,
        class_id,
        since
    )
    .fetch_all(db)
    .await?)
}

#[derive(Debug, Clone)]
pub struct StudentRow {
    pub id: i64,
    pub name: String,
    pub simulated: bool,
}

pub async fn students(db: impl PgExecutor<'_>, class_id: i64) -> AppResult<Vec<StudentRow>> {
    Ok(sqlx::query_as!(
        StudentRow,
        "SELECT u.id, u.name, u.is_simulated AS simulated FROM enrollments e JOIN users u ON u.id = e.student_id
         WHERE e.class_id = $1 ORDER BY u.name, u.id",
        class_id
    )
    .fetch_all(db)
    .await?)
}

/// (user_id, skill_id, p_l) for every enrolled student.
pub async fn mastery(db: impl PgExecutor<'_>, class_id: i64) -> AppResult<Vec<(i64, i64, f64)>> {
    let rows = sqlx::query!(
        "SELECT m.user_id, m.skill_id, m.p_l FROM mastery m JOIN enrollments e ON e.student_id = m.user_id
         WHERE e.class_id = $1",
        class_id
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.user_id, r.skill_id, r.p_l)).collect())
}

// ------------------------------------------------------------------ simulator

#[derive(Debug, Clone)]
pub struct SimRow {
    pub class_id: i64,
    pub seed: i64,
    pub ticks: i64,
    pub running: bool,
    pub started_at: Option<DateTime<Utc>>,
    pub students: i64,
}

/// Create the simulator row of a class on first use (seed derived from the class id).
pub async fn ensure_simulator(db: impl PgExecutor<'_>, class_id: i64) -> AppResult<()> {
    sqlx::query!(
        "INSERT INTO class_simulators (class_id, seed) VALUES ($1::int8, 20261209 + $1::int8) ON CONFLICT (class_id) DO NOTHING",
        class_id
    )
    .execute(db)
    .await?;
    Ok(())
}

pub async fn simulator(db: impl PgExecutor<'_>, class_id: i64) -> AppResult<Option<SimRow>> {
    Ok(sqlx::query_as!(
        SimRow,
        r#"SELECT s.class_id, s.seed, s.ticks, s.running, s.started_at,
                  (SELECT count(*) FROM sim_students st WHERE st.class_id = s.class_id) AS "students!"
           FROM class_simulators s WHERE s.class_id = $1"#,
        class_id
    )
    .fetch_optional(db)
    .await?)
}

pub async fn set_running(db: impl PgExecutor<'_>, class_id: i64, running: bool) -> AppResult<()> {
    sqlx::query!(
        "UPDATE class_simulators SET running = $2, started_at = CASE WHEN $2 THEN now() ELSE NULL END, updated_at = now()
         WHERE class_id = $1",
        class_id,
        running
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Mark the simulator running if it is not; true when this call made the transition (only then
/// is a task spawned, so two replicas never run the same class).
pub async fn try_start(db: impl PgExecutor<'_>, class_id: i64) -> AppResult<bool> {
    let r = sqlx::query!(
        "UPDATE class_simulators SET running = true, started_at = now(), updated_at = now()
         WHERE class_id = $1 AND NOT running",
        class_id
    )
    .execute(db)
    .await?;
    Ok(r.rows_affected() == 1)
}

/// Desired state as stored; a task checks it every tick (a stop on any replica reaches it).
pub async fn is_running(db: impl PgExecutor<'_>, class_id: i64) -> AppResult<bool> {
    Ok(sqlx::query_scalar!("SELECT running FROM class_simulators WHERE class_id = $1", class_id)
        .fetch_optional(db)
        .await?
        .unwrap_or(false))
}

pub async fn set_ticks(db: impl PgExecutor<'_>, class_id: i64, ticks: i64) -> AppResult<()> {
    sqlx::query!("UPDATE class_simulators SET ticks = $2, updated_at = now() WHERE class_id = $1", class_id, ticks)
        .execute(db)
        .await?;
    Ok(())
}

/// Boot and graceful shutdown: no simulator task survives the process.
pub async fn reset_running(db: impl PgExecutor<'_>) -> AppResult<u64> {
    let r = sqlx::query!("UPDATE class_simulators SET running = false, started_at = NULL WHERE running")
        .execute(db)
        .await?;
    Ok(r.rows_affected())
}

#[derive(Debug, Clone)]
pub struct SimStudentRow {
    pub user_id: i64,
    pub hidden: Value,
    pub pace: f32,
    pub problem_id: Option<i64>,
    pub workspace_position: Option<i32>,
    pub solved: Option<bool>,
    pub current_line: Option<String>,
    pub solution_num: Option<i64>,
    pub solution_den: Option<i64>,
    pub next_line_no: Option<i32>,
    pub errors_on_line: i64,
    pub hints_on_line: i32,
    pub events_on_line: i64,
}

/// Simulated students of a class with their latest problem and current-line counters.
pub async fn sim_students(db: impl PgExecutor<'_>, class_id: i64) -> AppResult<Vec<SimStudentRow>> {
    Ok(sqlx::query_as!(
        SimStudentRow,
        r#"SELECT s.user_id, s.hidden, s.pace, p.id AS "problem_id?", w.position AS "workspace_position?",
                  (p.solved_at IS NOT NULL) AS "solved?", p.current_line AS "current_line?",
                  p.solution_num AS "solution_num?", p.solution_den AS "solution_den?", p.next_line_no AS "next_line_no?",
                  COALESCE(l.errors, 0) AS "errors_on_line!", COALESCE(l.hints, 0) AS "hints_on_line!",
                  COALESCE(l.events, 0) AS "events_on_line!"
           FROM sim_students s
           LEFT JOIN LATERAL (SELECT * FROM problems p WHERE p.user_id = s.user_id
                              ORDER BY p.last_event_at DESC LIMIT 1) p ON true
           LEFT JOIN workspaces w ON w.id = p.workspace_id
           LEFT JOIN LATERAL (
               SELECT count(*) FILTER (WHERE ev.verdict = 'rejected' AND ev.reason <> 'no_progress') AS errors,
                      COALESCE(max(ev.hint_level), 0)::int4 AS hints, count(*) AS events
               FROM step_events ev WHERE ev.problem_id = p.id AND ev.line_no = p.next_line_no
           ) l ON true
           WHERE s.class_id = $1 ORDER BY s.user_id"#,
        class_id
    )
    .fetch_all(db)
    .await?)
}

/// (user_id, workspace position, solved count) for the simulated students of a class.
pub async fn sim_solved_counts(db: impl PgExecutor<'_>, class_id: i64) -> AppResult<Vec<(i64, i32, i64)>> {
    let rows = sqlx::query!(
        r#"SELECT p.user_id, w.position, count(*) AS "n!"
           FROM sim_students s JOIN problems p ON p.user_id = s.user_id JOIN workspaces w ON w.id = p.workspace_id
           WHERE s.class_id = $1 AND p.solved_at IS NOT NULL GROUP BY p.user_id, w.position"#,
        class_id
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.user_id, r.position, r.n)).collect())
}

/// Persist the hidden states of many simulated students in one statement.
pub async fn save_hidden(db: impl PgExecutor<'_>, user_ids: &[i64], hidden: &[String]) -> AppResult<()> {
    sqlx::query!(
        "UPDATE sim_students s SET hidden = v.hidden::jsonb
         FROM UNNEST($1::int8[], $2::text[]) AS v (user_id, hidden) WHERE s.user_id = v.user_id",
        user_ids,
        hidden
    )
    .execute(db)
    .await?;
    Ok(())
}
