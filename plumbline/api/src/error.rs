//! Typed API errors rendered as RFC 9457 `application/problem+json` with a stable `code`.

use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use utoipa::ToSchema;

use crate::engine::evaluate::Violation;

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct FieldError {
    pub field: String,
    pub message: String,
}

impl FieldError {
    pub fn new(field: impl Into<String>, message: impl Into<String>) -> Self {
        FieldError { field: field.into(), message: message.into() }
    }
}

/// RFC 9457 problem details plus a stable `code` the UI switches on.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Problem {
    #[serde(rename = "type")]
    #[schema(rename = "type")]
    pub kind: String,
    pub title: String,
    pub status: u16,
    pub code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub errors: Option<Vec<FieldError>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub violations: Option<Vec<Violation>>,
}

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("bad request: {0}")]
    BadRequest(String),
    #[error("unauthenticated")]
    Unauthenticated,
    #[error("bad credentials")]
    BadCredentials,
    #[error("bad origin")]
    BadOrigin,
    #[error("not found ({code}): {detail}")]
    NotFound { code: &'static str, detail: String },
    #[error("conflict ({code}): {detail}")]
    Conflict { code: &'static str, detail: String },
    #[error("validation failed")]
    Validation(Vec<FieldError>),
    #[error("publish blocked")]
    PublishBlocked(Vec<Violation>),
    #[error("rate limited")]
    RateLimited { retry_after: u64 },
    #[error("unavailable: {0}")]
    Unavailable(String),
    #[error("internal: {0}")]
    Internal(String),
}

pub type ApiResult<T> = Result<T, AppError>;

impl AppError {
    pub fn not_found(detail: impl Into<String>) -> Self {
        AppError::NotFound { code: "not-found", detail: detail.into() }
    }

    pub fn conflict(code: &'static str, detail: impl Into<String>) -> Self {
        AppError::Conflict { code, detail: detail.into() }
    }

    pub fn invalid(field: &str, message: impl Into<String>) -> Self {
        AppError::Validation(vec![FieldError::new(field, message)])
    }

    pub fn internal(e: impl std::fmt::Display) -> Self {
        AppError::Internal(e.to_string())
    }

    fn conflict_title(code: &str) -> &'static str {
        match code {
            "version-conflict" => "Changed elsewhere",
            "item-locked" => "Item is locked",
            "invalid-transition" => "Status change not allowed",
            "form-published" => "Form is published",
            "form-not-published" => "Form is not published",
            "sitting-started" => "Sitting has started",
            "sitting-full" => "Sitting is full",
            "candidate-exists" => "Candidate already registered",
            "sitting-not-open" => "Sitting is not open",
            "attempt-not-started" => "Exam not started",
            "attempt-closed" => "Exam is closed",
            "attempt-submitted" => "Exam already submitted",
            _ => "Conflict",
        }
    }

    pub fn to_problem(&self) -> Problem {
        let (status, code, title, detail): (StatusCode, &str, &str, Option<String>) = match self {
            AppError::BadRequest(d) => (StatusCode::BAD_REQUEST, "bad-request", "Bad request", Some(d.clone())),
            AppError::Unauthenticated => (
                StatusCode::UNAUTHORIZED,
                "unauthenticated",
                "Sign in required",
                Some("Your session has ended. Sign in again.".into()),
            ),
            AppError::BadCredentials => (
                StatusCode::UNAUTHORIZED,
                "bad-credentials",
                "Sign-in failed",
                Some("Email or password is incorrect. Check both and try again.".into()),
            ),
            AppError::BadOrigin => (
                StatusCode::FORBIDDEN,
                "bad-origin",
                "Request origin not allowed",
                Some("The Origin header does not match this site.".into()),
            ),
            AppError::NotFound { code, detail } => (
                StatusCode::NOT_FOUND,
                code,
                if *code == "code-not-recognised" { "Access code not recognised" } else { "Not found" },
                Some(detail.clone()),
            ),
            AppError::Conflict { code, detail } => (StatusCode::CONFLICT, code, Self::conflict_title(code), Some(detail.clone())),
            AppError::Validation(errs) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "validation",
                "Invalid input",
                Some(if errs.len() == 1 { "1 field needs attention.".into() } else { format!("{} fields need attention.", errs.len()) }),
            ),
            AppError::PublishBlocked(v) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "publish-blocked",
                "Form cannot be published",
                Some(if v.len() == 1 {
                    "1 blocking problem. Fix it and publish again.".into()
                } else {
                    format!("{} blocking problems. Fix them and publish again.", v.len())
                }),
            ),
            AppError::RateLimited { retry_after } => (
                StatusCode::TOO_MANY_REQUESTS,
                "rate-limited",
                "Too many attempts",
                Some(format!("Too many attempts. Wait {retry_after} seconds and try again.")),
            ),
            AppError::Unavailable(_) => (
                StatusCode::SERVICE_UNAVAILABLE,
                "unavailable",
                "Service unavailable",
                Some("The service is busy or the database is unreachable. Try again shortly.".into()),
            ),
            AppError::Internal(_) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                "Something went wrong",
                Some("An unexpected error occurred. It has been logged.".into()),
            ),
        };
        Problem {
            kind: format!("/problems/{code}"),
            title: title.to_string(),
            status: status.as_u16(),
            code: code.to_string(),
            detail,
            errors: match self {
                AppError::Validation(e) => Some(e.clone()),
                _ => None,
            },
            violations: match self {
                AppError::PublishBlocked(v) => Some(v.clone()),
                _ => None,
            },
        }
    }
}

impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        match e {
            sqlx::Error::PoolTimedOut => AppError::Unavailable("database pool exhausted".into()),
            sqlx::Error::Io(_) | sqlx::Error::PoolClosed => AppError::Unavailable(e.to_string()),
            other => AppError::Internal(other.to_string()),
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        match &self {
            AppError::Internal(msg) => tracing::error!(error = %msg, "internal error"),
            AppError::Unavailable(msg) => tracing::warn!(error = %msg, "unavailable"),
            _ => {}
        }
        let problem = self.to_problem();
        let status = StatusCode::from_u16(problem.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let body = serde_json::to_vec(&problem).unwrap_or_else(|_| b"{}".to_vec());
        let mut res = (status, body).into_response();
        res.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/problem+json"));
        if let AppError::RateLimited { retry_after } = self {
            if let Ok(v) = HeaderValue::from_str(&retry_after.to_string()) {
                res.headers_mut().insert(header::RETRY_AFTER, v);
            }
        }
        res
    }
}

/// Is this a unique-violation on the named constraint/index?
pub fn is_unique_violation(e: &sqlx::Error, constraint: &str) -> bool {
    match e {
        sqlx::Error::Database(db) => db.code().as_deref() == Some("23505") && db.constraint() == Some(constraint),
        _ => false,
    }
}
