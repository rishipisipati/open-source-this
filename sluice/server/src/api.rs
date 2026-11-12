use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::db::{self, Db};
use crate::engine::{self, EngineError};
use crate::model::{Instance, Process, Task, Vars};

#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    pub backend: &'static str,
}

pub struct ApiError(StatusCode, String);

impl ApiError {
    fn new(code: StatusCode, msg: impl Into<String>) -> Self {
        Self(code, msg.into())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(e: sqlx::Error) -> Self {
        tracing::error!(error = %e, "database error");
        Self(StatusCode::INTERNAL_SERVER_ERROR, "Database error".into())
    }
}

type ApiResult<T> = Result<Json<T>, ApiError>;

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/processes", get(list_processes))
        .route("/api/processes/{id}", get(get_process).put(publish))
        .route("/api/processes/{id}/instances", post(start_instance))
        .route("/api/definitions", get(list_definitions))
        .route("/api/instances", get(list_instances))
        .route("/api/instances/{id}", get(get_instance))
        .route("/api/instances/{id}/complete", post(complete))
        .route("/api/tasks", get(list_tasks))
        .with_state(state)
}

async fn health(State(s): State<AppState>) -> Json<Value> {
    Json(
        json!({ "ok": true, "engine": "sluice", "version": env!("CARGO_PKG_VERSION"), "db": s.backend }),
    )
}

async fn list_processes(State(s): State<AppState>) -> ApiResult<Vec<Process>> {
    Ok(Json(db::latest_definitions(&s.db).await?))
}

async fn list_definitions(State(s): State<AppState>) -> ApiResult<Vec<Process>> {
    Ok(Json(db::all_definitions(&s.db).await?))
}

async fn get_process(State(s): State<AppState>, Path(id): Path<String>) -> ApiResult<Process> {
    db::latest_definition(&s.db, &id)
        .await?
        .map(Json)
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "Process not published"))
}

/// Publishing freezes a new immutable version of the process.
async fn publish(
    State(s): State<AppState>,
    Path(id): Path<String>,
    Json(mut p): Json<Process>,
) -> Result<(StatusCode, Json<Process>), ApiError> {
    if id.is_empty() || id.len() > 128 {
        return Err(ApiError::new(StatusCode::BAD_REQUEST, "Invalid process id"));
    }
    if p.nodes.len() > 1000 || p.edges.len() > 4000 {
        return Err(ApiError::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            "Process is too large",
        ));
    }
    engine::validate_process(&p).map_err(|e| ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, e))?;
    p.id = id;
    p.name = p.name.trim().chars().take(200).collect();
    if p.name.is_empty() {
        p.name = "Untitled process".into();
    }
    // Retry once on a concurrent publish racing for the same version number.
    for _ in 0..2 {
        p.version = db::latest_version(&s.db, &p.id).await? + 1;
        p.updated_at = engine::now();
        match db::insert_definition(&s.db, &p).await {
            Ok(()) => return Ok((StatusCode::CREATED, Json(p))),
            Err(sqlx::Error::Database(e)) if e.is_unique_violation() => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(ApiError::new(
        StatusCode::CONFLICT,
        "Concurrent publish, please retry",
    ))
}

#[derive(Deserialize, Default)]
struct StartBody {
    #[serde(default)]
    vars: Vars,
}

async fn start_instance(
    State(s): State<AppState>,
    Path(id): Path<String>,
    body: Option<Json<StartBody>>,
) -> Result<(StatusCode, Json<Instance>), ApiError> {
    let def = db::latest_definition(&s.db, &id)
        .await?
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "Publish the process first"))?;
    let vars = body.map(|b| b.0.vars).unwrap_or_default();
    let inst = engine::start(&def, vars);
    db::insert_instance(&s.db, &inst).await?;
    tracing::info!(instance = %inst.id, process = %def.id, status = inst.status.as_str(), "run started");
    Ok((StatusCode::CREATED, Json(inst)))
}

#[derive(Deserialize)]
struct ListQuery {
    status: Option<String>,
    limit: Option<i64>,
}

async fn list_instances(
    State(s): State<AppState>,
    Query(q): Query<ListQuery>,
) -> ApiResult<Vec<Instance>> {
    let limit = q.limit.unwrap_or(200).clamp(1, 1000);
    Ok(Json(
        db::instances(&s.db, q.status.as_deref(), limit).await?,
    ))
}

async fn get_instance(State(s): State<AppState>, Path(id): Path<String>) -> ApiResult<Instance> {
    db::instance(&s.db, &id)
        .await?
        .map(Json)
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "Run not found"))
}

async fn list_tasks(State(s): State<AppState>) -> ApiResult<Vec<Task>> {
    let waiting = db::instances(&s.db, Some("waiting"), 1000).await?;
    let mut cache: HashMap<(String, i64), Option<Process>> = HashMap::new();
    let mut out = Vec::new();
    for i in waiting.iter().rev() {
        let key = (i.process_id.clone(), i.process_version);
        if !cache.contains_key(&key) {
            let def = db::definition(&s.db, &key.0, key.1).await?;
            cache.insert(key.clone(), def);
        }
        if let Some(Some(def)) = cache.get(&key) {
            out.extend(engine::task_for(def, i));
        }
    }
    Ok(Json(out))
}

#[derive(Deserialize)]
struct CompleteBody {
    #[serde(default)]
    data: Map<String, Value>,
}

async fn complete(
    State(s): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<CompleteBody>,
) -> ApiResult<Instance> {
    let inst = db::instance(&s.db, &id)
        .await?
        .ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "Run not found"))?;
    let def = db::definition(&s.db, &inst.process_id, inst.process_version)
        .await?
        .ok_or_else(|| ApiError::new(StatusCode::GONE, "Process version missing"))?;
    let prev = inst.updated_at.clone();
    let next = engine::complete(&def, inst, &body.data).map_err(|e| match e {
        EngineError::Invalid(m) => ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, m),
        EngineError::NotWaiting => ApiError::new(StatusCode::CONFLICT, e.to_string()),
    })?;
    if !db::update_instance(&s.db, &next, &prev).await? {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "Someone else completed this task first",
        ));
    }
    Ok(Json(next))
}
