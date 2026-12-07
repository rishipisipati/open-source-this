//! Same-SHA evidence: the concrete pass and fail that prove a test is flaky.

use std::collections::HashMap;

use crate::model::Outcome;

/// One attempt of one test, as the caller knows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttemptRef<'a> {
    pub run_id: i64,
    pub attempt: i16,
    pub sha: &'a str,
    pub outcome: Outcome,
}

/// A SHA on which the test both passed and failed. `pass` / `fail` index into the input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvidencePair {
    pub sha: String,
    pub pass: usize,
    pub fail: usize,
    /// All non-skipped attempts of the test on this SHA.
    pub attempts: u32,
}

/// Find evidence pairs among one test's attempts, newest first.
///
/// For each SHA with both outcomes the most recent failure is paired with the first pass
/// after it (the classic fail-then-pass-on-retry), or else with the closest earlier pass.
/// "Order" is the input order, which callers keep as (run id, attempt).
pub fn evidence_pairs(attempts: &[AttemptRef<'_>]) -> Vec<EvidencePair> {
    let mut by_sha: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut sha_order: Vec<&str> = Vec::new();
    for (i, a) in attempts.iter().enumerate() {
        if a.outcome == Outcome::Skip {
            continue;
        }
        let entry = by_sha.entry(a.sha).or_insert_with(|| {
            sha_order.push(a.sha);
            Vec::new()
        });
        entry.push(i);
    }

    let mut pairs: Vec<EvidencePair> = sha_order
        .into_iter()
        .filter_map(|sha| {
            let idx = by_sha.get(sha)?;
            let fail = *idx
                .iter()
                .rev()
                .find(|&&i| attempts[i].outcome == Outcome::Fail)?;
            let pass = idx
                .iter()
                .find(|&&i| i > fail && attempts[i].outcome == Outcome::Pass)
                .or_else(|| {
                    idx.iter()
                        .rev()
                        .find(|&&i| attempts[i].outcome == Outcome::Pass)
                })
                .copied()?;
            Some(EvidencePair {
                sha: sha.to_string(),
                pass,
                fail,
                attempts: u32::try_from(idx.len()).unwrap_or(u32::MAX),
            })
        })
        .collect();
    pairs.sort_by_key(|p| std::cmp::Reverse(p.pass.max(p.fail)));
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;
    use Outcome::{Fail, Pass, Skip};

    fn at(run_id: i64, attempt: i16, sha: &str, outcome: Outcome) -> AttemptRef<'_> {
        AttemptRef {
            run_id,
            attempt,
            sha,
            outcome,
        }
    }

    #[test]
    fn pairs_fail_with_following_retry_pass() {
        let input = [
            at(1, 1, "aaa", Pass),
            at(2, 1, "bbb", Fail),
            at(2, 2, "bbb", Pass),
            at(3, 1, "ccc", Fail),
        ];
        let pairs = evidence_pairs(&input);
        assert_eq!(pairs.len(), 1);
        assert_eq!(pairs[0].sha, "bbb");
        assert_eq!((pairs[0].fail, pairs[0].pass, pairs[0].attempts), (1, 2, 2));
    }

    #[test]
    fn falls_back_to_earlier_pass_and_orders_newest_first() {
        let input = [
            at(1, 1, "aaa", Pass),
            at(2, 1, "bbb", Pass),
            at(3, 1, "aaa", Fail),
            at(4, 1, "bbb", Fail),
            at(4, 2, "bbb", Skip),
        ];
        let pairs = evidence_pairs(&input);
        let shas: Vec<&str> = pairs.iter().map(|p| p.sha.as_str()).collect();
        assert_eq!(shas, ["bbb", "aaa"]);
        assert_eq!((pairs[0].fail, pairs[0].pass, pairs[0].attempts), (3, 1, 2));
    }

    #[test]
    fn no_pairs_without_both_outcomes() {
        let input = [
            at(1, 1, "aaa", Fail),
            at(1, 2, "aaa", Fail),
            at(2, 1, "bbb", Pass),
        ];
        assert!(evidence_pairs(&input).is_empty());
    }
}
