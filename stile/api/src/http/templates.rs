//! Problem template authoring: list, create, replace, delete, live preview.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;

use super::{path_id, ApiJson, AppState, Teacher};
use crate::domain::generator::{self, Instance, ParamSpec, Spec, SpecError};
use crate::domain::skills::SkillCode;
use crate::error::{AppError, AppResult};
use crate::model::{
    EquationDto, IdealStepDto, IntRange, PreviewError, PreviewInstance, PreviewRequest, PreviewResult, SkillRef, Template,
    TemplateInput, TemplateList, TemplateParam, TemplateWorkspace, WorkspaceRef,
};
use crate::service;
use crate::store::catalog;
use crate::store::templates::{self, TemplateRow, TemplateWrite};

fn to_dto(t: TemplateRow) -> AppResult<Template> {
    let params: Vec<TemplateParam> = serde_json::from_value(t.params).map_err(AppError::internal)?;
    Ok(Template {
        id: t.id,
        workspace_id: t.workspace_id,
        pattern: t.pattern,
        params,
        derived: t.derived,
        solution: IntRange { min: t.solution_min.into(), max: t.solution_max.into() },
        skills: t.skill_ids.iter().filter_map(|id| service::skill_ref_id(*id)).collect(),
        problem_count: t.problem_count,
        updated_at: t.updated_at,
    })
}

fn spec_of(input: &TemplateInput) -> Spec {
    Spec {
        pattern: input.pattern.clone(),
        params: input
            .params
            .iter()
            .map(|p| ParamSpec { name: p.name.clone(), min: p.min, max: p.max, nonzero: p.nonzero })
            .collect(),
        derived: input.derived.clone(),
        solution_min: input.solution.min,
        solution_max: input.solution.max,
    }
}

/// Validate a draft: the workspace must exist, then the engine generates 5 instances.
async fn validate(st: &AppState, input: &TemplateInput) -> AppResult<Result<Vec<Instance>, SpecError>> {
    let wss = catalog::workspaces(&st.pool).await?;
    if !wss.iter().any(|w| w.id == input.workspace_id) {
        return Ok(Err(SpecError { field: "workspace_id", message: "Choose one of the four workspaces.".into(), position: None }));
    }
    Ok(generator::preview(&spec_of(input), 1))
}

pub async fn list(State(st): State<AppState>, Teacher(_me): Teacher) -> AppResult<Json<TemplateList>> {
    let wss = catalog::workspaces(&st.pool).await?;
    let mut all = templates::all(&st.pool).await?;
    let mut out = Vec::with_capacity(wss.len());
    for w in wss {
        let mine: Vec<TemplateRow> = all.iter().filter(|t| t.workspace_id == w.id).cloned().collect();
        all.retain(|t| t.workspace_id != w.id);
        out.push(TemplateWorkspace {
            workspace: WorkspaceRef { id: w.id, code: w.code, name: w.name, position: w.position },
            templates: mine.into_iter().map(to_dto).collect::<AppResult<Vec<_>>>()?,
        });
    }
    Ok(Json(TemplateList { workspaces: out }))
}

fn skill_ids(instances: &[Instance]) -> Vec<i64> {
    generator::skills_of(instances).into_iter().map(SkillCode::id).collect()
}

async fn write_parts(st: &AppState, input: &TemplateInput) -> AppResult<(serde_json::Value, Vec<i64>)> {
    let instances = validate(st, input).await?.map_err(|e| AppError::field(e.field, e.message))?;
    let params = serde_json::to_value(&input.params).map_err(AppError::internal)?;
    Ok((params, skill_ids(&instances)))
}

fn bounded(v: i64) -> i32 {
    i32::try_from(v).unwrap_or(0)
}

pub async fn create(State(st): State<AppState>, Teacher(me): Teacher, ApiJson(input): ApiJson<TemplateInput>) -> AppResult<Response> {
    let (params, skills) = write_parts(&st, &input).await?;
    let id = templates::insert(
        &st.pool,
        &TemplateWrite {
            workspace_id: input.workspace_id,
            pattern: &input.pattern,
            params: &params,
            derived: &input.derived,
            solution_min: bounded(input.solution.min),
            solution_max: bounded(input.solution.max),
            skill_ids: &skills,
        },
        me.user.id,
    )
    .await?;
    let row = templates::one(&st.pool, id).await?.ok_or_else(|| AppError::internal("template vanished"))?;
    Ok((StatusCode::CREATED, Json(to_dto(row)?)).into_response())
}

fn not_found(id: i64) -> AppError {
    AppError::NotFound(format!("Template {id} does not exist."))
}

pub async fn update(
    State(st): State<AppState>,
    Teacher(_me): Teacher,
    Path(raw): Path<String>,
    ApiJson(input): ApiJson<TemplateInput>,
) -> AppResult<Json<Template>> {
    let id = path_id(&raw, "Template")?;
    if templates::one(&st.pool, id).await?.is_none() {
        return Err(not_found(id));
    }
    let (params, skills) = write_parts(&st, &input).await?;
    let w = TemplateWrite {
        workspace_id: input.workspace_id,
        pattern: &input.pattern,
        params: &params,
        derived: &input.derived,
        solution_min: bounded(input.solution.min),
        solution_max: bounded(input.solution.max),
        skill_ids: &skills,
    };
    if !templates::update(&st.pool, id, &w).await? {
        return Err(not_found(id));
    }
    let row = templates::one(&st.pool, id).await?.ok_or_else(|| not_found(id))?;
    Ok(Json(to_dto(row)?))
}

pub async fn delete(State(st): State<AppState>, Teacher(_me): Teacher, Path(raw): Path<String>) -> AppResult<StatusCode> {
    let id = path_id(&raw, "Template")?;
    if templates::delete(&st.pool, id).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(not_found(id))
    }
}

pub async fn preview(
    State(st): State<AppState>,
    Teacher(_me): Teacher,
    ApiJson(req): ApiJson<PreviewRequest>,
) -> AppResult<Json<PreviewResult>> {
    if req.seed.is_some_and(|s| s < 0) {
        return Err(AppError::field("seed", "Use a seed of 0 or more."));
    }
    let input = req.input;
    let seed = req.seed.unwrap_or(1).unsigned_abs();
    let result = match validate(&st, &input).await? {
        Ok(_) if seed != 1 => generator::preview(&spec_of(&input), seed),
        other => other,
    };
    Ok(Json(match result {
        Ok(instances) => PreviewResult {
            ok: true,
            error: None,
            skills: generator::skills_of(&instances).into_iter().map(SkillRef::from).collect(),
            instances: instances
                .into_iter()
                .map(|i| PreviewInstance {
                    equation: EquationDto { text: i.text, display: i.display },
                    solution: i.solution.into(),
                    path: i
                        .path
                        .into_iter()
                        .map(|s| IdealStepDto { display: s.display, step_kind: s.kind.code(), skill: s.skill.into() })
                        .collect(),
                })
                .collect(),
        },
        Err(e) => PreviewResult {
            ok: false,
            error: Some(PreviewError { field: e.field.into(), message: e.message, position: e.position }),
            instances: Vec::new(),
            skills: Vec::new(),
        },
    }))
}
