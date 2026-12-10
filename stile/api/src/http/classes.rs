//! Teacher class endpoints: class list, live view, student step log, simulator control.

use axum::extract::{Path, State};
use axum::Json;
use chrono::Utc;

use super::{path_id, ApiJson, AppState, Params, Teacher};
use crate::domain::live::{flag, Flag, ACTIVE_WINDOW_SECONDS, IDLE_AFTER_SECONDS};
use crate::domain::simulator::TICK_MS;
use crate::domain::skills::StepKind;
use crate::error::{AppError, AppResult};
use crate::model::{
    ClassLive, ClassSummary, EquationDto, LiveCard, LiveCounts, SimulatorStatus, SimulatorUpdate, StepLogEntry,
    StudentRef, StudentStepLog, WorkspaceRef,
};
use crate::store::classes::{self, ClassRow};
use crate::store::problems;

fn summary(c: ClassRow) -> ClassSummary {
    ClassSummary { id: c.id, name: c.name, student_count: c.student_count }
}

async fn owned_class(st: &AppState, raw: &str, teacher_id: i64) -> AppResult<ClassRow> {
    let class_id = path_id(raw, "Class")?;
    classes::owned(&st.pool, class_id, teacher_id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Class {class_id} does not exist.")))
}

pub async fn list(State(st): State<AppState>, Teacher(me): Teacher) -> AppResult<Json<Vec<ClassSummary>>> {
    Ok(Json(classes::of_teacher(&st.pool, me.user.id).await?.into_iter().map(summary).collect()))
}

pub async fn live(State(st): State<AppState>, Teacher(me): Teacher, Path(raw): Path<String>) -> AppResult<Json<ClassLive>> {
    let class = owned_class(&st, &raw, me.user.id).await?;
    let now = Utc::now();
    let rows = classes::live(&st.pool, class.id, now - chrono::Duration::seconds(ACTIVE_WINDOW_SECONDS)).await?;
    let mut cards: Vec<LiveCard> = rows
        .into_iter()
        .map(|r| {
            let idle_seconds = (now - r.last_event_at).num_seconds().max(0);
            let f = flag(r.solved, r.errors_count, r.bottom_out, idle_seconds);
            LiveCard {
                student: StudentRef { id: r.student_id, name: r.student_name },
                simulated: r.simulated,
                workspace: WorkspaceRef {
                    id: r.workspace_id,
                    code: r.workspace_code,
                    name: r.workspace_name,
                    position: r.workspace_position,
                },
                problem_id: r.problem_id,
                equation: EquationDto { text: r.equation_text, display: r.equation_display },
                solved: r.solved,
                steps: r.steps_count,
                errors: r.errors_count,
                flag: f.code(),
                idle_seconds,
                last_event_at: r.last_event_at,
            }
        })
        .collect();
    // Flagged first, then by name.
    cards.sort_by(|a, b| {
        (a.flag == Flag::None.code()).cmp(&(b.flag == Flag::None.code())).then(a.student.name.cmp(&b.student.name))
    });
    let counts = LiveCounts {
        all: cards.len() as i64,
        struggling: cards.iter().filter(|c| c.flag == Flag::Struggling.code()).count() as i64,
        idle: cards.iter().filter(|c| c.flag == Flag::Idle.code()).count() as i64,
    };
    Ok(Json(ClassLive {
        class: summary(class),
        generated_at: now,
        active_window_seconds: ACTIVE_WINDOW_SECONDS,
        idle_after_seconds: IDLE_AFTER_SECONDS,
        counts,
        cards,
    }))
}

pub async fn student_steps(
    State(st): State<AppState>,
    Teacher(me): Teacher,
    Path((raw_class, raw_student)): Path<(String, String)>,
    Params(q): Params,
) -> AppResult<Json<StudentStepLog>> {
    let class = owned_class(&st, &raw_class, me.user.id).await?;
    let student_id = path_id(&raw_student, "Student")?;
    let name = classes::enrolled_name(&st.pool, class.id, student_id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Student {student_id} is not in this class.")))?;
    // The contract has no 422 here: out-of-range or malformed limits are clamped to 1..200.
    let limit = q.get("limit").and_then(|v| v.parse::<i64>().ok()).unwrap_or(50).clamp(1, 200);
    let items = problems::recent_of_user(&st.pool, student_id, limit)
        .await?
        .into_iter()
        .map(|e| {
            let hint = e.kind == "hint";
            StepLogEntry {
                id: e.id,
                at: e.created_at,
                problem_id: e.problem_id,
                display: if hint { e.hint_text.clone().unwrap_or_default() } else { e.display.clone().unwrap_or_default() },
                kind: e.kind,
                line_no: e.line_no,
                verdict: e.verdict,
                step_name: e.step_kind.as_deref().and_then(StepKind::from_code).map(|k| k.name().to_string()),
                reason: e.reason,
                message: e.message,
                explain_text: e.explain.as_ref().and_then(|x| x.get("text")).and_then(|t| t.as_str()).map(str::to_string),
                hint_level: e.hint_level.map(i32::from),
            }
        })
        .collect();
    Ok(Json(StudentStepLog { student: StudentRef { id: student_id, name }, items }))
}

async fn sim_status(st: &AppState, class_id: i64) -> AppResult<SimulatorStatus> {
    classes::ensure_simulator(&st.pool, class_id).await?;
    let s = classes::simulator(&st.pool, class_id).await?.ok_or_else(|| AppError::internal("simulator row missing"))?;
    Ok(SimulatorStatus {
        class_id,
        running: s.running,
        seed: s.seed,
        ticks: s.ticks,
        tick_ms: TICK_MS as i64,
        simulated_students: s.students,
        started_at: s.started_at,
    })
}

pub async fn get_simulator(
    State(st): State<AppState>,
    Teacher(me): Teacher,
    Path(raw): Path<String>,
) -> AppResult<Json<SimulatorStatus>> {
    let class = owned_class(&st, &raw, me.user.id).await?;
    Ok(Json(sim_status(&st, class.id).await?))
}

pub async fn set_simulator(
    State(st): State<AppState>,
    Teacher(me): Teacher,
    Path(raw): Path<String>,
    ApiJson(body): ApiJson<SimulatorUpdate>,
) -> AppResult<Json<SimulatorStatus>> {
    let class = owned_class(&st, &raw, me.user.id).await?;
    let status = sim_status(&st, class.id).await?;
    if body.running {
        if status.simulated_students == 0 {
            return Err(AppError::conflict(
                "no-simulated-students",
                "No simulated students",
                "This class has no simulated students, so there is nothing to simulate.",
            ));
        }
        // Spawn only on the transition to running: idempotent, and with several API replicas
        // only one of them runs the class (every task re-reads the flag each tick).
        if classes::try_start(&st.pool, class.id).await? {
            st.sims.start(st.pool.clone(), class.id).await;
        }
    } else {
        classes::set_running(&st.pool, class.id, false).await?;
        st.sims.stop(class.id).await;
    }
    Ok(Json(sim_status(&st, class.id).await?))
}
