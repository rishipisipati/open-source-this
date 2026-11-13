//! Typed API errors rendered as RFC 9457 `application/problem+json` (ADR D6).

use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::{json, Map, Value};

use crate::dto::{FieldError, TxRef};
use crate::http::request_context;

/// An error that maps onto the contract's `Problem` shape (boxed so `Result`s stay small).
#[derive(Debug)]
pub struct ApiError(Box<ApiErrorBody>);

impl std::ops::Deref for ApiError {
    type Target = ApiErrorBody;
    fn deref(&self) -> &ApiErrorBody {
        &self.0
    }
}

impl std::ops::DerefMut for ApiError {
    fn deref_mut(&mut self) -> &mut ApiErrorBody {
        &mut self.0
    }
}

#[derive(Debug)]
pub struct ApiErrorBody {
    pub status: StatusCode,
    pub code: &'static str,
    pub title: String,
    pub detail: Option<String>,
    pub errors: Vec<FieldError>,
    pub extra: Map<String, Value>,
    pub retry_after: Option<u64>,
}

pub type ApiResult<T> = Result<T, ApiError>;

fn default_title(code: &str) -> &'static str {
    match code {
        "bad_request" => "The request is malformed",
        "cursor_invalid" => "The cursor doesn't match these filters",
        "date_range_invalid" => "The ‘to’ date must be on or after the ‘from’ date",
        "unauthenticated" => "Sign in to continue",
        "invalid_credentials" => "That username and password don't match",
        "forbidden" => "You don't have permission to do that",
        "csrf_rejected" => "The request was rejected by the CSRF check",
        "not_found" => "Not found",
        "demo_exists" => "The demo companies already exist",
        "stakeholder_has_transactions" => "This stakeholder has ledger history",
        "class_in_use" => "This share class is used by transactions",
        "ledger_invariant" => "This change would make a later transaction impossible",
        "void_has_dependents" => "Later transactions depend on this one",
        "import_has_errors" => "The import has errors",
        "import_not_validated" => "Validate the import before committing",
        "import_already_committed" => "This import was already committed",
        "import_expired" => "This upload has expired",
        "ledger_conflict" => "The ledger changed while you were editing",
        "scenario_conflict" => "The scenario changed while you were editing",
        "file_too_large" => "The file is larger than 10 MB",
        "validation_failed" => "Request has invalid fields",
        "engine_infeasible" => "These inputs can't be modeled",
        "precondition_required" => "If-Match header is required",
        "rate_limited" => "Too many attempts",
        "auth_not_configured" => "No admin account is configured",
        _ => "Internal server error",
    }
}

impl ApiError {
    pub fn new(status: StatusCode, code: &'static str) -> Self {
        ApiError(Box::new(ApiErrorBody { status, code, title: default_title(code).to_string(), detail: None, errors: vec![], extra: Map::new(), retry_after: None }))
    }
    pub fn detail(mut self, d: impl Into<String>) -> Self {
        self.detail = Some(d.into());
        self
    }
    pub fn with(mut self, key: &str, v: Value) -> Self {
        self.extra.insert(key.to_string(), v);
        self
    }
    pub fn bad_request(detail: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "bad_request").detail(detail)
    }
    pub fn not_found() -> Self {
        Self::new(StatusCode::NOT_FOUND, "not_found")
    }
    pub fn unauthenticated() -> Self {
        Self::new(StatusCode::UNAUTHORIZED, "unauthenticated")
    }
    pub fn forbidden() -> Self {
        Self::new(StatusCode::FORBIDDEN, "forbidden")
    }
    pub fn conflict(code: &'static str, detail: impl Into<String>) -> Self {
        Self::new(StatusCode::CONFLICT, code).detail(detail)
    }
    pub fn internal() -> Self {
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, "internal")
    }
    pub fn precondition_required() -> Self {
        Self::new(StatusCode::PRECONDITION_REQUIRED, "precondition_required").detail("Send If-Match with the ETag from your last read.")
    }
    /// `422 validation_failed` with field errors.
    pub fn validation(errors: Vec<FieldError>) -> Self {
        let n = errors.iter().filter(|e| e.severity.as_deref() != Some("warning")).count();
        let mut e = Self::new(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed")
            .detail(if n == 1 { "1 field is invalid.".to_string() } else { format!("{n} fields are invalid.") });
        e.errors = errors;
        e
    }
    /// `422 validation_failed` with a single field error.
    pub fn field(pointer: &str, code: &'static str, message: impl Into<String>, params: Value) -> Self {
        Self::validation(vec![FieldError::new(pointer, code, message, params)])
    }
    /// `422 engine_infeasible`.
    pub fn infeasible(pointer: &str, code: &'static str, message: impl Into<String>) -> Self {
        let message = message.into();
        let mut e = Self::new(StatusCode::UNPROCESSABLE_ENTITY, "engine_infeasible").detail(message.clone());
        e.errors = vec![FieldError::new(pointer, code, message, json!({}))];
        e
    }
    /// `412 ledger_conflict` listing transactions appended since the client's version.
    pub fn ledger_conflict(current: i64, new_txs: Vec<TxRef>) -> Self {
        Self::new(StatusCode::PRECONDITION_FAILED, "ledger_conflict")
            .with("currentVersion", json!(current))
            .with("newTransactions", serde_json::to_value(new_txs).unwrap_or(Value::Array(vec![])))
    }
    pub fn rate_limited(secs: u64) -> Self {
        let mut e = Self::new(StatusCode::TOO_MANY_REQUESTS, "rate_limited")
            .detail(format!("Too many attempts. Wait {secs} seconds and try again."))
            .with("retryAfterSeconds", json!(secs));
        e.retry_after = Some(secs);
        e
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(e: sqlx::Error) -> Self {
        tracing::error!(error = %e, "database error");
        ApiError::internal()
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let this = *self.0;
        let (request_id, path) = request_context();
        let mut body = Map::new();
        body.insert("type".into(), json!(format!("https://tranche.dev/problems/{}", this.code.replace('_', "-"))));
        body.insert("title".into(), json!(this.title));
        body.insert("status".into(), json!(this.status.as_u16()));
        if let Some(d) = &this.detail {
            body.insert("detail".into(), json!(d));
        }
        if let Some(p) = path {
            body.insert("instance".into(), json!(p));
        }
        body.insert("code".into(), json!(this.code));
        body.insert("requestId".into(), json!(request_id));
        if !this.errors.is_empty() {
            body.insert("errors".into(), serde_json::to_value(&this.errors).unwrap_or(Value::Null));
        }
        for (k, v) in this.extra {
            body.insert(k, v);
        }
        if this.status.is_server_error() {
            tracing::error!(code = this.code, request_id = %body["requestId"], "request failed");
        }
        let mut resp = (this.status, axum::Json(Value::Object(body))).into_response();
        resp.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/problem+json"));
        if let Some(s) = this.retry_after {
            if let Ok(v) = HeaderValue::from_str(&s.to_string()) {
                resp.headers_mut().insert(header::RETRY_AFTER, v);
            }
        }
        resp
    }
}
