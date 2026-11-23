//! Small helpers: tokens and hashing, cursors, names, percentages, file kinds.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::Rng;
use serde::{de::DeserializeOwned, Serialize};
use sha2::{Digest, Sha256};

use crate::error::ApiError;

const BASE62: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

/// Random base62 string from the OS CSPRNG.
pub fn random_base62(len: usize) -> String {
    let mut rng = rand::rngs::OsRng;
    (0..len).map(|_| BASE62[rng.gen_range(0..BASE62.len())] as char).collect()
}

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, &mut b);
    b
}

pub fn sha256(data: &[u8]) -> Vec<u8> {
    Sha256::digest(data).to_vec()
}

/// New agent token `cfr_<4>_<32>` and its display prefix `cfr_<4>`.
pub fn new_agent_token() -> (String, String) {
    let prefix = format!("cfr_{}", random_base62(4));
    let token = format!("{prefix}_{}", random_base62(32));
    (token, prefix)
}

/// New share-link token (32 base62 chars) and its 4-char display prefix.
pub fn new_link_token() -> (String, String) {
    let token = random_base62(32);
    let prefix = token[..4].to_string();
    (token, prefix)
}

pub fn display_id(id: &uuid::Uuid) -> String {
    format!("r_{}", &id.simple().to_string()[..4])
}

/// floor(reached*100/total), raised to 1 for any reach, 100 only at full reach.
pub fn reach_pct(reached: u64, total: u64) -> i64 {
    if total == 0 || reached == 0 {
        return 0;
    }
    if reached >= total {
        return 100;
    }
    let p = (reached * 100 / total) as i64;
    p.clamp(1, 99)
}

pub fn encode_cursor<T: Serialize>(v: &T) -> String {
    URL_SAFE_NO_PAD.encode(serde_json::to_vec(v).unwrap_or_default())
}

pub fn decode_cursor<T: DeserializeOwned>(s: &str) -> Result<T, ApiError> {
    let bytes = URL_SAFE_NO_PAD.decode(s).map_err(|_| ApiError::validation("Invalid cursor."))?;
    serde_json::from_slice(&bytes).map_err(|_| ApiError::validation("Invalid cursor."))
}

/// Validates a file or folder name: 1..255 bytes, no slashes, backslashes or control characters,
/// not "." or "..", no leading/trailing whitespace.
pub fn validate_name(name: &str) -> Result<(), ApiError> {
    if name.is_empty() || name.len() > 255 {
        return Err(ApiError::validation("Names must be 1 to 255 characters."));
    }
    if name == "." || name == ".." {
        return Err(ApiError::validation("Names cannot be . or .."));
    }
    if name.chars().any(|c| c == '/' || c == '\\' || c.is_control()) {
        return Err(ApiError::validation("Names cannot contain slashes or control characters."));
    }
    if name.trim() != name {
        return Err(ApiError::validation("Names cannot start or end with spaces."));
    }
    if name == ".keep" {
        return Err(ApiError::validation("This name is reserved."));
    }
    Ok(())
}

/// Display path of a child under a parent display path ("/" for a source root).
pub fn child_path(parent: &str, name: &str) -> String {
    if parent == "/" {
        format!("/{name}")
    } else {
        format!("{parent}/{name}")
    }
}

/// Lowercased extension of a file name.
pub fn extension(name: &str) -> String {
    name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

/// Preview kind (contract enum) from a file name.
pub fn preview_kind(name: &str) -> &'static str {
    match extension(name).as_str() {
        "md" | "markdown" => "markdown",
        "csv" => "csv",
        "json" => "json",
        "txt" | "text" | "log" => "text",
        _ => "none",
    }
}

pub fn mime_for(name: &str) -> &'static str {
    match extension(name).as_str() {
        "md" | "markdown" => "text/markdown",
        "csv" => "text/csv",
        "json" => "application/json",
        "txt" | "text" | "log" => "text/plain",
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        _ => "application/octet-stream",
    }
}

pub const TEXT_CAP: usize = 262_144;

/// Extracted text for indexable types (text, markdown, csv, json), capped at 256 KiB on a char boundary.
/// Returns (text, truncated). NUL bytes are dropped (Postgres text cannot hold them).
pub fn extract_text(name: &str, bytes: &[u8]) -> Option<(String, bool)> {
    if preview_kind(name) == "none" {
        return None;
    }
    let mut s = String::from_utf8_lossy(bytes).replace('\0', "");
    let mut truncated = false;
    if s.len() > TEXT_CAP {
        let mut cut = TEXT_CAP;
        while !s.is_char_boundary(cut) {
            cut -= 1;
        }
        s.truncate(cut);
        truncated = true;
    }
    Some((s, truncated))
}

/// Escapes LIKE wildcards so user input matches literally (used with `ESCAPE '\'`).
pub fn like_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// `Content-Disposition: attachment` with an ASCII fallback and an RFC 5987 UTF-8 filename.
pub fn content_disposition(name: &str) -> String {
    let ascii: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || " .-_()".contains(c) { c } else { '_' })
        .collect();
    let mut enc = String::new();
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            enc.push(b as char);
        } else {
            enc.push_str(&format!("%{b:02X}"));
        }
    }
    format!("attachment; filename=\"{ascii}\"; filename*=UTF-8''{enc}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pct_rules() {
        assert_eq!(reach_pct(0, 10), 0);
        assert_eq!(reach_pct(1, 1000), 1);
        assert_eq!(reach_pct(999, 1000), 99);
        assert_eq!(reach_pct(10, 10), 100);
        assert_eq!(reach_pct(0, 0), 0);
    }

    #[test]
    fn names() {
        assert!(validate_name("Q3 close.csv").is_ok());
        for bad in ["", ".", "..", "a/b", "a\\b", "a\nb", " lead", ".keep"] {
            assert!(validate_name(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn tokens() {
        let (t, p) = new_agent_token();
        assert!(t.starts_with(&p) && t.len() == 4 + 4 + 1 + 32);
        let (l, lp) = new_link_token();
        assert_eq!(l.len(), 32);
        assert!(l.starts_with(&lp));
    }

    #[test]
    fn text_cap() {
        let big = "é".repeat(200_000);
        let (s, t) = extract_text("a.txt", big.as_bytes()).unwrap();
        assert!(t && s.len() <= TEXT_CAP);
        assert!(extract_text("a.bin", b"x").is_none());
    }

    #[test]
    fn disposition_is_safe() {
        let d = content_disposition("re\"port\r\n.csv");
        assert!(!d.contains('\r') && !d.contains('\n'));
        assert!(d.starts_with("attachment;"));
    }
}
