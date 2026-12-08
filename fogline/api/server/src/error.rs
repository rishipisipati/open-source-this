//! Typed API errors rendered as RFC 9457 `application/problem+json`.

use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use fogline_engine::moments::FieldError;
use serde::Serialize;

pub const PROBLEM_BASE: &str = "https://fogline.local/problems/";

#[derive(Debug, Clone, Serialize)]
pub struct Problem {
    #[serde(rename = "type")]
    pub kind: String,
    pub title: String,
    pub status: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<FieldError>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_after_s: Option<u64>,
}

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("unauthorized")]
    Unauthorized,
    #[error("bad credentials")]
    BadCredentials,
    #[error("forbidden: {0}")]
    Forbidden(&'static str),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("conflict: {0}")]
    Conflict(&'static str, String),
    #[error("validation failed")]
    Validation(Vec<FieldError>),
    #[error("bad json: {0}")]
    BadJson(String),
    #[error("bad gsi token")]
    BadGsiToken,
    #[error("payload too large")]
    TooLarge,
    #[error("rate limited")]
    RateLimited(u64),
    #[error("internal: {0}")]
    Internal(String),
}

impl ApiError {
    pub fn field(field: &str, message: impl Into<String>) -> ApiError {
        ApiError::Validation(vec![FieldError {
            field: field.to_string(),
            message: message.into(),
        }])
    }

    pub fn match_not_found(id: i64) -> ApiError {
        ApiError::NotFound(format!(
            "Match {id} does not exist. It may have been deleted."
        ))
    }

    pub fn problem(&self) -> Problem {
        let p = |status: StatusCode, slug: &str, title: &str| Problem {
            kind: format!("{PROBLEM_BASE}{slug}"),
            title: title.to_string(),
            status: status.as_u16(),
            detail: None,
            errors: Vec::new(),
            retry_after_s: None,
        };
        match self {
            ApiError::Unauthorized => {
                p(StatusCode::UNAUTHORIZED, "unauthorized", "Sign in required")
            }
            ApiError::BadCredentials => p(
                StatusCode::UNAUTHORIZED,
                "bad-credentials",
                "That email and password don't match.",
            ),
            ApiError::Forbidden(why) => Problem {
                detail: Some((*why).to_string()),
                ..p(
                    StatusCode::FORBIDDEN,
                    "forbidden",
                    "Cross-site request rejected",
                )
            },
            ApiError::NotFound(detail) => Problem {
                detail: Some(detail.clone()),
                ..p(StatusCode::NOT_FOUND, "not-found", "Match not found")
            },
            ApiError::Conflict(title, detail) => Problem {
                detail: Some(detail.clone()),
                ..p(StatusCode::CONFLICT, "conflict", title)
            },
            ApiError::Validation(errors) => Problem {
                errors: errors.clone(),
                ..p(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "validation",
                    "Some values are out of range",
                )
            },
            ApiError::BadJson(detail) => Problem {
                detail: Some(detail.clone()),
                ..p(
                    StatusCode::BAD_REQUEST,
                    "bad-json",
                    "Body is not valid JSON",
                )
            },
            ApiError::BadGsiToken => Problem {
                detail: Some(
                    "Download the config from Setup again after rotating the token.".into(),
                ),
                ..p(
                    StatusCode::UNAUTHORIZED,
                    "bad-gsi-token",
                    "GSI token missing or wrong",
                )
            },
            ApiError::TooLarge => p(
                StatusCode::PAYLOAD_TOO_LARGE,
                "too-large",
                "Payload too large",
            ),
            ApiError::RateLimited(secs) => Problem {
                retry_after_s: Some(*secs),
                ..p(
                    StatusCode::TOO_MANY_REQUESTS,
                    "rate-limited",
                    &format!("Too many attempts. Try again in {secs} seconds."),
                )
            },
            ApiError::Internal(_) => p(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                "Something went wrong on the server",
            ),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        if let ApiError::Internal(msg) = &self {
            tracing::error!(error = %msg, "internal error");
        }
        let problem = self.problem();
        let status =
            StatusCode::from_u16(problem.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let body = serde_json::to_vec(&problem).unwrap_or_default();
        let mut res = (status, body).into_response();
        res.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/problem+json"),
        );
        if let ApiError::RateLimited(secs) = self {
            if let Ok(v) = HeaderValue::from_str(&secs.to_string()) {
                res.headers_mut().insert(header::RETRY_AFTER, v);
            }
        }
        res
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(e: sqlx::Error) -> Self {
        ApiError::Internal(format!("database: {e}"))
    }
}

pub type ApiResult<T> = Result<T, ApiError>;
