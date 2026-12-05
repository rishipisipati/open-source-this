//! Typed errors rendered as `application/problem+json` (RFC 9457).

use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use std::collections::BTreeMap;

use crate::model::Problem;

/// Prefix of every problem `type` URI.
pub const PROBLEM_BASE: &str = "https://locus.dev/problems/";

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("unauthorized: {0}")]
    Unauthorized(String),
    #[error("forbidden: {0}")]
    Forbidden(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("conflict {slug}: {detail}")]
    Conflict { slug: &'static str, title: &'static str, detail: String },
    #[error("validation failed")]
    Validation(BTreeMap<String, Vec<String>>),
    #[error("bad request: {0}")]
    BadRequest(String),
    #[error("unsupported media type")]
    UnsupportedMediaType,
    #[error("rate limited")]
    RateLimited { retry_after_secs: u64 },
    #[error("payload too large")]
    PayloadTooLarge,
    #[error("engine busy")]
    EngineBusy { retry_after_secs: u64 },
    #[error("stale revision: at {current_revision}")]
    StaleRevision { base_revision: i64, current_revision: i64, updated_at: chrono::DateTime<chrono::Utc> },
    #[error("version limit")]
    VersionLimit,
    #[error("internal: {0}")]
    Internal(String),
}

pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    pub fn conflict(slug: &'static str, title: &'static str, detail: impl Into<String>) -> Self {
        AppError::Conflict { slug, title, detail: detail.into() }
    }
    pub fn field(field: &str, msg: impl Into<String>) -> Self {
        let mut m = BTreeMap::new();
        m.insert(field.to_string(), vec![msg.into()]);
        AppError::Validation(m)
    }
    pub fn internal(e: impl std::fmt::Display) -> Self {
        AppError::Internal(e.to_string())
    }
}

impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        // Map constraint races to typed errors here, e.g. a unique violation (23505) on a named
        // constraint:
        //   if db.code().as_deref() == Some("23505") && db.constraint() == Some("things_name_uq") {
        //       return AppError::conflict("duplicate", "Already exists", "A thing with that name exists.");
        //   }
        if let sqlx::Error::Database(db) = &e {
            if db.code().as_deref() == Some("23505") {
                return AppError::conflict("duplicate", "Already exists", "That record already exists.");
            }
        }
        AppError::Internal(e.to_string())
    }
}

/// Accumulates field errors for a 422.
#[derive(Debug, Default)]
pub struct FieldErrors(BTreeMap<String, Vec<String>>);

impl FieldErrors {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn add(&mut self, field: impl Into<String>, msg: impl Into<String>) {
        self.0.entry(field.into()).or_default().push(msg.into());
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn check(self) -> AppResult<()> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(AppError::Validation(self.0))
        }
    }
}

pub fn problem_response(status: StatusCode, slug: &str, title: &str, detail: Option<String>) -> Response {
    let p = Problem {
        type_: format!("{PROBLEM_BASE}{slug}"),
        title: title.into(),
        status: status.as_u16(),
        detail,
        instance: None,
        errors: None,
        current_revision: None,
        updated_at: None,
    };
    render(status, &p)
}

fn with_retry_after(mut res: Response, secs: u64) -> Response {
    if let Ok(v) = HeaderValue::from_str(&secs.to_string()) {
        res.headers_mut().insert(header::RETRY_AFTER, v);
    }
    res
}

fn render(status: StatusCode, p: &Problem) -> Response {
    let body = serde_json::to_vec(p).unwrap_or_else(|_| b"{}".to_vec());
    let mut res = (status, body).into_response();
    res.headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static("application/problem+json"));
    res
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        match self {
            AppError::Unauthorized(d) => problem_response(StatusCode::UNAUTHORIZED, "unauthorized", "Not signed in", Some(d)),
            AppError::Forbidden(d) => problem_response(StatusCode::FORBIDDEN, "forbidden", "Forbidden", Some(d)),
            AppError::NotFound(d) => problem_response(StatusCode::NOT_FOUND, "not-found", "Not found", Some(d)),
            AppError::Conflict { slug, title, detail } => problem_response(StatusCode::CONFLICT, slug, title, Some(detail)),
            AppError::Validation(errors) => {
                let p = Problem {
                    type_: format!("{PROBLEM_BASE}validation"),
                    title: "Validation failed".into(),
                    status: 422,
                    detail: Some("One or more fields are invalid.".into()),
                    instance: None,
                    errors: Some(errors),
                    current_revision: None,
                    updated_at: None,
                };
                render(StatusCode::UNPROCESSABLE_ENTITY, &p)
            }
            AppError::BadRequest(d) => problem_response(StatusCode::BAD_REQUEST, "bad-request", "Bad request", Some(d)),
            AppError::UnsupportedMediaType => problem_response(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "unsupported-media-type",
                "Unsupported media type",
                Some("Send Content-Type: application/json.".into()),
            ),
            AppError::RateLimited { retry_after_secs } => {
                let mut res = problem_response(
                    StatusCode::TOO_MANY_REQUESTS,
                    "rate-limited",
                    "Too many attempts",
                    Some(format!("Try again in {retry_after_secs} seconds.")),
                );
                if let Ok(v) = HeaderValue::from_str(&retry_after_secs.to_string()) {
                    res.headers_mut().insert(header::RETRY_AFTER, v);
                }
                res
            }
            AppError::PayloadTooLarge => problem_response(
                StatusCode::PAYLOAD_TOO_LARGE,
                "payload-too-large",
                "Payload too large",
                Some("The request body is over 1 MiB.".into()),
            ),
            AppError::EngineBusy { retry_after_secs } => with_retry_after(
                problem_response(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "engine-busy",
                    "Engine busy",
                    Some(format!("Try again in {retry_after_secs} second{}.", if retry_after_secs == 1 { "" } else { "s" })),
                ),
                retry_after_secs,
            ),
            AppError::StaleRevision { base_revision, current_revision, updated_at } => {
                let p = Problem {
                    type_: format!("{PROBLEM_BASE}stale-revision"),
                    title: "This graph changed elsewhere".into(),
                    status: 409,
                    detail: Some(format!("You saved revision {base_revision}, but the graph is at revision {current_revision}.")),
                    instance: None,
                    errors: None,
                    current_revision: Some(current_revision),
                    updated_at: Some(updated_at),
                };
                render(StatusCode::CONFLICT, &p)
            }
            AppError::VersionLimit => problem_response(
                StatusCode::CONFLICT,
                "version-limit",
                "Version limit reached",
                Some("This graph already has 200 named versions. Rename or delete some history first.".into()),
            ),
            AppError::Internal(msg) => {
                tracing::error!(error = %msg, "internal error");
                problem_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal",
                    "Internal error",
                    Some("Something went wrong. Try again.".into()),
                )
            }
        }
    }
}
