use axum::{
    extract::{Path, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{Row, SqlitePool};

use crate::domain::{self, Doc};

#[derive(Clone)]
pub struct AppState {
    pub db: SqlitePool,
}

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Invalid(String),
    #[error("version conflict")]
    Conflict { current: i64 },
    #[error(transparent)]
    Db(#[from] sqlx::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, body) = match &self {
            ApiError::NotFound(m) => (StatusCode::NOT_FOUND, json!({ "error": m })),
            ApiError::Invalid(m) => (StatusCode::UNPROCESSABLE_ENTITY, json!({ "error": m })),
            ApiError::Conflict { current } => (
                StatusCode::CONFLICT,
                json!({ "error": "someone saved a newer version", "current_version": current }),
            ),
            ApiError::Db(e) => {
                tracing::error!(error = %e, "database error");
                (StatusCode::INTERNAL_SERVER_ERROR, json!({ "error": "database error" }))
            }
            ApiError::Json(e) => (StatusCode::INTERNAL_SERVER_ERROR, json!({ "error": e.to_string() })),
        };
        (status, Json(body)).into_response()
    }
}

type ApiResult<T> = Result<T, ApiError>;

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/api/health", get(|| async { Json(json!({ "ok": true })) }))
        .route("/api/workspaces/{id}", get(get_workspace).put(put_workspace))
        .route("/api/workspaces/{id}/publish", post(publish))
        .route("/api/workspaces/{id}/publications", get(publications))
        .route("/api/workspaces/{id}/feeds/{file}", get(feed))
        .with_state(state)
}

fn check_id(id: &str) -> ApiResult<()> {
    if id.is_empty() || id.len() > 64 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(ApiError::Invalid("workspace id must be 1-64 letters, digits, '-' or '_'".into()));
    }
    Ok(())
}

fn parse_doc(v: &Value) -> ApiResult<Doc> {
    let doc: Doc = serde_json::from_value(v.clone()).map_err(|e| ApiError::Invalid(format!("document is malformed: {e}")))?;
    domain::validate(&doc).map_err(ApiError::Invalid)?;
    Ok(doc)
}

#[derive(Serialize)]
struct WorkspaceOut {
    version: i64,
    doc: Value,
    updated_at: String,
}

async fn get_workspace(State(st): State<AppState>, Path(id): Path<String>) -> ApiResult<Json<WorkspaceOut>> {
    check_id(&id)?;
    let row = sqlx::query("SELECT version, doc, updated_at FROM workspaces WHERE id = ?")
        .bind(&id)
        .fetch_optional(&st.db)
        .await?
        .ok_or_else(|| ApiError::NotFound(format!("workspace '{id}' has not been saved yet")))?;
    Ok(Json(WorkspaceOut {
        version: row.get("version"),
        doc: serde_json::from_str(row.get::<&str, _>("doc"))?,
        updated_at: row.get("updated_at"),
    }))
}

#[derive(Deserialize)]
struct PutBody {
    version: i64,
    doc: Value,
}

/// Optimistic concurrency: the client sends the version it last saw.
async fn put_workspace(State(st): State<AppState>, Path(id): Path<String>, Json(body): Json<PutBody>) -> ApiResult<Json<WorkspaceOut>> {
    check_id(&id)?;
    parse_doc(&body.doc)?;
    let now = chrono::Utc::now().to_rfc3339();
    let text = body.doc.to_string();
    let mut tx = st.db.begin().await?;
    let current: Option<i64> = sqlx::query_scalar("SELECT version FROM workspaces WHERE id = ?").bind(&id).fetch_optional(&mut *tx).await?;
    let next = match current {
        None => {
            sqlx::query("INSERT INTO workspaces (id, version, doc, updated_at) VALUES (?, 1, ?, ?)")
                .bind(&id)
                .bind(&text)
                .bind(&now)
                .execute(&mut *tx)
                .await?;
            1
        }
        Some(v) if v == body.version => {
            sqlx::query("UPDATE workspaces SET version = ?, doc = ?, updated_at = ? WHERE id = ?")
                .bind(v + 1)
                .bind(&text)
                .bind(&now)
                .bind(&id)
                .execute(&mut *tx)
                .await?;
            v + 1
        }
        Some(v) => return Err(ApiError::Conflict { current: v }),
    };
    tx.commit().await?;
    Ok(Json(WorkspaceOut { version: next, doc: body.doc, updated_at: now }))
}

#[derive(Deserialize)]
struct PublishBody {
    doc: Value,
}

async fn publish(State(st): State<AppState>, Path(id): Path<String>, Json(body): Json<PublishBody>) -> ApiResult<(StatusCode, Json<Value>)> {
    check_id(&id)?;
    let doc = parse_doc(&body.doc)?;
    let now = chrono::Utc::now().to_rfc3339();
    let text = body.doc.to_string();
    let mut tx = st.db.begin().await?;
    // Publishing also saves the draft so feeds and the editor agree.
    let version: i64 = sqlx::query_scalar(
        "INSERT INTO workspaces (id, version, doc, updated_at) VALUES (?, 1, ?, ?)
         ON CONFLICT(id) DO UPDATE SET version = version + 1, doc = excluded.doc, updated_at = excluded.updated_at
         RETURNING version",
    )
    .bind(&id)
    .bind(&text)
    .bind(&now)
    .fetch_one(&mut *tx)
    .await?;
    let pid: i64 = sqlx::query_scalar("INSERT INTO publications (workspace_id, published_at, doc, shift_count) VALUES (?, ?, ?, ?) RETURNING id")
        .bind(&id)
        .bind(&now)
        .bind(&text)
        .bind(doc.shifts.len() as i64)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "id": pid,
            "version": version,
            "published_at": now,
            "shift_count": doc.shifts.len(),
            "feed_path": format!("/api/workspaces/{id}/feeds/{{employeeId}}.ics"),
        })),
    ))
}

async fn publications(State(st): State<AppState>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    check_id(&id)?;
    let rows = sqlx::query("SELECT id, published_at, shift_count FROM publications WHERE workspace_id = ? ORDER BY id DESC LIMIT 50")
        .bind(&id)
        .fetch_all(&st.db)
        .await?;
    let list: Vec<Value> = rows
        .iter()
        .map(|r| json!({ "id": r.get::<i64, _>("id"), "published_at": r.get::<String, _>("published_at"), "shift_count": r.get::<i64, _>("shift_count") }))
        .collect();
    Ok(Json(json!(list)))
}

async fn feed(State(st): State<AppState>, Path((id, file)): Path<(String, String)>) -> ApiResult<Response> {
    check_id(&id)?;
    let employee = file
        .strip_suffix(".ics")
        .ok_or_else(|| ApiError::NotFound("feeds end in .ics".into()))?;
    let row = sqlx::query("SELECT doc, published_at FROM publications WHERE workspace_id = ? ORDER BY id DESC LIMIT 1")
        .bind(&id)
        .fetch_optional(&st.db)
        .await?
        .ok_or_else(|| ApiError::NotFound("nothing has been published yet".into()))?;
    let doc: Doc = serde_json::from_str(row.get::<&str, _>("doc"))?;
    let cal = domain::ical(&doc, employee, row.get::<&str, _>("published_at"))
        .ok_or_else(|| ApiError::NotFound(format!("no employee '{employee}' in the published schedule")))?;
    Ok(([(header::CONTENT_TYPE, "text/calendar; charset=utf-8"), (header::CACHE_CONTROL, "no-cache")], cal).into_response())
}
