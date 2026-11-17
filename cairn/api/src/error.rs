//! Typed API errors rendered as RFC 9457 `application/problem+json`.

use std::collections::BTreeMap;

use axum::extract::rejection::JsonRejection;
use axum::extract::{FromRequest, Request};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::de::DeserializeOwned;
use serde::Serialize;

pub type ApiResult<T> = Result<T, ApiError>;

#[derive(Debug)]
pub enum ApiError {
    Validation { detail: String, errors: BTreeMap<String, Vec<String>> },
    Problem { status: StatusCode, slug: &'static str, title: &'static str, detail: String },
    RateLimited { retry_after: u64 },
    Internal(String),
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Problem {
    #[serde(rename = "type")]
    pub type_: String,
    pub title: String,
    pub status: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub errors: Option<BTreeMap<String, Vec<String>>>,
}

impl ApiError {
    fn problem(status: StatusCode, slug: &'static str, title: &'static str, detail: impl Into<String>) -> Self {
        ApiError::Problem { status, slug, title, detail: detail.into() }
    }
    pub fn unauthenticated() -> Self {
        Self::problem(StatusCode::UNAUTHORIZED, "unauthenticated", "Sign in required", "Your session has ended. Sign in again.")
    }
    pub fn invalid_credentials() -> Self {
        Self::problem(
            StatusCode::UNAUTHORIZED,
            "invalid-credentials",
            "Email or password is not right",
            "Email or password is not right. Check them and try again.",
        )
    }
    pub fn forbidden() -> Self {
        Self::problem(StatusCode::FORBIDDEN, "forbidden", "Admins only", "Only an admin can do this.")
    }
    pub fn bad_origin() -> Self {
        Self::problem(StatusCode::FORBIDDEN, "bad-origin", "Request origin not allowed", "This request did not come from the Cairn app.")
    }
    pub fn not_found() -> Self {
        Self::problem(StatusCode::NOT_FOUND, "not-found", "Not found", "That record does not exist or is not in your classes.")
    }
    pub fn bad_request(detail: impl Into<String>) -> Self {
        Self::problem(StatusCode::BAD_REQUEST, "bad-request", "Bad request", detail)
    }
    pub fn unsupported_media() -> Self {
        Self::problem(StatusCode::UNSUPPORTED_MEDIA_TYPE, "bad-request", "Send JSON", "Request bodies must be application/json.")
    }
    pub fn conflict(slug: &'static str, title: &'static str, detail: impl Into<String>) -> Self {
        Self::problem(StatusCode::CONFLICT, slug, title, detail)
    }
    pub fn no_open_window() -> Self {
        Self::problem(
            StatusCode::UNPROCESSABLE_ENTITY,
            "no-open-window",
            "No screening window is open",
            "Screenings can only start while a screening window is open.",
        )
    }
    pub fn no_baseline() -> Self {
        Self::problem(
            StatusCode::UNPROCESSABLE_ENTITY,
            "no-baseline",
            "No baseline yet",
            "This student needs a completed test before a goal can be set.",
        )
    }
    pub fn validation(field: &str, msg: impl Into<String>) -> Self {
        let msg = msg.into();
        let mut errors = BTreeMap::new();
        errors.insert(field.to_string(), vec![msg.clone()]);
        ApiError::Validation { detail: msg, errors }
    }
    pub fn validation_map(errors: BTreeMap<String, Vec<String>>) -> Self {
        let detail = errors.values().flatten().next().cloned().unwrap_or_else(|| "Some fields need attention.".into());
        ApiError::Validation { detail, errors }
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(e: sqlx::Error) -> Self {
        ApiError::Internal(e.to_string())
    }
}

impl From<serde_json::Error> for ApiError {
    fn from(e: serde_json::Error) -> Self {
        ApiError::Internal(e.to_string())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, body, retry) = match self {
            ApiError::Validation { detail, errors } => (
                StatusCode::UNPROCESSABLE_ENTITY,
                Problem {
                    type_: "urn:cairn:problem:validation".into(),
                    title: "Some fields need attention".into(),
                    status: 422,
                    detail: Some(detail),
                    errors: Some(errors),
                },
                None,
            ),
            ApiError::Problem { status, slug, title, detail } => (
                status,
                Problem {
                    type_: format!("urn:cairn:problem:{slug}"),
                    title: title.into(),
                    status: status.as_u16(),
                    detail: Some(detail),
                    errors: None,
                },
                None,
            ),
            ApiError::RateLimited { retry_after } => (
                StatusCode::TOO_MANY_REQUESTS,
                Problem {
                    type_: "urn:cairn:problem:rate-limited".into(),
                    title: "Too many attempts".into(),
                    status: 429,
                    detail: Some("Wait a minute, then try again.".into()),
                    errors: None,
                },
                Some(retry_after),
            ),
            ApiError::Internal(msg) => {
                tracing::error!(error = %msg, "internal error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Problem {
                        type_: "urn:cairn:problem:internal".into(),
                        title: "Something went wrong".into(),
                        status: 500,
                        detail: Some("Something went wrong on the server. Try again.".into()),
                        errors: None,
                    },
                    None,
                )
            }
        };
        let json = serde_json::to_vec(&body).unwrap_or_default();
        let mut res = (status, json).into_response();
        res.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/problem+json"));
        if let Some(r) = retry {
            if let Ok(v) = HeaderValue::from_str(&r.to_string()) {
                res.headers_mut().insert(header::RETRY_AFTER, v);
            }
        }
        res
    }
}

/// JSON body extractor whose rejections are problem+json.
pub struct ApiJson<T>(pub T);

impl<S, T> FromRequest<S> for ApiJson<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        match axum::Json::<T>::from_request(req, state).await {
            Ok(axum::Json(v)) => Ok(ApiJson(v)),
            Err(JsonRejection::MissingJsonContentType(_)) => Err(ApiError::unsupported_media()),
            Err(JsonRejection::JsonDataError(e)) => Err(ApiError::validation("body", e.body_text())),
            Err(JsonRejection::JsonSyntaxError(_)) => Err(ApiError::bad_request("The request body is not valid JSON.")),
            Err(e) => Err(ApiError::bad_request(e.body_text())),
        }
    }
}

/// Is this a unique/exclusion violation on the named constraint (or any, if None)?
pub fn is_constraint(e: &sqlx::Error, code: &str, constraint: Option<&str>) -> bool {
    if let sqlx::Error::Database(db) = e {
        let code_ok = db.code().map(|c| c == code).unwrap_or(false);
        let name_ok = match constraint {
            None => true,
            Some(n) => db.constraint() == Some(n),
        };
        return code_ok && name_ok;
    }
    false
}

pub fn parse_uuid(s: &str) -> ApiResult<uuid::Uuid> {
    uuid::Uuid::parse_str(s).map_err(|_| ApiError::not_found())
}
