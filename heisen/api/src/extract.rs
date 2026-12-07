//! Extractors whose rejections are problem+json, plus shared query parameter parsing.

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{FromRequest, FromRequestParts, Path, Query, Request};
use axum::http::request::Parts;
use axum::http::StatusCode;
use axum::Json;
use serde::de::DeserializeOwned;
use serde::Deserialize;

use crate::error::ApiError;

/// `Json<T>`: syntax errors are 400, shape errors 422, wrong content type 415.
pub struct ApiJson<T>(pub T);

impl<T, S> FromRequest<S> for ApiJson<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        match Json::<T>::from_request(req, state).await {
            Ok(Json(value)) => Ok(Self(value)),
            Err(JsonRejection::JsonDataError(e)) => Err(ApiError::Validation {
                detail: e.body_text(),
                errors: Vec::new(),
            }),
            Err(JsonRejection::MissingJsonContentType(_)) => Err(ApiError::UnsupportedMediaType(
                "Send JSON with Content-Type application/json.".to_string(),
            )),
            Err(JsonRejection::BytesRejection(e))
                if e.status() == StatusCode::PAYLOAD_TOO_LARGE =>
            {
                Err(ApiError::TooLarge("Request body is too large.".to_string()))
            }
            Err(e) => Err(ApiError::bad_request(e.body_text())),
        }
    }
}

/// `Query<T>` with 400 on malformed parameters.
pub struct ApiQuery<T>(pub T);

impl<T, S> FromRequestParts<S> for ApiQuery<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        Query::<T>::from_request_parts(parts, state)
            .await
            .map(|Query(v)| Self(v))
            .map_err(|e: QueryRejection| ApiError::bad_request(e.body_text()))
    }
}

/// `Path<T>` with 400 on malformed segments (e.g. a non-numeric id).
pub struct ApiPath<T>(pub T);

impl<T, S> FromRequestParts<S> for ApiPath<T>
where
    T: DeserializeOwned + Send,
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        Path::<T>::from_request_parts(parts, state)
            .await
            .map(|Path(v)| Self(v))
            .map_err(|e: PathRejection| ApiError::bad_request(e.body_text()))
    }
}

/// Validated `window` query parameter (7, 14, 30 or 90 days; default 30).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window(pub u16);

impl Window {
    pub const DEFAULT: Window = Window(30);

    pub fn parse(raw: Option<&str>) -> Result<Self, ApiError> {
        match raw {
            None | Some("") => Ok(Self::DEFAULT),
            Some(s) => s
                .parse::<u16>()
                .ok()
                .filter(|w| engine::WINDOWS.contains(w))
                .map(Window)
                .ok_or_else(|| ApiError::bad_request("window must be one of 7, 14, 30, 90.")),
        }
    }

    pub fn days(self) -> i16 {
        i16::try_from(self.0).unwrap_or(30)
    }
}

#[derive(Debug, Deserialize)]
pub struct WindowQuery {
    pub window: Option<String>,
}

impl WindowQuery {
    pub fn window(&self) -> Result<Window, ApiError> {
        Window::parse(self.window.as_deref())
    }
}

/// Parse an optional integer query parameter within bounds.
pub fn bounded(
    name: &str,
    raw: Option<&str>,
    default: i64,
    min: i64,
    max: i64,
) -> Result<i64, ApiError> {
    match raw {
        None | Some("") => Ok(default),
        Some(s) => s
            .parse::<i64>()
            .ok()
            .filter(|v| (min..=max).contains(v))
            .ok_or_else(|| {
                ApiError::bad_request(format!(
                    "{name} must be an integer between {min} and {max}."
                ))
            }),
    }
}

/// Decode a raw query string into (key, value) pairs, keeping repeats (`status=a&status=b`).
pub fn query_pairs(raw: Option<&str>) -> Vec<(String, String)> {
    raw.map(|q| form_urlencoded::parse(q.as_bytes()).into_owned().collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_accepts_only_known_values() {
        assert_eq!(Window::parse(None).ok(), Some(Window(30)));
        assert_eq!(Window::parse(Some("7")).ok(), Some(Window(7)));
        assert!(Window::parse(Some("8")).is_err());
        assert!(Window::parse(Some("x")).is_err());
    }

    #[test]
    fn bounded_checks_range() {
        assert_eq!(bounded("limit", None, 100, 1, 200).ok(), Some(100));
        assert_eq!(bounded("limit", Some("5"), 100, 1, 200).ok(), Some(5));
        assert!(bounded("limit", Some("0"), 100, 1, 200).is_err());
        assert!(bounded("limit", Some("201"), 100, 1, 200).is_err());
    }

    #[test]
    fn query_pairs_keeps_repeats() {
        let pairs = query_pairs(Some("status=flaky&status=broken&q=a%20b"));
        assert_eq!(pairs.len(), 3);
        assert_eq!(pairs[2], ("q".to_string(), "a b".to_string()));
    }
}
