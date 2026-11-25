//! Near-duplicates: 5-word shingles, 128 MinHash permutations, LSH 32 bands x 4 rows, candidates
//! verified by exact Jaccard >= 0.80 against the pivot (the longest member).

use std::collections::HashMap;

pub const SHINGLE: usize = 5;
pub const PERMS: usize = 128;
pub const BANDS: usize = 32;
pub const ROWS: usize = 4;
pub const THRESHOLD: f64 = 0.80;
/// Buckets larger than this are boilerplate; skipped to bound work.
const MAX_BUCKET: usize = 400;

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn splitmix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Sorted, deduplicated hashes of the 5-word shingles of `text` (lowercased words).
pub fn shingles(text: &str) -> Vec<u64> {
    let w = crate::domain::normalize::words(text);
    if w.len() < SHINGLE {
        return Vec::new();
    }
    let mut out: Vec<u64> = w
        .windows(SHINGLE)
        .map(|s| fnv1a(s.join(" ").as_bytes()))
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// (shared, union) of two sorted shingle sets.
pub fn overlap(a: &[u64], b: &[u64]) -> (usize, usize) {
    let (mut i, mut j, mut shared) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                shared += 1;
                i += 1;
                j += 1;
            }
        }
    }
    (shared, a.len() + b.len() - shared)
}

pub fn jaccard(a: &[u64], b: &[u64]) -> f64 {
    let (s, u) = overlap(a, b);
    if u == 0 {
        0.0
    } else {
        s as f64 / u as f64
    }
}

pub fn minhash(sh: &[u64]) -> [u64; PERMS] {
    let mut sig = [u64::MAX; PERMS];
    for &s in sh {
        for (k, slot) in sig.iter_mut().enumerate() {
            let v = splitmix(s ^ (k as u64).wrapping_mul(0xa076_1d64_78bd_642f));
            if v < *slot {
                *slot = v;
            }
        }
    }
    sig
}

#[derive(Debug, Clone)]
pub struct NearDupInput {
    pub doc_id: i64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    pub doc_id: i64,
    pub jaccard: f64,
    pub shared: i32,
    pub union: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub pivot: i64,
    /// Pivot first (jaccard 1.0), then by jaccard desc, doc id.
    pub members: Vec<Member>,
}

/// Group near-duplicates. Pivot = longest text (ties: lowest id); members join the first pivot
/// (in pivot order) whose exact Jaccard with them is >= THRESHOLD.
pub fn group(docs: &[NearDupInput]) -> Vec<Group> {
    let sh: Vec<Vec<u64>> = docs.iter().map(|d| shingles(&d.text)).collect();
    let mut buckets: HashMap<(usize, u64), Vec<usize>> = HashMap::new();
    for (i, s) in sh.iter().enumerate() {
        if s.is_empty() {
            continue;
        }
        let sig = minhash(s);
        for b in 0..BANDS {
            let mut h: u64 = b as u64;
            for r in 0..ROWS {
                h = splitmix(h ^ sig[b * ROWS + r]);
            }
            buckets.entry((b, h)).or_default().push(i);
        }
    }
    let mut cands: Vec<Vec<usize>> = vec![Vec::new(); docs.len()];
    for v in buckets
        .values()
        .filter(|v| v.len() > 1 && v.len() <= MAX_BUCKET)
    {
        for &a in v {
            cands[a].extend(v.iter().copied().filter(|&b| b != a));
        }
    }
    let mut order: Vec<usize> = (0..docs.len()).filter(|&i| !sh[i].is_empty()).collect();
    order.sort_by_key(|&i| {
        (
            std::cmp::Reverse(docs[i].text.chars().count()),
            docs[i].doc_id,
        )
    });
    let mut assigned = vec![false; docs.len()];
    let mut out = Vec::new();
    for &p in &order {
        if assigned[p] {
            continue;
        }
        let mut c = std::mem::take(&mut cands[p]);
        c.sort_unstable();
        c.dedup();
        let mut members = Vec::new();
        let mut taken = Vec::new();
        for q in c {
            if assigned[q] {
                continue;
            }
            let (s, u) = overlap(&sh[p], &sh[q]);
            let j = s as f64 / u as f64;
            if j >= THRESHOLD {
                members.push(Member {
                    doc_id: docs[q].doc_id,
                    jaccard: j,
                    shared: s as i32,
                    union: u as i32,
                });
                taken.push(q);
            }
        }
        if members.is_empty() {
            continue;
        }
        assigned[p] = true;
        for q in taken {
            assigned[q] = true;
        }
        members.sort_by(|a, b| {
            b.jaccard
                .total_cmp(&a.jaccard)
                .then(a.doc_id.cmp(&b.doc_id))
        });
        let n = sh[p].len() as i32;
        members.insert(
            0,
            Member {
                doc_id: docs[p].doc_id,
                jaccard: 1.0,
                shared: n,
                union: n,
            },
        );
        out.push(Group {
            pivot: docs[p].doc_id,
            members,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const MEMO: &str = "The revised delivery schedule for the Harrow Bay account moves the second \
        container batch to the week of March ten because the port authority delayed the berth \
        allocation and our carrier could not confirm an earlier slot for the remaining forty \
        pallets of refrigerated freight that were promised under the master services agreement";

    #[test]
    fn shingle_and_jaccard() {
        let a = shingles("one two three four five six");
        assert_eq!(a.len(), 2);
        assert!(shingles("too short").is_empty());
        assert!((jaccard(&a, &a) - 1.0).abs() < 1e-12);
        assert_eq!(overlap(&[1, 2, 3], &[2, 3, 4]), (2, 4));
    }

    #[test]
    fn groups_small_edits_and_rejects_unrelated() {
        let edited = MEMO.replace("forty", "forty two");
        let signed = format!("{MEMO} regards dana");
        let docs = vec![
            NearDupInput { doc_id: 1, text: MEMO.into() },
            NearDupInput { doc_id: 2, text: edited },
            NearDupInput { doc_id: 3, text: "Lunch on Friday at the usual place near the depot with the whole team from dispatch".into() },
            NearDupInput { doc_id: 4, text: signed },
        ];
        let g = group(&docs);
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].pivot, 4, "longest member is the pivot");
        let ids: Vec<i64> = g[0].members.iter().map(|m| m.doc_id).collect();
        assert_eq!(ids[0], 4);
        assert!(ids.contains(&1) && ids.contains(&2) && !ids.contains(&3));
        assert!(g[0].members.iter().all(|m| m.jaccard >= THRESHOLD));
        // Deterministic.
        assert_eq!(group(&docs), g);
    }
}
