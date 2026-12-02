//! Typed API errors rendered as RFC 9457 `application/problem+json`.

use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct FieldError {
    pub pointer: String,
    pub message: String,
}

impl FieldError {
    pub fn new(pointer: impl Into<String>, message: impl Into<String>) -> Self {
        Self { pointer: pointer.into(), message: message.into() }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Problem {
    #[serde(rename = "type")]
    pub kind: String,
    pub title: String,
    pub status: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub errors: Option<Vec<FieldError>>,
}

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("unauthorized")]
    Unauthorized(&'static str),
    #[error("bad origin")]
    BadOrigin,
    #[error("not found: {0}")]
    NotFound(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("validation failed")]
    Validation(Vec<FieldError>),
    #[error("rate limited")]
    RateLimited { retry_after_secs: u64 },
    #[error("unsupported media type")]
    UnsupportedMediaType,
    #[error("internal: {0}")]
    Internal(String),
}

pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    pub fn validation(pointer: impl Into<String>, message: impl Into<String>) -> Self {
        Self::Validation(vec![FieldError::new(pointer, message)])
    }
    pub fn internal(e: impl std::fmt::Display) -> Self {
        Self::Internal(e.to_string())
    }
}

impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        if let sqlx::Error::Database(db) = &e {
            match db.code().as_deref() {
                // lock_not_available (NOWAIT), check_violation (e.g. stock), unique_violation
                Some("55P03") => return Self::Conflict("Another simulator advance is in progress.".into()),
                Some("23514") | Some("23505") => {
                    return Self::Conflict("The change conflicts with the current state; reload and retry.".into())
                }
                _ => {}
            }
        }
        Self::Internal(e.to_string())
    }
}

impl From<crate::adapter::AdapterError> for AppError {
    fn from(e: crate::adapter::AdapterError) -> Self {
        Self::Internal(e.to_string())
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, kind, title, detail, errors) = match self {
            Self::Unauthorized(d) => (StatusCode::UNAUTHORIZED, "unauthorized", "Unauthorized", d.to_string(), None),
            Self::BadOrigin => {
                (StatusCode::FORBIDDEN, "bad-origin", "Forbidden", "Origin header missing or not allowed.".to_string(), None)
            }
            Self::NotFound(d) => (StatusCode::NOT_FOUND, "not-found", "Not Found", d, None),
            Self::Conflict(d) => (StatusCode::CONFLICT, "conflict", "Conflict", d, None),
            Self::Validation(errs) => {
                let n = errs.len();
                let detail = if n == 1 { "1 field is invalid.".to_string() } else { format!("{n} fields are invalid.") };
                (StatusCode::UNPROCESSABLE_ENTITY, "validation", "Validation failed", detail, Some(errs))
            }
            Self::RateLimited { retry_after_secs } => {
                let mins = retry_after_secs.div_ceil(60).max(1);
                let mut resp = problem(
                    StatusCode::TOO_MANY_REQUESTS,
                    "rate-limited",
                    "Too Many Requests",
                    format!("Too many sign-in attempts. Try again in {mins} minute{}.", if mins == 1 { "" } else { "s" }),
                    None,
                );
                if let Ok(v) = HeaderValue::from_str(&retry_after_secs.to_string()) {
                    resp.headers_mut().insert(header::RETRY_AFTER, v);
                }
                return resp;
            }
            Self::UnsupportedMediaType => (
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "unsupported-media-type",
                "Unsupported Media Type",
                "Send the body as application/json.".to_string(),
                None,
            ),
            Self::Internal(msg) => {
                tracing::error!(error = %msg, "internal error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal",
                    "Internal Server Error",
                    "Something went wrong on our side.".to_string(),
                    None,
                )
            }
        };
        problem(status, kind, title, detail, errors)
    }
}

pub fn problem(status: StatusCode, kind: &str, title: &str, detail: String, errors: Option<Vec<FieldError>>) -> Response {
    let body = Problem {
        kind: format!("urn:seedline:problem:{kind}"),
        title: title.to_string(),
        status: status.as_u16(),
        detail: Some(detail),
        errors,
    };
    let json = serde_json::to_vec(&body).unwrap_or_default();
    let mut resp = (status, json).into_response();
    resp.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/problem+json"));
    resp
}
