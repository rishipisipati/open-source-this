//! Text normalization and dedupe hashing.

use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;

/// NFC, CRLF/CR -> LF, trailing whitespace trimmed per line, trailing blank lines dropped.
/// Signatures are kept (a signature change is a near-dup, not an exact dup).
pub fn normalize_body(s: &str) -> String {
    let nfc: String = s.nfc().collect();
    let unified = nfc.replace("\r\n", "\n").replace('\r', "\n");
    let mut out: Vec<&str> = unified.lines().map(str::trim_end).collect();
    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    while out.first().is_some_and(|l| l.is_empty()) {
        out.remove(0);
    }
    out.join("\n")
}

/// Subject with any run of reply/forward prefixes removed, whitespace collapsed, lowercased.
pub fn subject_norm(s: &str) -> String {
    let mut cur = s.trim();
    loop {
        let lower = cur.to_ascii_lowercase();
        let mut stripped = false;
        for p in ["re:", "fw:", "fwd:", "aw:", "re :", "fw :"] {
            if lower.starts_with(p) {
                cur = cur[p.len()..].trim_start();
                stripped = true;
                break;
            }
        }
        if !stripped {
            break;
        }
    }
    cur.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Lowercase alphanumeric word tokens (apostrophes inside words kept out).
pub fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

/// Dedupe key: SHA-256 over normalized body + NUL + subject_norm + NUL + sorted attachment hashes.
pub fn dedupe_key(body_norm: &str, subject_norm: &str, attachment_hashes: &[[u8; 32]]) -> [u8; 32] {
    let mut sorted = attachment_hashes.to_vec();
    sorted.sort_unstable();
    let mut h = Sha256::new();
    h.update(body_norm.as_bytes());
    h.update([0u8]);
    h.update(subject_norm.as_bytes());
    h.update([0u8]);
    for a in &sorted {
        h.update(a);
    }
    h.finalize().into()
}

/// Quoted-reply lines ("> ...") with their markers removed, and words collapsed with single spaces:
/// the comparable text used by inclusive detection.
pub fn unquoted_flat(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for line in s.lines() {
        let mut l = line.trim_start();
        while let Some(r) = l.strip_prefix('>') {
            l = r.trim_start();
        }
        for w in l.split_whitespace() {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(w);
        }
    }
    out
}

/// Lowercased email address domain.
pub fn domain_of(addr: &str) -> Option<&str> {
    addr.rsplit_once('@').map(|(_, d)| d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_normalization() {
        assert_eq!(
            normalize_body("\r\nHello  \r\nworld\t\r\n\r\n\r\n"),
            "Hello\nworld"
        );
        // NFC: e + combining acute == precomposed é
        assert_eq!(normalize_body("caf\u{0065}\u{0301}"), "caf\u{e9}");
    }

    #[test]
    fn subject_prefixes() {
        assert_eq!(
            subject_norm("RE: Fwd: re:  Penalty   Clause "),
            "penalty clause"
        );
        assert_eq!(subject_norm("Fw:Rate card"), "rate card");
        assert_eq!(subject_norm("Regarding delays"), "regarding delays");
    }

    #[test]
    fn dedupe_is_order_independent_and_body_sensitive() {
        let a = sha256(b"a");
        let b = sha256(b"b");
        assert_eq!(dedupe_key("x", "s", &[a, b]), dedupe_key("x", "s", &[b, a]));
        assert_ne!(dedupe_key("x", "s", &[a]), dedupe_key("x ", "s", &[a]));
        assert_ne!(dedupe_key("x", "s", &[]), dedupe_key("x", "t", &[]));
    }

    #[test]
    fn unquote_and_words() {
        assert_eq!(
            unquoted_flat("Hi\n> > old  text\n>more"),
            "Hi old text more"
        );
        assert_eq!(
            words("Late-shipment, PO#123!"),
            vec!["late", "shipment", "po", "123"]
        );
        assert_eq!(domain_of("a@b.example"), Some("b.example"));
    }
}
