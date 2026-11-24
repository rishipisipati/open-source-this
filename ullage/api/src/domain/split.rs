//! Server-side compartment split of a drop volume.

/// Standard compartment size used when the server splits a tank's target drop.
pub const STANDARD_COMPARTMENT_GAL: i32 = 1_800;
/// A load uses at most this many positions.
pub const MAX_POSITIONS: i16 = 8;

/// Split `gallons` into standard compartments starting at `first_position`.
/// Returns (position, gallons) pairs; the last chunk carries the remainder.
pub fn split_standard(gallons: i32, first_position: i16) -> Vec<(i16, i32)> {
    let mut out = Vec::new();
    let mut left = gallons.max(0);
    let mut pos = first_position;
    while left > 0 && pos <= MAX_POSITIONS {
        let g = left.min(STANDARD_COMPARTMENT_GAL);
        out.push((pos, g));
        left -= g;
        pos += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_into_standard_chunks() {
        assert_eq!(split_standard(9_000, 1), vec![(1, 1800), (2, 1800), (3, 1800), (4, 1800), (5, 1800)]);
        assert_eq!(split_standard(4_000, 3), vec![(3, 1800), (4, 1800), (5, 400)]);
        assert!(split_standard(0, 1).is_empty());
        // never past position 8
        assert_eq!(split_standard(20_000, 7).len(), 2);
    }
}
