//! CSRF defence for cookie-authenticated unsafe methods.
//!
//! SameSite=Lax already keeps the cookie off cross-site subresource and form POSTs; on top
//! of that every unsafe request must (1) come from an allowed Origin (the same host, or an
//! origin listed in `HEISEN_ALLOWED_ORIGINS`) and (2) carry a JSON body if it carries one,
//! which cross-site forms cannot send without a CORS preflight.

use axum::extract::{Request, State};
use axum::http::{header, HeaderMap};
use axum::middleware::Next;
use axum::response::Response;

use crate::config::Config;
use crate::error::ApiError;
use crate::state::AppState;

pub async fn guard(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Result<Response, ApiError> {
    if !req.method().is_safe() {
        check(&state.config, req.headers())?;
    }
    Ok(next.run(req).await)
}

fn host_of_origin(origin: &str) -> Option<&str> {
    let (_, rest) = origin.split_once("://")?;
    Some(rest.trim_end_matches('/'))
}

fn request_host<'a>(config: &Config, headers: &'a HeaderMap) -> Option<&'a str> {
    let forwarded = (config.trusted_proxy_hops > 0)
        .then(|| headers.get("x-forwarded-host"))
        .flatten();
    forwarded
        .or_else(|| headers.get(header::HOST))
        .and_then(|v| v.to_str().ok())
        .map(|h| h.split(',').next().unwrap_or(h).trim())
}

pub fn check(config: &Config, headers: &HeaderMap) -> Result<(), ApiError> {
    if let Some(ct) = headers.get(header::CONTENT_TYPE) {
        let media = ct
            .to_str()
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        if !media.eq_ignore_ascii_case("application/json") {
            return Err(ApiError::UnsupportedMediaType(
                "Send JSON with Content-Type application/json.".to_string(),
            ));
        }
    }
    let forbidden = || ApiError::Forbidden("Cross-site request blocked.".to_string());
    match headers.get(header::ORIGIN) {
        Some(origin) => {
            let origin = origin
                .to_str()
                .map_err(|_| forbidden())?
                .trim_end_matches('/');
            if config.allowed_origins.iter().any(|o| o == origin) {
                return Ok(());
            }
            let same_host = matches!(
                (host_of_origin(origin), request_host(config, headers)),
                (Some(o), Some(h)) if o.eq_ignore_ascii_case(h)
            );
            if same_host {
                Ok(())
            } else {
                Err(forbidden())
            }
        }
        // Browsers send Origin on every cross-origin unsafe request; without it, rely on
        // Fetch Metadata when present (non-browser clients send neither).
        None => match headers.get("sec-fetch-site").and_then(|v| v.to_str().ok()) {
            Some("same-origin" | "none") | None => Ok(()),
            Some(_) => Err(forbidden()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in pairs {
            h.insert(*k, HeaderValue::from_static(v));
        }
        h
    }

    fn cfg() -> Config {
        Config::for_tests("postgres://unused")
    }

    #[test]
    fn same_host_and_allowed_origins_pass() {
        let h = headers(&[
            ("host", "heisen.example.com"),
            ("origin", "https://heisen.example.com"),
        ]);
        assert!(check(&cfg(), &h).is_ok());
        let h = headers(&[
            ("host", "127.0.0.1:8080"),
            ("origin", "http://localhost:5173"),
        ]);
        assert!(check(&cfg(), &h).is_ok());
    }

    #[test]
    fn foreign_origin_is_forbidden() {
        let h = headers(&[
            ("host", "heisen.example.com"),
            ("origin", "https://evil.example"),
        ]);
        assert!(matches!(check(&cfg(), &h), Err(ApiError::Forbidden(_))));
        let h = headers(&[("host", "heisen.example.com"), ("origin", "null")]);
        assert!(matches!(check(&cfg(), &h), Err(ApiError::Forbidden(_))));
    }

    #[test]
    fn fetch_metadata_without_origin() {
        assert!(check(&cfg(), &headers(&[("sec-fetch-site", "cross-site")])).is_err());
        assert!(check(&cfg(), &headers(&[("sec-fetch-site", "same-origin")])).is_ok());
        assert!(check(&cfg(), &HeaderMap::new()).is_ok());
    }

    #[test]
    fn form_content_types_are_rejected() {
        let h = headers(&[("content-type", "application/x-www-form-urlencoded")]);
        assert!(matches!(
            check(&cfg(), &h),
            Err(ApiError::UnsupportedMediaType(_))
        ));
        let h = headers(&[("content-type", "application/json; charset=utf-8")]);
        assert!(check(&cfg(), &h).is_ok());
    }
}
