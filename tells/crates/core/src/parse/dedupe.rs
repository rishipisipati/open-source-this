//! Cross-file dedupe (ADR §7): multiset union by max. For each hash, keep
//! `max over files of (count in that file)` copies, so overlapping exports don't double
//! count and a file's own genuine repeats ("ok", "ok", "ok" in one second) are never collapsed.
//!
//! The session calls `keep_masks` with fragments in a canonical order (sorted file ids), so the
//! kept instances never depend on drop order.

use rustc_hash::FxHashMap;

/// For each input list, a mask of which entries to keep.
pub fn keep_masks(lists: &[&[u64]]) -> Vec<Vec<bool>> {
    let mut max: FxHashMap<u64, u32> = FxHashMap::default();
    let mut local: FxHashMap<u64, u32> = FxHashMap::default();
    for l in lists {
        local.clear();
        for h in *l {
            *local.entry(*h).or_insert(0) += 1;
        }
        for (h, n) in &local {
            let m = max.entry(*h).or_insert(0);
            *m = (*m).max(*n);
        }
    }
    let mut kept: FxHashMap<u64, u32> = FxHashMap::default();
    lists
        .iter()
        .map(|l| {
            l.iter()
                .map(|h| {
                    let k = kept.entry(*h).or_insert(0);
                    let keep = *k < max.get(h).copied().unwrap_or(0);
                    if keep {
                        *k += 1;
                    }
                    keep
                })
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::keep_masks;

    #[test]
    fn union_by_max() {
        // file A: ok x3, hi; file B (overlapping export): ok x3, hi, new
        let a = [1, 1, 1, 2];
        let b = [1, 1, 1, 2, 3];
        let m = keep_masks(&[&a, &b]);
        let kept: usize = m.iter().flatten().filter(|k| **k).count();
        assert_eq!(kept, 5); // 3 ok + hi + new
        assert_eq!(m[0], [true; 4]);
        assert_eq!(m[1], [false, false, false, false, true]);
        // a file's own repeats survive alone
        assert_eq!(keep_masks(&[&a])[0], [true; 4]);
        // more copies in the second file win the difference
        let c = [1, 1, 1, 1];
        let m = keep_masks(&[&a, &c]);
        assert_eq!(m.iter().flatten().filter(|k| **k).count(), 5);
    }
}
