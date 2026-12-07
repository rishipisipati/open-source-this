//! `X-Request-Id` on every response, available to error bodies and log spans.

use axum::extract::Request;
use axum::http::{HeaderName, HeaderValue};
use axum::middleware::Next;
use axum::response::Response;
use rand::Rng;

pub static HEADER: HeaderName = HeaderName::from_static("x-request-id");

tokio::task_local! {
    static REQUEST_ID: String;
}

/// The id of the request being handled on this task ("" outside a request).
pub fn current() -> String {
    REQUEST_ID.try_with(Clone::clone).unwrap_or_default()
}

/// Request id stored in request extensions for the trace span.
#[derive(Clone, Debug)]
pub struct RequestId(pub String);

const ALPHABET: &[u8] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

fn generate() -> String {
    let mut rng = rand::thread_rng();
    (0..12)
        .map(|_| char::from(ALPHABET[rng.gen_range(0..ALPHABET.len())]))
        .collect()
}

/// Accept a well-formed incoming id (from a load balancer), otherwise mint one.
fn accept(incoming: Option<&HeaderValue>) -> Option<String> {
    let s = incoming?.to_str().ok()?;
    let ok = (8..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    ok.then(|| s.to_string())
}

pub async fn middleware(mut req: Request, next: Next) -> Response {
    let id = accept(req.headers().get(&HEADER)).unwrap_or_else(generate);
    req.extensions_mut().insert(RequestId(id.clone()));
    let mut res = REQUEST_ID.scope(id.clone(), next.run(req)).await;
    if let Ok(value) = HeaderValue::from_str(&id) {
        res.headers_mut().insert(HEADER.clone(), value);
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_ids_are_twelve_crockford_chars() {
        let id = generate();
        assert_eq!(id.len(), 12);
        assert!(id.bytes().all(|b| ALPHABET.contains(&b)));
    }

    #[test]
    fn only_sane_incoming_ids_are_kept() {
        assert_eq!(
            accept(Some(&HeaderValue::from_static("abc-123-def"))),
            Some("abc-123-def".into())
        );
        assert_eq!(accept(Some(&HeaderValue::from_static("short"))), None);
        assert_eq!(
            accept(Some(&HeaderValue::from_static("has spaces in it"))),
            None
        );
        assert_eq!(accept(None), None);
    }
}
