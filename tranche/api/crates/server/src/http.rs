//! HTTP plumbing: request ids, CSRF, JSON bodies, ETags / If-Match, cursors, field validation.

use std::net::SocketAddr;

use axum::body::Body;
use axum::extract::{ConnectInfo, FromRequest, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use base64::Engine;
use chrono::NaiveDate;
use serde_json::{json, Value};
use tracing::Instrument;
use tranche_engine::num::{decimal_places, parse_decimal, Q};
use uuid::Uuid;

use crate::dto::FieldError;
use crate::error::ApiError;
use crate::AppState;

tokio::task_local! {
    static CTX: (String, String);
}

/// The current request id and path (inside a request), for problem bodies.
pub fn request_context() -> (String, Option<String>) {
    CTX.try_with(|c| (c.0.clone(), Some(c.1.clone()))).unwrap_or_else(|_| (new_request_id(), None))
}

fn new_request_id() -> String {
    Uuid::now_v7().simple().to_string().to_uppercase()
}

/// Assigns a request id (honouring an incoming `X-Request-Id`), exposes it to handlers and errors,
/// and echoes it on the response.
pub async fn request_id(req: Request, next: Next) -> Response {
    let id = req
        .headers()
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .filter(|s| !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        .map(str::to_string)
        .unwrap_or_else(new_request_id);
    let path = req.uri().path().to_string();
    let span = tracing::info_span!("request", request_id = %id, method = %req.method(), path = %path);
    let mut resp = CTX.scope((id.clone(), path), next.run(req)).instrument(span).await;
    if let Ok(v) = HeaderValue::from_str(&id) {
        resp.headers_mut().insert("x-request-id", v);
    }
    resp
}

/// CSRF (ADR D2): mutating requests need an allowed `Origin` and a JSON (or multipart for the
/// import upload) body.
pub async fn csrf(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let m = req.method();
    if !(m == Method::POST || m == Method::PUT || m == Method::PATCH || m == Method::DELETE) {
        return next.run(req).await;
    }
    let origin_ok = req
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(|o| state.cfg.origin_allowed(o))
        .unwrap_or(false);
    let has_body = req
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .map(|n| n > 0)
        .unwrap_or_else(|| req.headers().contains_key(header::TRANSFER_ENCODING));
    let ct = req.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_ascii_lowercase();
    let is_upload = req.uri().path().ends_with("/imports");
    let ct_ok = if is_upload {
        ct.starts_with("multipart/form-data")
    } else {
        if ct.is_empty() { !has_body } else { ct.starts_with("application/json") }
    };
    if !origin_ok || !ct_ok {
        return ApiError::new(StatusCode::FORBIDDEN, "csrf_rejected")
            .detail("Mutating requests must come from the Tranche web app (Origin) with a JSON body.")
            .into_response();
    }
    next.run(req).await
}

/// JSON body extractor whose rejection is a `400 bad_request` problem.
pub struct ApiJson<T>(pub T);

impl<S, T> FromRequest<S> for ApiJson<T>
where
    T: serde::de::DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = ApiError;
    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        match axum::Json::<T>::from_request(req, state).await {
            Ok(axum::Json(v)) => Ok(ApiJson(v)),
            Err(e) => Err(ApiError::bad_request(e.body_text())),
        }
    }
}

/// An optional JSON body: empty → `None`.
pub async fn optional_json(body: Body) -> Result<Option<Value>, ApiError> {
    let bytes = axum::body::to_bytes(body, 1024 * 1024).await.map_err(|_| ApiError::bad_request("Body too large."))?;
    if bytes.iter().all(|b| b.is_ascii_whitespace()) {
        return Ok(None);
    }
    serde_json::from_slice(&bytes).map(Some).map_err(|e| ApiError::bad_request(format!("Malformed JSON: {e}")))
}

/// Client IP for throttling and session records.
///
/// `trusted_hops` is the number of reverse proxies in front of the API that append the address
/// they received the request from to `X-Forwarded-For` (`TRANCHE_TRUSTED_PROXY_HOPS`):
/// - `0` (default): the header is ignored (anyone can send it) and the socket peer is used;
/// - `N`: the N-th address from the right of `X-Forwarded-For` (all header lines, in order) is
///   used: entries to its left were supplied by the client and are never trusted. When the header
///   has fewer than N entries the request did not come through the expected proxies, so the
///   socket peer is used.
pub fn client_ip(headers: &HeaderMap, conn: Option<&ConnectInfo<SocketAddr>>, trusted_hops: usize) -> String {
    let peer = || conn.map(|c| c.0.ip().to_string()).unwrap_or_else(|| "unknown".into());
    if trusted_hops == 0 {
        return peer();
    }
    let hops: Vec<&str> = headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .map(str::trim)
        .collect();
    if hops.len() < trusted_hops {
        return peer();
    }
    let ip = hops[hops.len() - trusted_hops];
    match ip.parse::<std::net::IpAddr>() {
        Ok(a) => a.to_string(),
        Err(_) => peer(),
    }
}

/// The client IP as an extractor (never rejects), honouring `TRANCHE_TRUSTED_PROXY_HOPS`.
pub struct ClientIp(pub String);

impl axum::extract::FromRequestParts<AppState> for ClientIp {
    type Rejection = std::convert::Infallible;
    async fn from_request_parts(parts: &mut axum::http::request::Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let conn = parts.extensions.get::<ConnectInfo<SocketAddr>>();
        Ok(ClientIp(client_ip(&parts.headers, conn, state.cfg.trusted_proxy_hops)))
    }
}

/// Parses `If-Match: "<n>"` (also `W/"n"` or bare `n`). Missing → 428; unparsable → `None`.
pub fn if_match(headers: &HeaderMap) -> Result<Option<i64>, ApiError> {
    let raw = headers.get(header::IF_MATCH).ok_or_else(ApiError::precondition_required)?;
    let s = raw.to_str().unwrap_or("").trim();
    let s = s.strip_prefix("W/").unwrap_or(s).trim_matches('"');
    Ok(s.parse::<i64>().ok())
}

/// `ETag: "<n>"` header value.
pub fn etag(n: i64) -> (header::HeaderName, String) {
    (header::ETAG, format!("\"{n}\""))
}

/// Opaque keyset cursor bound to a filter fingerprint.
pub fn encode_cursor(key: Value, filters: &str) -> String {
    let body = json!({ "k": key, "f": fingerprint(filters) });
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(body.to_string())
}

pub fn decode_cursor(cursor: &str, filters: &str) -> Result<Value, ApiError> {
    let invalid = || ApiError::new(StatusCode::BAD_REQUEST, "cursor_invalid").detail("This cursor was issued for different filters. Start from the first page.");
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(cursor).map_err(|_| invalid())?;
    let v: Value = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
    if v.get("f").and_then(Value::as_str) != Some(fingerprint(filters).as_str()) {
        return Err(invalid());
    }
    v.get("k").cloned().ok_or_else(invalid)
}

fn fingerprint(s: &str) -> String {
    // FNV-1a 32-bit, hex.
    let mut h: u32 = 0x811c9dc5;
    for b in s.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(0x01000193);
    }
    format!("{h:08x}")
}

/// Parses a `YYYY-MM-DD` query value (400 on failure).
pub fn query_date(v: Option<&str>, name: &str) -> Result<Option<NaiveDate>, ApiError> {
    match v {
        None | Some("") => Ok(None),
        Some(s) => NaiveDate::parse_from_str(s, "%Y-%m-%d").map(Some).map_err(|_| ApiError::bad_request(format!("`{name}` must be a date like 2026-11-12."))),
    }
}

pub fn query_uuid(v: Option<&str>, name: &str) -> Result<Option<Uuid>, ApiError> {
    match v {
        None | Some("") => Ok(None),
        Some(s) => Uuid::parse_str(s).map(Some).map_err(|_| ApiError::bad_request(format!("`{name}` must be a UUID."))),
    }
}

/// A 201/200 JSON response with extra headers.
pub fn json_with(status: StatusCode, headers: Vec<(header::HeaderName, String)>, body: impl serde::Serialize) -> Response {
    let mut resp = (status, axum::Json(body)).into_response();
    for (k, v) in headers {
        if let Ok(v) = HeaderValue::from_str(&v) {
            resp.headers_mut().insert(k, v);
        }
    }
    resp
}

// ------------------------------------------------------------------ field validation

/// Money pattern `^\d{1,18}(\.\d{1,2})?$`.
pub fn is_money(s: &str) -> bool {
    pattern_ok(s, 18, 2)
}
/// Price pattern `^\d{1,14}(\.\d{1,6})?$`.
pub fn is_price(s: &str) -> bool {
    pattern_ok(s, 14, 6)
}
/// Ratio pattern `^\d{1,6}(\.\d{1,10})?$`.
pub fn is_ratio(s: &str) -> bool {
    pattern_ok(s, 6, 10)
}

fn pattern_ok(s: &str, int_max: usize, dp_max: usize) -> bool {
    let (i, f) = match s.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (s, None),
    };
    let int_ok = !i.is_empty() && i.len() <= int_max && i.bytes().all(|b| b.is_ascii_digit());
    let frac_ok = match f {
        None => true,
        Some(f) => !f.is_empty() && f.len() <= dp_max && f.bytes().all(|b| b.is_ascii_digit()),
    };
    int_ok && frac_ok
}

pub const MAX_SAFE_INT: i64 = 9_007_199_254_740_991;

/// Collects field errors while reading a JSON object.
pub struct Fields<'a> {
    v: &'a Value,
    prefix: String,
    pub errs: Vec<FieldError>,
}

impl<'a> Fields<'a> {
    pub fn new(v: &'a Value, prefix: &str) -> Self {
        Fields { v, prefix: prefix.to_string(), errs: vec![] }
    }
    pub fn ptr(&self, k: &str) -> String {
        format!("{}/{}", self.prefix, k)
    }
    pub fn raw(&self, k: &str) -> Option<&'a Value> {
        self.v.get(k).filter(|x| !x.is_null())
    }
    pub fn present(&self, k: &str) -> bool {
        self.raw(k).is_some()
    }
    pub fn push(&mut self, k: &str, code: &str, msg: impl Into<String>, params: Value) {
        let p = if k.is_empty() { self.prefix.clone() } else { self.ptr(k) };
        if !self.errs.iter().any(|e| e.pointer == p) {
            self.errs.push(FieldError::new(&p, code, msg, params));
        }
    }
    pub fn has_error(&self, k: &str) -> bool {
        let p = self.ptr(k);
        self.errs.iter().any(|e| e.pointer == p)
    }
    pub fn required(&mut self, k: &str, msg: &str) {
        self.push(k, "required", msg, json!({}));
    }

    /// Optional trimmed string with a max length (chars).
    pub fn str_opt(&mut self, k: &str, max: usize, too_long: &str) -> Option<String> {
        match self.raw(k) {
            None => None,
            Some(Value::String(s)) => {
                let t = s.trim();
                if t.chars().count() > max {
                    self.push(k, "too_long", too_long.replace("{n}", &t.chars().count().to_string()), json!({"max": max, "length": t.chars().count()}));
                    None
                } else if t.is_empty() {
                    None
                } else {
                    Some(t.to_string())
                }
            }
            Some(_) => {
                self.push(k, "invalid_format", "Enter text.", json!({}));
                None
            }
        }
    }
    pub fn str_req(&mut self, k: &str, max: usize, req_msg: &str, too_long: &str) -> Option<String> {
        let had_error = self.has_error(k);
        let s = self.str_opt(k, max, too_long);
        if s.is_none() && !had_error && !self.has_error(k) {
            self.required(k, req_msg);
        }
        s
    }
    pub fn enum_opt(&mut self, k: &str, allowed: &[&str], msg: &str) -> Option<String> {
        match self.raw(k) {
            None => None,
            Some(Value::String(s)) if allowed.contains(&s.as_str()) => Some(s.clone()),
            Some(_) => {
                self.push(k, "invalid_format", msg, json!({"allowed": allowed}));
                None
            }
        }
    }
    pub fn enum_req(&mut self, k: &str, allowed: &[&str], msg: &str) -> Option<String> {
        if !self.present(k) {
            self.required(k, msg);
            return None;
        }
        self.enum_opt(k, allowed, msg)
    }
    pub fn int_opt(&mut self, k: &str, min: i64, max: i64, msg: &str) -> Option<i64> {
        match self.raw(k) {
            None => None,
            Some(v) => match v.as_i64() {
                Some(n) if n >= min && n <= max => Some(n),
                Some(n) => {
                    self.push(k, "out_of_range", msg, json!({"min": min, "max": max, "value": n}));
                    None
                }
                None => {
                    self.push(k, "invalid_format", msg, json!({}));
                    None
                }
            },
        }
    }
    pub fn int_req(&mut self, k: &str, min: i64, max: i64, msg: &str) -> Option<i64> {
        if !self.present(k) {
            self.required(k, msg);
            return None;
        }
        self.int_opt(k, min, max, msg)
    }
    pub fn bool_opt(&mut self, k: &str) -> Option<bool> {
        match self.raw(k) {
            None => None,
            Some(Value::Bool(b)) => Some(*b),
            Some(_) => {
                self.push(k, "invalid_format", "Choose yes or no.", json!({}));
                None
            }
        }
    }
    pub fn uuid_opt(&mut self, k: &str, msg: &str) -> Option<Uuid> {
        match self.raw(k) {
            None => None,
            Some(Value::String(s)) => match Uuid::parse_str(s) {
                Ok(u) => Some(u),
                Err(_) => {
                    self.push(k, "invalid_format", msg, json!({}));
                    None
                }
            },
            Some(_) => {
                self.push(k, "invalid_format", msg, json!({}));
                None
            }
        }
    }
    pub fn uuid_req(&mut self, k: &str, msg: &str) -> Option<Uuid> {
        if !self.present(k) {
            self.required(k, msg);
            return None;
        }
        self.uuid_opt(k, msg)
    }
    pub fn date_opt(&mut self, k: &str, msg: &str) -> Option<NaiveDate> {
        match self.raw(k) {
            None => None,
            Some(Value::String(s)) => match NaiveDate::parse_from_str(s, "%Y-%m-%d") {
                Ok(d) if s.len() == 10 => Some(d),
                _ => {
                    self.push(k, "invalid_format", msg, json!({}));
                    None
                }
            },
            Some(_) => {
                self.push(k, "invalid_format", msg, json!({}));
                None
            }
        }
    }
    pub fn date_req(&mut self, k: &str, req_msg: &str, fmt_msg: &str) -> Option<NaiveDate> {
        if !self.present(k) {
            self.required(k, req_msg);
            return None;
        }
        self.date_opt(k, fmt_msg)
    }
    /// A decimal string matching `check`; returns (exact value, original string).
    pub fn decimal_opt(&mut self, k: &str, check: fn(&str) -> bool, msg: &str) -> Option<(Q, String)> {
        match self.raw(k) {
            None => None,
            Some(Value::String(s)) if check(s) => parse_decimal(s).map(|q| (q, s.clone())),
            Some(_) => {
                self.push(k, "invalid_format", msg, json!({}));
                None
            }
        }
    }
    pub fn decimal_req(&mut self, k: &str, check: fn(&str) -> bool, req_msg: &str, fmt_msg: &str) -> Option<(Q, String)> {
        if !self.present(k) {
            self.required(k, req_msg);
            return None;
        }
        self.decimal_opt(k, check, fmt_msg)
    }
}

/// Number of decimal places, re-exported for callers validating ≤ n dp.
pub fn dp(s: &str) -> usize {
    decimal_places(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xff(values: &[&str]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for v in values {
            h.append("x-forwarded-for", HeaderValue::from_str(v).unwrap());
        }
        h
    }

    #[test]
    fn client_ip_ignores_forwarded_for_without_trusted_proxies() {
        let peer = ConnectInfo(SocketAddr::from(([10, 0, 0, 7], 41000)));
        // Default (0 hops): a client-supplied header is ignored; the socket peer wins.
        assert_eq!(client_ip(&xff(&["203.0.113.9"]), Some(&peer), 0), "10.0.0.7");
        assert_eq!(client_ip(&HeaderMap::new(), Some(&peer), 0), "10.0.0.7");
        assert_eq!(client_ip(&HeaderMap::new(), None, 0), "unknown");
    }

    #[test]
    fn client_ip_takes_nth_from_the_right() {
        let peer = ConnectInfo(SocketAddr::from(([10, 0, 0, 7], 41000)));
        // nginx (1 hop) appends the real client: a spoofed left entry is ignored.
        assert_eq!(client_ip(&xff(&["1.1.1.1, 198.51.100.4"]), Some(&peer), 1), "198.51.100.4");
        // CloudFront appends the viewer, the ALB appends CloudFront: 2 hops.
        assert_eq!(client_ip(&xff(&["1.1.1.1, 2.2.2.2, 198.51.100.4, 130.176.0.1"]), Some(&peer), 2), "198.51.100.4");
        // Several header lines are one list, in order.
        assert_eq!(client_ip(&xff(&["1.1.1.1", "198.51.100.4, 130.176.0.1"]), Some(&peer), 2), "198.51.100.4");
        // Fewer entries than trusted hops → the request bypassed a proxy: use the peer.
        assert_eq!(client_ip(&xff(&["198.51.100.4"]), Some(&peer), 2), "10.0.0.7");
        assert_eq!(client_ip(&HeaderMap::new(), Some(&peer), 1), "10.0.0.7");
        // Garbage in the trusted slot → the peer.
        assert_eq!(client_ip(&xff(&["1.1.1.1, not-an-ip"]), Some(&peer), 1), "10.0.0.7");
        // IPv6 is normalised.
        assert_eq!(client_ip(&xff(&["2001:DB8::1"]), Some(&peer), 1), "2001:db8::1");
    }
}
