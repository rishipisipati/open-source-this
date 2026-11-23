//! Typed API errors rendered as `application/problem+json` (RFC 9457) with the contract's `code`s.

use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use utoipa::ToSchema;

tokio::task_local! {
    /// Request id of the request being served (set by the request-id middleware).
    pub static REQUEST_ID: String;
}

pub fn current_request_id() -> Option<String> {
    REQUEST_ID.try_with(|id| id.clone()).ok()
}

#[derive(Debug)]
pub enum ApiError {
    Validation(String),
    UnsupportedMediaType,
    Unauthenticated,
    InvalidCredentials,
    Forbidden(String),
    ViewAsReadOnly,
    BlockedByLabelRule { status: StatusCode, detail: String },
    CsrfOriginMismatch,
    NotFound,
    NameTaken(String),
    StalePolicy { sent: i64, now: i64 },
    ScanInProgress,
    RenameTooLarge,
    StorageChanged,
    PayloadTooLarge(String),
    RateLimited { retry_after: u64, detail: String },
    LinkNotFound,
    FolderLinkUnsupported,
    Internal(String),
}

pub type ApiResult<T> = Result<T, ApiError>;

/// Problem details body (RFC 9457).
#[derive(Debug, Serialize, ToSchema)]
pub struct Problem {
    #[serde(rename = "type")]
    pub type_: String,
    pub title: String,
    pub status: u16,
    pub detail: String,
    pub code: String,
    pub request_id: String,
}

impl ApiError {
    pub fn blocked(detail: impl Into<String>) -> Self {
        ApiError::BlockedByLabelRule { status: StatusCode::FORBIDDEN, detail: detail.into() }
    }
    pub fn blocked_conflict(detail: impl Into<String>) -> Self {
        ApiError::BlockedByLabelRule { status: StatusCode::CONFLICT, detail: detail.into() }
    }
    pub fn forbidden() -> Self {
        ApiError::Forbidden("Your role on this item does not allow this action.".into())
    }
    pub fn validation(detail: impl Into<String>) -> Self {
        ApiError::Validation(detail.into())
    }

    fn parts(&self) -> (StatusCode, &'static str, &'static str, String) {
        use ApiError::*;
        match self {
            Validation(d) => (StatusCode::BAD_REQUEST, "validation_failed", "Request is invalid", d.clone()),
            UnsupportedMediaType => (
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "unsupported_media_type",
                "Unsupported media type",
                "Send Content-Type: application/json.".into(),
            ),
            Unauthenticated => (StatusCode::UNAUTHORIZED, "unauthenticated", "Sign in required", "Sign in to continue.".into()),
            InvalidCredentials => (
                StatusCode::UNAUTHORIZED,
                "invalid_credentials",
                "Email or password is incorrect",
                "Email or password is incorrect. Check both and try again.".into(),
            ),
            Forbidden(d) => (StatusCode::FORBIDDEN, "forbidden", "Not allowed", d.clone()),
            ViewAsReadOnly => (
                StatusCode::FORBIDDEN,
                "view_as_read_only",
                "Read-only while viewing as someone else",
                "Exit view as to make changes.".into(),
            ),
            BlockedByLabelRule { status, detail } => (*status, "blocked_by_label_rule", "Blocked by a label rule", detail.clone()),
            CsrfOriginMismatch => (
                StatusCode::FORBIDDEN,
                "csrf_origin_mismatch",
                "Request origin not allowed",
                "The request Origin does not match this Coffer instance.".into(),
            ),
            NotFound => (StatusCode::NOT_FOUND, "not_found", "Not found", "The resource does not exist or is not visible to you.".into()),
            NameTaken(d) => (StatusCode::CONFLICT, "name_taken", "Name already taken", d.clone()),
            StalePolicy { sent, now } => (
                StatusCode::CONFLICT,
                "stale_policy",
                "Access changed since the preview",
                format!("Access changed since this preview (version {sent}, now {now}). Review the new preview."),
            ),
            ScanInProgress => (StatusCode::CONFLICT, "scan_in_progress", "A scan is already running", "Wait for the running scan to finish.".into()),
            RenameTooLarge => (
                StatusCode::CONFLICT,
                "rename_too_large",
                "Folder too large to rename",
                "This folder holds more than 1,000 objects; rename it in the bucket and scan.".into(),
            ),
            StorageChanged => (
                StatusCode::CONFLICT,
                "storage_changed",
                "File changed in storage",
                "The object changed since the last scan. Run a scan and try again.".into(),
            ),
            PayloadTooLarge(d) => (StatusCode::PAYLOAD_TOO_LARGE, "payload_too_large", "File is too large", d.clone()),
            RateLimited { detail, .. } => (StatusCode::TOO_MANY_REQUESTS, "rate_limited", "Too many attempts", detail.clone()),
            LinkNotFound => (
                StatusCode::NOT_FOUND,
                "link_not_found",
                "Link not found",
                "This link does not exist, was revoked or has expired.".into(),
            ),
            FolderLinkUnsupported => (
                StatusCode::CONFLICT,
                "folder_link_unsupported",
                "Folder links cannot be opened yet",
                "Opening folder links is not supported in this version.".into(),
            ),
            Internal(_) => (StatusCode::INTERNAL_SERVER_ERROR, "internal", "Something went wrong", "An unexpected error occurred.".into()),
        }
    }

    pub fn code(&self) -> &'static str {
        self.parts().1
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        if let ApiError::Internal(msg) = &self {
            tracing::error!(error = %msg, "internal error");
        }
        let (status, code, title, detail) = self.parts();
        let body = Problem {
            type_: format!("https://coffer.dev/problems/{code}"),
            title: title.into(),
            status: status.as_u16(),
            detail,
            code: code.into(),
            request_id: current_request_id().unwrap_or_default(),
        };
        let mut resp = (status, axum::Json(body)).into_response();
        resp.headers_mut()
            .insert(header::CONTENT_TYPE, HeaderValue::from_static("application/problem+json"));
        if let ApiError::RateLimited { retry_after, .. } = &self {
            if let Ok(v) = HeaderValue::from_str(&retry_after.to_string()) {
                resp.headers_mut().insert(header::RETRY_AFTER, v);
            }
        }
        resp
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(e: sqlx::Error) -> Self {
        if let sqlx::Error::Database(db) = &e {
            // statement_timeout (search) surfaces as a problem, not a crash.
            if db.code().as_deref() == Some("57014") {
                return ApiError::Validation("The query took too long. Try more specific terms.".into());
            }
        }
        ApiError::Internal(format!("database: {e}"))
    }
}

impl From<object_store::Error> for ApiError {
    fn from(e: object_store::Error) -> Self {
        match e {
            object_store::Error::NotFound { .. } => ApiError::StorageChanged,
            other => ApiError::Internal(format!("storage: {other}")),
        }
    }
}

impl From<std::io::Error> for ApiError {
    fn from(e: std::io::Error) -> Self {
        ApiError::Internal(format!("io: {e}"))
    }
}

/// True when a sqlx error is a unique violation (23505), optionally on a named constraint.
pub fn is_unique_violation(e: &sqlx::Error, constraint: Option<&str>) -> bool {
    match e {
        sqlx::Error::Database(db) => {
            db.code().as_deref() == Some("23505") && constraint.is_none_or(|c| db.constraint() == Some(c))
        }
        _ => false,
    }
}
