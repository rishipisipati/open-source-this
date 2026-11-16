//! Script library.

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use uuid::Uuid;

use crate::error::{is_unique_violation, AppError, AppResult, FieldError, Problem};
use crate::extract::{ApiJson, ApiPath};
use crate::models::{ItemList, Language, Script, ScriptInput};
use crate::state::AppState;

fn validate(input: &mut ScriptInput) -> AppResult<()> {
    let mut errors = Vec::new();
    input.name = input.name.trim().to_string();
    input.description = input.description.trim().to_string();
    if input.name.is_empty() || input.name.chars().count() > 80 {
        errors.push(FieldError { field: "name".into(), message: "Enter a name of 1 to 80 characters.".into() });
    }
    if input.description.chars().count() > 280 {
        errors.push(FieldError { field: "description".into(), message: "Use at most 280 characters.".into() });
    }
    if input.body.trim().is_empty() {
        errors.push(FieldError { field: "body".into(), message: "The script body can't be empty.".into() });
    } else if input.body.len() > 65536 {
        errors.push(FieldError { field: "body".into(), message: "Scripts are limited to 64 KiB.".into() });
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(AppError::Validation(errors))
    }
}

fn map_conflict(e: sqlx::Error) -> AppError {
    if is_unique_violation(&e) {
        AppError::NameTaken("A script with this name already exists. Choose another name.".into())
    } else {
        e.into()
    }
}

#[utoipa::path(get, path = "/api/scripts", tag = "automation", operation_id = "listScripts",
    responses((status = 200, description = "Scripts ordered by name.", body = ItemList<Script>),
              (status = 401, description = "No valid session.", body = Problem)))]
pub async fn list(State(state): State<AppState>) -> AppResult<Json<ItemList<Script>>> {
    let items = sqlx::query_as!(
        Script,
        r#"SELECT id, name, language AS "language: Language", description, body, updated_at FROM scripts ORDER BY name"#
    )
    .fetch_all(&state.db)
    .await?;
    Ok(Json(ItemList { items }))
}

#[utoipa::path(post, path = "/api/scripts", tag = "automation", operation_id = "createScript",
    request_body = ScriptInput,
    responses((status = 201, description = "The saved script.", body = Script),
              (status = 401, description = "No valid session.", body = Problem),
              (status = 403, description = "Bad origin.", body = Problem),
              (status = 409, description = "Name taken.", body = Problem),
              (status = 422, description = "Validation failed.", body = Problem)))]
pub async fn create(
    State(state): State<AppState>,
    ApiJson(mut input): ApiJson<ScriptInput>,
) -> AppResult<(StatusCode, Json<Script>)> {
    validate(&mut input)?;
    let script = sqlx::query_as!(
        Script,
        r#"INSERT INTO scripts (name, language, description, body) VALUES ($1, $2, $3, $4)
           RETURNING id, name, language AS "language: Language", description, body, updated_at"#,
        input.name,
        input.language.as_str(),
        input.description,
        input.body
    )
    .fetch_one(&state.db)
    .await
    .map_err(map_conflict)?;
    Ok((StatusCode::CREATED, Json(script)))
}

#[utoipa::path(put, path = "/api/scripts/{script_id}", tag = "automation", operation_id = "updateScript",
    params(("script_id" = Uuid, Path, description = "Script id")),
    request_body = ScriptInput,
    responses((status = 200, description = "The saved script.", body = Script),
              (status = 401, description = "No valid session.", body = Problem),
              (status = 403, description = "Bad origin.", body = Problem),
              (status = 404, description = "Not found.", body = Problem),
              (status = 409, description = "Name taken.", body = Problem),
              (status = 422, description = "Validation failed.", body = Problem)))]
pub async fn update(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(mut input): ApiJson<ScriptInput>,
) -> AppResult<Json<Script>> {
    validate(&mut input)?;
    let script = sqlx::query_as!(
        Script,
        r#"UPDATE scripts SET name = $2, language = $3, description = $4, body = $5, updated_at = now()
           WHERE id = $1
           RETURNING id, name, language AS "language: Language", description, body, updated_at"#,
        id,
        input.name,
        input.language.as_str(),
        input.description,
        input.body
    )
    .fetch_optional(&state.db)
    .await
    .map_err(map_conflict)?
    .ok_or_else(|| AppError::NotFound(format!("No script with id {id}.")))?;
    Ok(Json(script))
}
