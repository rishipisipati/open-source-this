//! Failure-message normalization: strip the volatile parts so equal failures group together.
//!
//! Replacements, applied left to right at each position:
//! `<path>` file paths and URLs, `<ts>` dates/times, `<hex>` UUIDs, `0x…` literals and long
//! mixed hex runs (SHAs, ids), `<num>` any remaining digit run (with an optional fraction).
//! Whitespace runs collapse to one space.

use sha2::{Digest, Sha256};

/// Grouping key of a failure message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NormalizedMessage {
    pub text: String,
    /// sha256 of `text`.
    pub hash: [u8; 32],
}

/// Normalize a raw failure message (see module docs).
pub fn normalize(message: &str) -> NormalizedMessage {
    let collapsed = message.split_whitespace().collect::<Vec<_>>().join(" ");
    let b = collapsed.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let at_token_start = i == 0 || is_delim(b[i - 1]);
        let after_alnum = i > 0 && b[i - 1].is_ascii_alphanumeric();
        if at_token_start {
            if let Some(end) = path_token(b, i) {
                out.extend_from_slice(b"<path>");
                i = end;
                continue;
            }
        }
        if !after_alnum {
            if let Some(end) = timestamp(b, i) {
                out.extend_from_slice(b"<ts>");
                i = end;
                continue;
            }
            if let Some(end) = uuid(b, i)
                .or_else(|| hex_literal(b, i))
                .or_else(|| hex_run(b, i))
            {
                out.extend_from_slice(b"<hex>");
                i = end;
                continue;
            }
        }
        if b[i].is_ascii_digit() {
            let mut end = digits(b, i);
            if end + 1 < b.len() && b[end] == b'.' && b[end + 1].is_ascii_digit() {
                end = digits(b, end + 1);
            }
            out.extend_from_slice(b"<num>");
            i = end;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    // Only ASCII runs were replaced, so multi-byte characters are intact.
    let text = String::from_utf8_lossy(&out).into_owned();
    let hash = Sha256::digest(text.as_bytes()).into();
    NormalizedMessage { text, hash }
}

fn is_delim(c: u8) -> bool {
    c.is_ascii_whitespace()
        || matches!(
            c,
            b'"' | b'\''
                | b'`'
                | b'('
                | b')'
                | b'['
                | b']'
                | b'{'
                | b'}'
                | b'<'
                | b'>'
                | b','
                | b';'
                | b'='
        )
}

/// A delimiter-bounded token that contains a path separator.
fn path_token(b: &[u8], start: usize) -> Option<usize> {
    let mut end = start;
    while end < b.len() && !is_delim(b[end]) {
        end += 1;
    }
    let token = &b[start..end];
    let has_sep = token.iter().any(|&c| c == b'/' || c == b'\\');
    let has_word = token.iter().any(|c| c.is_ascii_alphanumeric());
    (end - start >= 3 && has_sep && has_word).then_some(end)
}

fn digits(b: &[u8], start: usize) -> usize {
    let mut end = start;
    while end < b.len() && b[end].is_ascii_digit() {
        end += 1;
    }
    end
}

/// Exactly `n` digits at `start`.
fn fixed_digits(b: &[u8], start: usize, n: usize) -> Option<usize> {
    let end = start + n;
    (end <= b.len() && b[start..end].iter().all(u8::is_ascii_digit)).then_some(end)
}

fn byte_at(b: &[u8], i: usize, c: u8) -> bool {
    b.get(i) == Some(&c)
}

/// `HH:MM:SS(.fff)?` at `start`.
fn clock(b: &[u8], start: usize) -> Option<usize> {
    let mut i = fixed_digits(b, start, 2)?;
    if !byte_at(b, i, b':') {
        return None;
    }
    i = fixed_digits(b, i + 1, 2)?;
    if byte_at(b, i, b':') {
        i = fixed_digits(b, i + 1, 2)?;
    }
    if byte_at(b, i, b'.') && b.get(i + 1).is_some_and(u8::is_ascii_digit) {
        i = digits(b, i + 1);
    }
    Some(i)
}

/// ISO-8601-ish date with optional time and zone, or a bare `HH:MM:SS` clock time.
fn timestamp(b: &[u8], start: usize) -> Option<usize> {
    let date = (|| {
        let mut i = fixed_digits(b, start, 4)?;
        for _ in 0..2 {
            if !byte_at(b, i, b'-') {
                return None;
            }
            i = fixed_digits(b, i + 1, 2)?;
        }
        if (byte_at(b, i, b'T') || byte_at(b, i, b' '))
            && b.get(i + 1).is_some_and(u8::is_ascii_digit)
        {
            if let Some(end) = clock(b, i + 1) {
                i = end;
                if byte_at(b, i, b'Z') {
                    i += 1;
                } else if byte_at(b, i, b'+') || byte_at(b, i, b'-') {
                    if let Some(mut z) = fixed_digits(b, i + 1, 2) {
                        if byte_at(b, z, b':') {
                            z += 1;
                        }
                        if let Some(z) = fixed_digits(b, z, 2) {
                            i = z;
                        }
                    }
                }
            }
        }
        Some(i)
    })();
    let end = date.or_else(|| {
        // A bare clock needs seconds, so "1:2" or "10:30" ratios stay numbers.
        let end = clock(b, start)?;
        (end >= start + 8).then_some(end)
    })?;
    let bounded = b.get(end).is_none_or(|c| !c.is_ascii_alphanumeric());
    bounded.then_some(end)
}

fn hex_digits(b: &[u8], start: usize) -> usize {
    let mut end = start;
    while end < b.len() && b[end].is_ascii_hexdigit() {
        end += 1;
    }
    end
}

fn uuid(b: &[u8], start: usize) -> Option<usize> {
    let mut i = start;
    for (n, len) in [8usize, 4, 4, 4, 12].into_iter().enumerate() {
        if n > 0 {
            if !byte_at(b, i, b'-') {
                return None;
            }
            i += 1;
        }
        let end = hex_digits(b, i);
        if end - i != len {
            return None;
        }
        i = end;
    }
    Some(i)
}

fn hex_literal(b: &[u8], start: usize) -> Option<usize> {
    if !(byte_at(b, start, b'0') && (byte_at(b, start + 1, b'x') || byte_at(b, start + 1, b'X'))) {
        return None;
    }
    let end = hex_digits(b, start + 2);
    (end > start + 2).then_some(end)
}

/// A whole word of >= 8 hex chars mixing digits and letters (SHAs, object ids).
fn hex_run(b: &[u8], start: usize) -> Option<usize> {
    let end = hex_digits(b, start);
    let word = &b[start..end];
    let bounded = b
        .get(end)
        .is_none_or(|c| !c.is_ascii_alphanumeric() && *c != b'_');
    let mixed = word.iter().any(u8::is_ascii_digit) && word.iter().any(u8::is_ascii_alphabetic);
    (word.len() >= 8 && bounded && mixed).then_some(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(s: &str) -> String {
        normalize(s).text
    }

    #[test]
    fn numbers_become_placeholders() {
        assert_eq!(
            n(r#"Timeout 5000ms exceeded waiting for selector "[data-test=coupon-total]""#),
            r#"Timeout <num>ms exceeded waiting for selector "[data-test=coupon-total]""#
        );
        assert_eq!(
            n("expected 19.00 to equal 19.38"),
            "expected <num> to equal <num>"
        );
    }

    #[test]
    fn paths_timestamps_and_hex_are_stripped() {
        assert_eq!(
            n("at CouponPage.waitTotal (tests/pages/coupon.ts:41:13)"),
            "at CouponPage.waitTotal (<path>)"
        );
        assert_eq!(
            n("ENOENT: open '/tmp/heisen-8812/out.json'"),
            "ENOENT: open '<path>'"
        );
        assert_eq!(
            n("job started 2026-12-06T08:41:12.512Z failed"),
            "job started <ts> failed"
        );
        assert_eq!(n("at 08:41:12 deadline"), "at <ts> deadline");
        assert_eq!(n("commit a41f9c2e0b7d4c1f missing"), "commit <hex> missing");
        assert_eq!(
            n("id 3f2b8c1e-9d4a-4b6e-8f0a-1c2d3e4f5a6b gone"),
            "id <hex> gone"
        );
        assert_eq!(n("ptr 0x7ffd5e8c null"), "ptr <hex> null");
    }

    #[test]
    fn words_that_look_hexy_survive() {
        assert_eq!(n("deadbeef cafebabe"), "deadbeef cafebabe");
        assert_eq!(n("ratio 10:30"), "ratio <num>:<num>");
    }

    #[test]
    fn equal_failures_share_a_hash() {
        let a = normalize("connect ECONNREFUSED 127.0.0.1:5432 after 3012 ms");
        let b = normalize("connect  ECONNREFUSED 127.0.0.1:6543 after 2999 ms\n");
        assert_eq!(a.text, b.text);
        assert_eq!(a.hash, b.hash);
        assert_ne!(a.hash, normalize("something else").hash);
    }

    #[test]
    fn non_ascii_is_preserved() {
        assert_eq!(n("Erwartet «Größe» 42"), "Erwartet «Größe» <num>");
    }
}
