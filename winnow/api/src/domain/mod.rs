//! Pure domain rules (no IO). Every module is unit-tested on fixed inputs.
//! normalize/hash -> threading/inclusive -> near-dup (MinHash/LSH) -> diff -> privilege rules ->
//! relevance model -> elusion (Wilson) -> Bates / production / CSV -> corpus generator.

pub mod bates;
pub mod diff;
pub mod elusion;
pub mod generator;
pub mod model;
pub mod neardup;
pub mod normalize;
pub mod privilege;
pub mod threading;

/// UTF-16 length of a str (offsets returned to the browser are UTF-16 code units).
pub fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// Convert byte ranges into `text` to UTF-16 ranges (ranges must lie on char boundaries).
pub fn byte_ranges_to_utf16(text: &str, ranges: &[(usize, usize)]) -> Vec<(usize, usize)> {
    ranges
        .iter()
        .filter(|(s, e)| {
            s <= e && *e <= text.len() && text.is_char_boundary(*s) && text.is_char_boundary(*e)
        })
        .map(|&(s, e)| {
            let a = utf16_len(&text[..s]);
            (a, a + utf16_len(&text[s..e]))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn utf16_offsets() {
        let t = "é😀 abc";
        let s = t.find("abc").unwrap();
        assert_eq!(super::byte_ranges_to_utf16(t, &[(s, s + 3)]), vec![(4, 7)]);
    }
}
