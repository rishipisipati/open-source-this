//! Typed errors rendered as RFC 9457 `application/problem+json` with the contract's `code` values.

use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use utoipa::ToSchema;

#[derive(Debug, Clone, Serialize, ToSchema, PartialEq)]
pub struct FieldError {
    pub field: String,
    pub message: String,
}

/// RFC 9457 problem details. `code` is the stable machine key; `detail` is user-facing copy.
#[derive(Debug, Serialize, ToSchema)]
pub struct Problem {
    #[serde(rename = "type")]
    pub kind: String,
    pub title: String,
    pub status: u16,
    pub code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<FieldError>,
}

#[derive(Debug)]
pub enum AppError {
    Unauthorized,
    InvalidCredentials,
    BadOrigin,
    NotFound(String),
    InvalidState(String),
    NameTaken(String),
    Validation(Vec<FieldError>),
    RateLimited {
        retry_after: u64,
    },
    /// Internal failure; the message is logged, never sent to the client.
    Internal(String),
}

pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    pub fn validation(field: &str, message: impl Into<String>) -> Self {
        AppError::Validation(vec![FieldError { field: field.into(), message: message.into() }])
    }

    pub fn status(&self) -> StatusCode {
        match self {
            AppError::Unauthorized | AppError::InvalidCredentials => StatusCode::UNAUTHORIZED,
            AppError::BadOrigin => StatusCode::FORBIDDEN,
            AppError::NotFound(_) => StatusCode::NOT_FOUND,
            AppError::InvalidState(_) | AppError::NameTaken(_) => StatusCode::CONFLICT,
            AppError::Validation(_) => StatusCode::UNPROCESSABLE_ENTITY,
            AppError::RateLimited { .. } => StatusCode::TOO_MANY_REQUESTS,
            AppError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    fn problem(&self) -> Problem {
        let (kind, title, code, detail, errors) = match self {
            AppError::Unauthorized => (
                "unauthorized",
                "Sign in required",
                "unauthorized",
                "Your session has expired. Sign in again.".to_string(),
                vec![],
            ),
            AppError::InvalidCredentials => (
                "invalid-credentials",
                "Invalid credentials",
                "invalid_credentials",
                "That email and password don't match. Check both and try again.".to_string(),
                vec![],
            ),
            AppError::BadOrigin => (
                "bad-origin",
                "Request origin not allowed",
                "bad_origin",
                "This request did not come from the Muster console. Reload the page and try again.".to_string(),
                vec![],
            ),
            AppError::NotFound(d) => ("not-found", "Not found", "not_found", d.clone(), vec![]),
            AppError::InvalidState(d) => {
                ("invalid-state", "Action not allowed in this state", "invalid_state", d.clone(), vec![])
            }
            AppError::NameTaken(d) => ("name-taken", "Name already in use", "name_taken", d.clone(), vec![]),
            AppError::Validation(errs) => (
                "validation",
                "Some fields are invalid",
                "validation_failed",
                "Fix the highlighted fields and save again.".to_string(),
                errs.clone(),
            ),
            AppError::RateLimited { retry_after } => (
                "rate-limited",
                "Too many attempts",
                "rate_limited",
                format!("Too many attempts. Try again in {retry_after} seconds."),
                vec![],
            ),
            AppError::Internal(_) => (
                "internal",
                "Something went wrong",
                "internal",
                "The server hit an unexpected error. Try again in a moment.".to_string(),
                vec![],
            ),
        };
        Problem {
            kind: format!("/problems/{kind}"),
            title: title.into(),
            status: self.status().as_u16(),
            code: code.into(),
            detail: Some(detail),
            errors,
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        if let AppError::Internal(msg) = &self {
            tracing::error!(error = %msg, "internal error");
        }
        let status = self.status();
        let body = serde_json::to_vec(&self.problem()).unwrap_or_default();
        let mut resp = (status, body).into_response();
        resp.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/problem+json"));
        if let AppError::RateLimited { retry_after } = self {
            if let Ok(v) = HeaderValue::from_str(&retry_after.to_string()) {
                resp.headers_mut().insert(header::RETRY_AFTER, v);
            }
        }
        resp
    }
}

impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        AppError::Internal(format!("database: {e}"))
    }
}

/// True when the error is a Postgres unique violation (SQLSTATE 23505).
pub fn is_unique_violation(e: &sqlx::Error) -> bool {
    matches!(e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23505"))
}
