//! Pure call and privacy rules (no IO, no async), unit-tested here. The async call actor in
//! `src/call/` drives these; HTTP handlers use `voice` and `vow`.

pub mod bargein;
pub mod chunker;
pub mod clip;
pub mod context;
pub mod pcm;
pub mod turn;
pub mod vad;
pub mod voice;
pub mod vow;
pub mod wipe;

/// Length of `s` in UTF-16 code units (what JS `String.prototype.slice` counts).
pub fn utf16_len(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

/// Round to 2 decimal places (temperature, expressiveness, voice params on write).
pub fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    #[test]
    fn utf16_and_round() {
        assert_eq!(super::utf16_len("abc"), 3);
        assert_eq!(super::utf16_len("a\u{1F600}"), 3);
        assert_eq!(super::round2(0.123_456), 0.12);
        assert_eq!(super::round2(1.005_1), 1.01);
    }
}
