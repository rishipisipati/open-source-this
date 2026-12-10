//! Student solver endpoints: meta, parse preview, workspaces, problems, steps, hints.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::Utc;

use super::{path_id, ApiJson, AppState, Student};
use crate::domain::check::prepare;
use crate::domain::expr::MAX_INPUT_CHARS;
use crate::error::{AppError, AppResult};
use crate::model::{
    CurrentProblemRef, EquationDto, HintRequest, HintResult, Meta, ParseErrorDto, ParseRequest, ParseResult, StepResult,
    StepSubmit, WorkspaceDetail, WorkspaceList, WorkspaceRef, WorkspaceSummary,
};
use crate::service;
use crate::store::{catalog, problems};

pub async fn meta(State(st): State<AppState>) -> Json<Meta> {
    Json(Meta { demo: st.cfg.seed_demo, version: env!("CARGO_PKG_VERSION").into() })
}

fn check_text(text: &str) -> AppResult<()> {
    if text.chars().count() > MAX_INPUT_CHARS {
        return Err(AppError::field("text", format!("Use at most {MAX_INPUT_CHARS} characters.")));
    }
    Ok(())
}

/// Live preview: 200 with ok true/false; never a solution.
pub async fn parse(_me: super::auth::CurrentUser, ApiJson(body): ApiJson<ParseRequest>) -> AppResult<Json<ParseResult>> {
    check_text(&body.text)?;
    Ok(Json(match prepare(&body.text) {
        Ok(p) => ParseResult { ok: true, display: Some(p.display()), error: None },
        Err(e) => ParseResult { ok: false, display: None, error: Some(ParseErrorDto { message: e.message, position: e.position }) },
    }))
}

fn ws_ref(w: &catalog::WorkspaceRow) -> WorkspaceRef {
    WorkspaceRef { id: w.id, code: w.code.clone(), name: w.name.clone(), position: w.position }
}

pub async fn list_workspaces(State(st): State<AppState>, Student(me): Student) -> AppResult<Json<WorkspaceList>> {
    let mut conn = st.pool.acquire().await?;
    let wss = catalog::workspaces(&mut *conn).await?;
    let ws_skills = catalog::workspace_skills(&mut *conn).await?;
    let skills = catalog::skills(&mut *conn).await?;
    let rows = catalog::mastery_of(&mut *conn, me.user.id).await?;
    let started = problems::started_workspaces(&mut *conn, me.user.id).await?;
    let current = problems::current_open(&mut *conn, me.user.id).await?;
    let (p, n) = service::p_l_table(&skills, &rows);
    let workspaces = wss
        .iter()
        .map(|w| {
            let ids: Vec<i64> = ws_skills.iter().filter(|(ws, _)| *ws == w.id).map(|(_, s)| *s).collect();
            let skills = service::skill_masteries(&ids, &p, &n);
            let status = service::workspace_status(&skills, started.contains(&w.id));
            WorkspaceSummary { workspace: ws_ref(w), status, skills }
        })
        .collect();
    let current = current.map(|c| CurrentProblemRef {
        problem_id: c.id,
        workspace_id: c.workspace_id,
        workspace_name: wss.iter().find(|w| w.id == c.workspace_id).map(|w| w.name.clone()).unwrap_or_default(),
        equation: EquationDto { text: c.equation_text, display: c.equation_display },
    });
    Ok(Json(WorkspaceList { current, workspaces }))
}

pub async fn get_workspace(
    State(st): State<AppState>,
    Student(me): Student,
    Path(raw): Path<String>,
) -> AppResult<Json<WorkspaceDetail>> {
    let ws_id = path_id(&raw, "Workspace")?;
    let mut conn = st.pool.acquire().await?;
    let wss = catalog::workspaces(&mut *conn).await?;
    let w = wss.iter().find(|w| w.id == ws_id).ok_or_else(|| AppError::NotFound(format!("Workspace {ws_id} does not exist.")))?;
    let ids: Vec<i64> =
        catalog::workspace_skills(&mut *conn).await?.into_iter().filter(|(ws, _)| *ws == ws_id).map(|(_, s)| s).collect();
    let skills = catalog::skills(&mut *conn).await?;
    let rows = catalog::mastery_of(&mut *conn, me.user.id).await?;
    let (p, n) = service::p_l_table(&skills, &rows);
    let skill_rail = service::skill_masteries(&ids, &p, &n);
    let latest = problems::latest_in_workspace(&mut *conn, me.user.id, ws_id).await?;
    let status = service::workspace_status(&skill_rail, latest.is_some());
    let problem = match latest {
        Some(row) => Some(service::problem_state(&mut conn, &row).await?),
        None => None,
    };
    Ok(Json(WorkspaceDetail { workspace: ws_ref(w), status, skills: skill_rail, problem }))
}

fn random_seed() -> AppResult<u64> {
    let mut b = [0u8; 8];
    getrandom::getrandom(&mut b).map_err(AppError::internal)?;
    Ok(u64::from_le_bytes(b) >> 1)
}

pub async fn next_problem(State(st): State<AppState>, Student(me): Student, Path(raw): Path<String>) -> AppResult<Response> {
    let ws_id = path_id(&raw, "Workspace")?;
    let mut tx = st.pool.begin().await?;
    if !catalog::workspaces(&mut *tx).await?.iter().any(|w| w.id == ws_id) {
        return Err(AppError::NotFound(format!("Workspace {ws_id} does not exist.")));
    }
    let started = service::start_problem(&mut tx, me.user.id, ws_id, random_seed()?, Utc::now()).await;
    let (row, created) = match started {
        Ok(v) => v,
        // A concurrent "Start" won the unique index: return the problem it created.
        Err(AppError::Conflict { slug: "duplicate", .. }) => {
            drop(tx);
            tx = st.pool.begin().await?;
            let open = problems::open_in_workspace(&mut *tx, me.user.id, ws_id).await?;
            (open.ok_or_else(|| AppError::internal("open problem vanished"))?, false)
        }
        Err(e) => return Err(e),
    };
    let state = service::problem_state(&mut tx, &row).await?;
    tx.commit().await?;
    let status = if created { StatusCode::CREATED } else { StatusCode::OK };
    Ok((status, Json(state)).into_response())
}

pub async fn submit_step(
    State(st): State<AppState>,
    Student(me): Student,
    Path(raw): Path<String>,
    ApiJson(body): ApiJson<StepSubmit>,
) -> AppResult<Json<StepResult>> {
    let id = path_id(&raw, "Problem")?;
    if body.text.trim().is_empty() {
        return Err(AppError::field("text", "Type the next line, for example x = 5."));
    }
    check_text(&body.text)?;
    if body.line_no < 1 {
        return Err(AppError::field("line_no", "Line numbers start at 1."));
    }
    let mut tx = st.pool.begin().await?;
    let res = service::submit_step(&mut tx, me.user.id, id, body.line_no, &body.text, Utc::now()).await?;
    tx.commit().await?;
    Ok(Json(res))
}

pub async fn request_hint(
    State(st): State<AppState>,
    Student(me): Student,
    Path(raw): Path<String>,
    ApiJson(body): ApiJson<HintRequest>,
) -> AppResult<Json<HintResult>> {
    let id = path_id(&raw, "Problem")?;
    let level = i32::try_from(body.level).ok().filter(|l| (1..=service::HINT_LEVELS).contains(l));
    let Some(level) = level else {
        return Err(AppError::field("level", "Ask for hint level 1, 2 or 3."));
    };
    let mut tx = st.pool.begin().await?;
    let res = service::request_hint(&mut tx, me.user.id, id, level, Utc::now()).await?;
    tx.commit().await?;
    Ok(Json(res))
}
