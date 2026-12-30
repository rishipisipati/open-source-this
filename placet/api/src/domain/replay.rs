//! Policy replay: group per-case recommendation changes into transitions.

use serde::Serialize;
use std::collections::BTreeMap;

use super::types::{CaseStatus, Recommendation};

pub const WINDOW_DAYS: i64 = 90;
pub const MAX_CASES: i64 = 2000;
pub const MAX_LISTED: usize = 50;

/// One replayed case: recommendation under its current version (`from`) and under the draft (`to`).
#[derive(Debug, Clone)]
pub struct Item {
    pub id: i64,
    pub member_id: String,
    pub status: CaseStatus,
    /// Sort key for the listed cases ("first 50 by due time").
    pub due_key: i64,
    pub from: Recommendation,
    pub to: Recommendation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CaseRef {
    pub id: i64,
    pub member_id: String,
    pub status: CaseStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Transition {
    pub from: Recommendation,
    pub to: Recommendation,
    pub count: usize,
    pub cases: Vec<CaseRef>,
}

/// Transitions sorted by count desc, then from, then to (enum order); unchanged cases dropped.
pub fn transitions(items: &[Item]) -> Vec<Transition> {
    let mut groups: BTreeMap<(Recommendation, Recommendation), Vec<&Item>> = BTreeMap::new();
    for it in items.iter().filter(|i| i.from != i.to) {
        groups.entry((it.from, it.to)).or_default().push(it);
    }
    let mut out: Vec<Transition> = groups
        .into_iter()
        .map(|((from, to), mut v)| {
            v.sort_by_key(|i| (i.due_key, i.id));
            Transition {
                from,
                to,
                count: v.len(),
                cases: v
                    .iter()
                    .take(MAX_LISTED)
                    .map(|i| CaseRef { id: i.id, member_id: i.member_id.clone(), status: i.status })
                    .collect(),
            }
        })
        .collect();
    out.sort_by(|a, b| b.count.cmp(&a.count).then(a.from.cmp(&b.from)).then(a.to.cmp(&b.to)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use Recommendation::*;

    fn it(id: i64, from: Recommendation, to: Recommendation) -> Item {
        Item { id, member_id: format!("M-{id:06}"), status: CaseStatus::Open, due_key: 100 - id, from, to }
    }

    #[test]
    fn groups_and_orders() {
        let t = transitions(&[
            it(1, ReadyToApprove, NeedsPhysicianReview),
            it(2, ReadyToApprove, ReadyToApprove),
            it(3, MissingInformation, ReadyToApprove),
            it(4, ReadyToApprove, NeedsPhysicianReview),
            it(5, ReadyToApprove, MissingInformation),
        ]);
        assert_eq!(t.len(), 3);
        assert_eq!((t[0].from, t[0].to, t[0].count), (ReadyToApprove, NeedsPhysicianReview, 2));
        assert_eq!(t[0].cases.iter().map(|c| c.id).collect::<Vec<_>>(), vec![4, 1], "by due time");
        assert_eq!((t[1].from, t[1].to), (ReadyToApprove, MissingInformation));
        assert_eq!((t[2].from, t[2].to), (MissingInformation, ReadyToApprove));
    }
}
