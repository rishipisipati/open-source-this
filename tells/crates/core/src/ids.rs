//! Opaque, stable ids. Keys are hashes so they never carry names to the main thread.
//! FNV-1a 64: tiny, deterministic, identical on native and wasm. Not a security boundary.

pub const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

pub fn fnv1a(seed: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(seed, |h, &b| (h ^ u64::from(b)).wrapping_mul(FNV_PRIME))
}

/// Hash several parts with a separator so ("ab","c") != ("a","bc").
pub fn hash_parts(parts: &[&[u8]]) -> u64 {
    parts.iter().fold(FNV_OFFSET, |h, p| fnv1a(fnv1a(h, p), &[0xff]))
}

/// "p" + 16 lowercase hex.
pub fn key(prefix: char, h: u64) -> String {
    format!("{prefix}{h:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn known_vector() {
        assert_eq!(fnv1a(FNV_OFFSET, b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_ne!(hash_parts(&[b"ab", b"c"]), hash_parts(&[b"a", b"bc"]));
        assert_eq!(key('p', 0xab), "p00000000000000ab");
    }
}
