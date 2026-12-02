//! Repositories: compile-checked sqlx queries, one module per table group. No business rules here.

pub mod auth;
pub mod campaigns;
pub mod creators;
pub mod overview;
pub mod requests;
pub mod rules;
pub mod sim;

use chrono::{DateTime, Utc};

/// Opaque keyset cursor `(timestamp, id)` encoded as base64url JSON.
pub fn encode_cursor(t: DateTime<Utc>, id: i64) -> String {
    use base64::Engine;
    let json = serde_json::json!({ "t": t.to_rfc3339(), "id": id }).to_string();
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(json)
}

pub fn decode_cursor(s: &str) -> Option<(DateTime<Utc>, i64)> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(s).ok()?;
    let v: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let t = DateTime::parse_from_rfc3339(v.get("t")?.as_str()?).ok()?.with_timezone(&Utc);
    Some((t, v.get("id")?.as_i64()?))
}
