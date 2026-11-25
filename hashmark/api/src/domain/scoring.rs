//! Practice scoring: match coded instances to the simulator's true events (same event kind, press
//! time within tolerance), greedy by smallest |offset| -> precision, recall, mean offset, misses.

use super::sim::{EventKind, TrueEvent};

/// A scored instance: only instances whose button has a sim_event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Coded {
    pub instance_id: i64,
    pub kind: EventKind,
    pub t_ms: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Score {
    pub event_count: usize,
    pub instance_count: usize,
    pub matched_count: usize,
    pub precision: Option<f64>,
    pub recall: Option<f64>,
    pub mean_offset_ms: Option<i64>,
    /// Indices into the `events` argument.
    pub missed: Vec<usize>,
    /// Indices into the `coded` argument.
    pub extra: Vec<usize>,
}

fn ratio(n: usize, d: usize) -> Option<f64> {
    if d == 0 {
        None
    } else {
        Some(((n as f64 / d as f64) * 10_000.0).round() / 10_000.0)
    }
}

/// `events` should already be restricted to the kinds the window can code (see `scorable`).
pub fn score(events: &[TrueEvent], coded: &[Coded], tolerance_ms: i64) -> Score {
    // All candidate pairs within tolerance, smallest |offset| first (ties: earlier event, lower id).
    let mut pairs: Vec<(i64, usize, usize)> = Vec::new();
    for (ci, c) in coded.iter().enumerate() {
        for (ei, e) in events.iter().enumerate() {
            let off = c.t_ms - e.t_ms;
            if e.kind == c.kind && off.abs() <= tolerance_ms {
                pairs.push((off.abs(), ei, ci));
            }
        }
    }
    pairs.sort_by_key(|&(d, ei, ci)| (d, ei, coded[ci].instance_id));
    let mut ev_used = vec![false; events.len()];
    let mut co_used = vec![false; coded.len()];
    let mut offsets = Vec::new();
    for (_, ei, ci) in pairs {
        if !ev_used[ei] && !co_used[ci] {
            ev_used[ei] = true;
            co_used[ci] = true;
            offsets.push(coded[ci].t_ms - events[ei].t_ms);
        }
    }
    let matched = offsets.len();
    let mean_offset_ms = if matched == 0 {
        None
    } else {
        let sum: i64 = offsets.iter().sum();
        Some((sum as f64 / matched as f64).round() as i64)
    };
    Score {
        event_count: events.len(),
        instance_count: coded.len(),
        matched_count: matched,
        precision: ratio(matched, coded.len()),
        recall: ratio(matched, events.len()),
        mean_offset_ms,
        missed: (0..events.len()).filter(|&i| !ev_used[i]).collect(),
        extra: (0..coded.len()).filter(|&i| !co_used[i]).collect(),
    }
}

/// Events of the kinds that at least one button of the window is scored against.
pub fn scorable(events: &[TrueEvent], kinds: &[EventKind]) -> Vec<TrueEvent> {
    events.iter().filter(|e| kinds.contains(&e.kind)).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(id: i64, kind: EventKind, t: i64) -> TrueEvent {
        TrueEvent { id, kind, t_ms: t, side: 0, y_cm: 0, entity: 0, outcome: None }
    }

    #[test]
    fn greedy_nearest_within_tolerance() {
        let events = vec![ev(1, EventKind::Shot, 10_000), ev(2, EventKind::Shot, 11_000), ev(3, EventKind::Corner, 20_000), ev(4, EventKind::Foul, 40_000)];
        let coded = vec![
            Coded { instance_id: 10, kind: EventKind::Shot, t_ms: 10_900 }, // nearest to event 2
            Coded { instance_id: 11, kind: EventKind::Shot, t_ms: 9_800 },  // event 1
            Coded { instance_id: 12, kind: EventKind::Corner, t_ms: 23_000 }, // too late
            Coded { instance_id: 13, kind: EventKind::Shot, t_ms: 20_000 },  // wrong kind for the corner
        ];
        let s = score(&events, &coded, 1500);
        assert_eq!(s.matched_count, 2);
        assert_eq!(s.precision, Some(0.5));
        assert_eq!(s.recall, Some(0.5));
        assert_eq!(s.mean_offset_ms, Some(-150));
        assert_eq!(s.missed, vec![2, 3]);
        assert_eq!(s.extra, vec![2, 3]);
    }

    #[test]
    fn empty_is_null() {
        let s = score(&[], &[], 1500);
        assert_eq!((s.precision, s.recall, s.mean_offset_ms), (None, None, None));
        let s = score(&[ev(1, EventKind::Shot, 0)], &[], 1500);
        assert_eq!((s.precision, s.recall), (None, Some(0.0)));
    }

    #[test]
    fn rounds_to_four_places() {
        let events: Vec<TrueEvent> = (0..3).map(|i| ev(i, EventKind::Shot, i * 10_000)).collect();
        let coded = vec![Coded { instance_id: 1, kind: EventKind::Shot, t_ms: 0 }];
        assert_eq!(score(&events, &coded, 1500).recall, Some(0.3333));
    }
}
