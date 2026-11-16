//! Typed errors rendered as RFC 9457 problem+json (`type = urn:lintel:problem:<code>`).

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use std::collections::BTreeMap;
use utoipa::ToSchema;

/// RFC 9457 problem document.
#[derive(Debug, Serialize, serde::Deserialize, ToSchema)]
pub struct Problem {
    #[serde(rename = "type")]
    pub kind: String,
    pub title: String,
    pub status: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub errors: Option<BTreeMap<String, String>>,
}

#[derive(Debug)]
pub enum AppError {
    Validation(BTreeMap<String, String>),
    NotFound(&'static str),
    Unauthenticated(&'static str),
    NotAdmin,
    Csrf,
    UnsupportedMediaType,
    /// 409 with a specific code (`email-taken`, `name-taken`, `draft-conflict`, `version-conflict`).
    Conflict { code: &'static str, title: &'static str, detail: String },
    NoChanges,
    RateLimited { retry_after: u64 },
    BadRequest { code: &'static str, title: &'static str, detail: String },
    Internal(String),
}

pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    pub fn field(field: &str, msg: impl Into<String>) -> AppError {
        let mut m = BTreeMap::new();
        m.insert(field.to_string(), msg.into());
        AppError::Validation(m)
    }

    fn parts(&self) -> (StatusCode, &'static str, &'static str, Option<String>) {
        match self {
            AppError::Validation(e) => {
                let n = e.len();
                let detail = if n == 1 { "1 field is invalid.".to_string() } else { format!("{n} fields are invalid.") };
                (StatusCode::UNPROCESSABLE_ENTITY, "validation", "Some fields need attention", Some(detail))
            }
            AppError::NotFound(d) => (StatusCode::NOT_FOUND, "not-found", "Not found", Some(d.to_string())),
            AppError::Unauthenticated(d) => (StatusCode::UNAUTHORIZED, "unauthenticated", "Sign in required", Some(d.to_string())),
            AppError::NotAdmin => (
                StatusCode::FORBIDDEN,
                "not-admin",
                "Admin access required",
                Some("This account can't use the admin console.".into()),
            ),
            AppError::Csrf => (
                StatusCode::FORBIDDEN,
                "csrf",
                "Request origin not allowed",
                Some("Unsafe requests must come from the Lintel console origin.".into()),
            ),
            AppError::UnsupportedMediaType => (
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "unsupported-media-type",
                "JSON required",
                Some("Send the request body as application/json.".into()),
            ),
            AppError::Conflict { code, title, detail } => (StatusCode::CONFLICT, code, title, Some(detail.clone())),
            AppError::NoChanges => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "no-changes",
                "Nothing to publish",
                Some("The draft is identical to the published version.".into()),
            ),
            AppError::RateLimited { retry_after } => (
                StatusCode::TOO_MANY_REQUESTS,
                "rate-limited",
                "Too many sign-in attempts",
                Some(format!("Try again in {retry_after} seconds.")),
            ),
            AppError::BadRequest { code, title, detail } => (StatusCode::BAD_REQUEST, code, title, Some(detail.clone())),
            AppError::Internal(_) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                "Something went wrong",
                Some("An unexpected error occurred. It has been logged.".into()),
            ),
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        if let AppError::Internal(msg) = &self {
            tracing::error!(error = %msg, "internal error");
        }
        let (status, code, title, detail) = self.parts();
        let errors = match &self {
            AppError::Validation(e) => Some(e.clone()),
            _ => None,
        };
        let body = Problem {
            kind: format!("urn:lintel:problem:{code}"),
            title: title.to_string(),
            status: status.as_u16(),
            detail,
            errors,
        };
        let json = serde_json::to_vec(&body).unwrap_or_default();
        let mut res = (status, json).into_response();
        res.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/problem+json"));
        if let AppError::RateLimited { retry_after } = self {
            if let Ok(v) = HeaderValue::from_str(&retry_after.to_string()) {
                res.headers_mut().insert(header::RETRY_AFTER, v);
            }
        }
        res
    }
}

impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        AppError::Internal(format!("database: {e}"))
    }
}

impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        AppError::Internal(format!("json: {e}"))
    }
}

impl From<tokio::task::JoinError> for AppError {
    fn from(e: tokio::task::JoinError) -> Self {
        AppError::Internal(format!("task: {e}"))
    }
}

impl From<JsonRejection> for AppError {
    fn from(r: JsonRejection) -> Self {
        match r {
            JsonRejection::MissingJsonContentType(_) => AppError::UnsupportedMediaType,
            other => AppError::field("body", other.body_text()),
        }
    }
}

impl From<QueryRejection> for AppError {
    fn from(r: QueryRejection) -> Self {
        AppError::field("query", r.body_text())
    }
}

impl From<PathRejection> for AppError {
    fn from(_: PathRejection) -> Self {
        AppError::NotFound("No resource with that id.")
    }
}

/// Name of the unique constraint a database error violated, if any.
pub fn unique_violation(e: &sqlx::Error) -> Option<String> {
    match e {
        sqlx::Error::Database(db) if db.code().as_deref() == Some("23505") => db.constraint().map(str::to_string),
        _ => None,
    }
}

pub fn name_taken(what: &str) -> AppError {
    AppError::Conflict { code: "name-taken", title: "Name already in use", detail: format!("Another {what} already has that name.") }
}
