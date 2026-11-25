//! Instance windowing: button press -> instance range, toggle start/stop with exclusive groups,
//! trim normalisation, label attachment. Pure functions over plain data (no IO).

/// Shortest instance the server keeps (one frame at 25 fps).
pub const MIN_LEN_MS: i64 = 40;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowError {
    /// No room for the instance (exclusive neighbours / running toggle in the way).
    Conflict(String),
    /// The request itself is invalid (field, message).
    Invalid(&'static str, String),
}

/// An existing range in the same exclusive group (end None = running toggle).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    pub id: i64,
    pub start_ms: i64,
    pub end_ms: Option<i64>,
}

/// A normalised range plus whether the server moved an edge away from what was asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Normalised {
    pub start_ms: i64,
    pub end_ms: Option<i64>,
    pub adjusted: bool,
}

/// Clamp a press time to the footage.
pub fn clamp_t(t_ms: i64, duration: Option<i64>) -> (i64, bool) {
    let mut t = t_ms.max(0);
    if let Some(d) = duration {
        t = t.min(d);
    }
    (t, t != t_ms)
}

/// Instance button press: `[t - lead, t + lag]` clamped to `[0, duration]`, at least MIN_LEN_MS long.
pub fn press_window(t_ms: i64, lead_ms: i64, lag_ms: i64, duration: Option<i64>) -> Normalised {
    let want_start = t_ms - lead_ms.max(0);
    let want_end = t_ms + lag_ms.max(0);
    let n = clamp_len(want_start, want_end, duration);
    // A press near the footage edge being clamped is expected, but still reported.
    Normalised { adjusted: n.start_ms != want_start || n.end_ms != Some(want_end), ..n }
}

/// Clamp `[start, end]` to the footage and enforce the minimum length.
fn clamp_len(start: i64, end: i64, duration: Option<i64>) -> Normalised {
    let mut s = start.max(0);
    let mut e = end.max(s);
    if let Some(d) = duration {
        e = e.min(d);
        s = s.min((d - MIN_LEN_MS).max(0));
    }
    if e - s < MIN_LEN_MS {
        e = s + MIN_LEN_MS;
        if let Some(d) = duration {
            if e > d {
                e = d.max(MIN_LEN_MS);
                s = (e - MIN_LEN_MS).max(0);
            }
        }
    }
    Normalised { start_ms: s, end_ms: Some(e), adjusted: s != start || e != end }
}

/// Normalise a requested range (manual create, trim, undo) for an instance in an exclusive group:
/// clamp to the footage, enforce the minimum length, then stop at the neighbours (other ranges of
/// the same group). `end None` keeps a toggle running, which only works with no later neighbour.
pub fn normalise_range(
    start_ms: i64,
    end_ms: Option<i64>,
    duration: Option<i64>,
    neighbours: &[Range],
) -> Result<Normalised, WindowError> {
    if let Some(e) = end_ms {
        if e <= start_ms {
            return Err(WindowError::Invalid("end_ms", "end_ms must be after start_ms.".into()));
        }
    }
    let (mut s, mut e, mut adjusted) = match end_ms {
        Some(e) => {
            let n = clamp_len(start_ms, e, duration);
            (n.start_ms, n.end_ms, n.adjusted)
        }
        None => {
            let (t, adj) = clamp_t(start_ms, duration.map(|d| (d - MIN_LEN_MS).max(0)));
            (t, None, adj)
        }
    };
    let anchor = s;
    let mut prev_end: Option<i64> = None;
    let mut next_start: Option<i64> = None;
    for n in neighbours {
        if n.start_ms <= anchor {
            match n.end_ms {
                None => return Err(WindowError::Conflict("A running toggle in the same group covers this time.".into())),
                Some(ne) => prev_end = Some(prev_end.map_or(ne, |p: i64| p.max(ne))),
            }
        } else {
            next_start = Some(next_start.map_or(n.start_ms, |p: i64| p.min(n.start_ms)));
        }
    }
    if let Some(pe) = prev_end {
        if pe > s {
            s = pe;
            adjusted = true;
        }
    }
    if let Some(ns) = next_start {
        match e {
            None => {
                return Err(WindowError::Conflict(
                    "A later instance in the same exclusive group exists; trim or delete it first.".into(),
                ))
            }
            Some(end) if end > ns => {
                e = Some(ns);
                adjusted = true;
            }
            _ => {}
        }
    }
    if let Some(end) = e {
        if end - s < MIN_LEN_MS {
            return Err(WindowError::Conflict("No room between the neighbouring toggles in this group.".into()));
        }
    }
    Ok(Normalised { start_ms: s, end_ms: e, adjusted })
}

/// Stop a running toggle at `t`: never before `start + MIN_LEN_MS`, never past the footage.
pub fn stop_toggle(start_ms: i64, t_ms: i64, duration: Option<i64>) -> Normalised {
    let mut e = t_ms.max(start_ms + MIN_LEN_MS);
    if let Some(d) = duration {
        e = e.min(d.max(start_ms + MIN_LEN_MS));
    }
    Normalised { start_ms, end_ms: Some(e), adjusted: e != t_ms }
}

/// Result of starting a toggle: the new running range plus the siblings the server ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToggleStart {
    pub start: Normalised,
    /// (sibling id, new end_ms)
    pub closed: Vec<(i64, i64)>,
}

/// Start a toggle at `t` in an (optional) exclusive group. Running siblings of the group are ended
/// at `t` (or `start + MIN_LEN_MS` when they started less than a frame ago, which pushes the new start).
pub fn start_toggle(t_ms: i64, duration: Option<i64>, group: &[Range]) -> Result<ToggleStart, WindowError> {
    let (t, mut adjusted) = clamp_t(t_ms, duration.map(|d| (d - MIN_LEN_MS).max(0)));
    let mut start = t;
    let mut closed = Vec::new();
    let mut rest = Vec::with_capacity(group.len());
    for r in group {
        if r.end_ms.is_none() {
            if r.start_ms >= t {
                return Err(WindowError::Conflict(
                    "A toggle in the same group is running from a later time; stop it first.".into(),
                ));
            }
            let end = t.max(r.start_ms + MIN_LEN_MS);
            if end > start {
                start = end;
                adjusted = true;
            }
            closed.push((r.id, end));
            rest.push(Range { end_ms: Some(end), ..*r });
        } else {
            rest.push(*r);
        }
    }
    let n = normalise_range(start, None, duration, &rest)?;
    Ok(ToggleStart { start: Normalised { adjusted: adjusted || n.adjusted, ..n }, closed })
}

/// One label on an instance: (label id, label group id).
pub type LabelRef = (i64, i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelAction {
    Labelled,
    Unlabelled,
}

/// Press a label on an instance: the same label again removes it; otherwise it replaces any label
/// of the same group (one per group).
pub fn attach_label(current: &[LabelRef], label: LabelRef) -> (Vec<LabelRef>, LabelAction) {
    if current.iter().any(|l| l.0 == label.0) {
        let next = current.iter().copied().filter(|l| l.0 != label.0).collect();
        return (next, LabelAction::Unlabelled);
    }
    let mut next: Vec<LabelRef> = current.iter().copied().filter(|l| l.1 != label.1).collect();
    next.push(label);
    (next, LabelAction::Labelled)
}

/// Validate a replacement label set: no duplicates, at most one per group. Returns the error message.
pub fn check_label_set(labels: &[LabelRef]) -> Result<(), String> {
    for (i, a) in labels.iter().enumerate() {
        for b in &labels[i + 1..] {
            if a.0 == b.0 {
                return Err(format!("Label {} is listed twice.", a.0));
            }
            if a.1 == b.1 {
                return Err("At most one label per label group.".into());
            }
        }
    }
    Ok(())
}

/// (id, start_ms, end_ms) to write back.
pub type RangeUpdate = (i64, i64, Option<i64>);

/// Shrink a match's instances to a new (shorter) footage duration. Input: (id, start, end, exclusive?).
/// Returns (updates (id, start, end), deletes). Exclusive toggles that start in the last frame are
/// deleted instead of moved, so no clamp can create an overlap; all other edges only shrink.
pub fn clamp_to_duration(rows: &[(i64, i64, Option<i64>, bool)], d: i64) -> (Vec<RangeUpdate>, Vec<i64>) {
    let mut updates = Vec::new();
    let mut deletes = Vec::new();
    let last_start = (d - MIN_LEN_MS).max(0);
    for &(id, s, e, exclusive) in rows {
        let past = e.is_some_and(|e| e > d);
        if s > last_start {
            if exclusive {
                deletes.push(id);
            } else {
                updates.push((id, last_start, Some(d.max(MIN_LEN_MS))));
            }
        } else if past {
            updates.push((id, s, Some(d)));
        }
    }
    (updates, deletes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(id: i64, s: i64, e: Option<i64>) -> Range {
        Range { id, start_ms: s, end_ms: e }
    }

    #[test]
    fn press_applies_lead_lag_and_clamps() {
        let n = press_window(10_000, 8_000, 4_000, Some(60_000));
        assert_eq!((n.start_ms, n.end_ms, n.adjusted), (2_000, Some(14_000), false));
        let n = press_window(3_000, 8_000, 4_000, Some(60_000));
        assert_eq!((n.start_ms, n.end_ms, n.adjusted), (0, Some(7_000), true));
        let n = press_window(59_000, 1_000, 4_000, Some(60_000));
        assert_eq!((n.start_ms, n.end_ms, n.adjusted), (58_000, Some(60_000), true));
        let n = press_window(5_000, 0, 0, None);
        assert_eq!((n.start_ms, n.end_ms), (5_000, Some(5_040)));
        let n = press_window(60_000, 0, 0, Some(60_000));
        assert_eq!((n.start_ms, n.end_ms), (59_960, Some(60_000)));
    }

    #[test]
    fn toggle_start_closes_running_sibling() {
        let group = [r(1, 0, Some(5_000)), r(2, 6_000, None)];
        let ts = start_toggle(20_000, Some(90_000), &group).unwrap();
        assert_eq!(ts.closed, vec![(2, 20_000)]);
        assert_eq!((ts.start.start_ms, ts.start.end_ms, ts.start.adjusted), (20_000, None, false));
        // Sibling started 10 ms ago: it keeps a frame, the new toggle starts after it.
        let ts = start_toggle(6_010, None, &group).unwrap();
        assert_eq!(ts.closed, vec![(2, 6_040)]);
        assert_eq!(ts.start.start_ms, 6_040);
        assert!(ts.start.adjusted);
    }

    #[test]
    fn toggle_start_conflicts() {
        assert!(matches!(start_toggle(1_000, None, &[r(2, 6_000, None)]), Err(WindowError::Conflict(_))));
        // Scrubbed back before an existing closed range: an open toggle would overlap it.
        assert!(matches!(start_toggle(1_000, None, &[r(2, 6_000, Some(9_000))]), Err(WindowError::Conflict(_))));
        // Inside a closed range: start moves to its end.
        let ts = start_toggle(7_000, None, &[r(2, 6_000, Some(9_000))]).unwrap();
        assert_eq!(ts.start.start_ms, 9_000);
    }

    #[test]
    fn stop_toggle_keeps_min_length_and_clamps() {
        assert_eq!(stop_toggle(1_000, 5_000, None).end_ms, Some(5_000));
        let n = stop_toggle(1_000, 900, None);
        assert_eq!((n.end_ms, n.adjusted), (Some(1_040), true));
        assert_eq!(stop_toggle(1_000, 99_000, Some(50_000)).end_ms, Some(50_000));
    }

    #[test]
    fn trim_stops_at_neighbours() {
        let nb = [r(1, 0, Some(10_000)), r(3, 20_000, Some(30_000))];
        let n = normalise_range(8_000, Some(25_000), None, &nb).unwrap();
        assert_eq!((n.start_ms, n.end_ms, n.adjusted), (10_000, Some(20_000), true));
        let n = normalise_range(12_000, Some(18_000), None, &nb).unwrap();
        assert!(!n.adjusted);
        assert!(matches!(normalise_range(9_990, Some(10_020), None, &nb), Err(WindowError::Conflict(_))));
        assert!(matches!(normalise_range(5_000, Some(4_000), None, &nb), Err(WindowError::Invalid(..))));
        assert!(matches!(normalise_range(12_000, None, None, &nb), Err(WindowError::Conflict(_))));
        let n = normalise_range(-5, Some(100_000), Some(50_000), &[]).unwrap();
        assert_eq!((n.start_ms, n.end_ms, n.adjusted), (0, Some(50_000), true));
    }

    #[test]
    fn labels_toggle_and_one_per_group() {
        let (l, a) = attach_label(&[(20, 1)], (21, 1));
        assert_eq!((l, a), (vec![(21, 1)], LabelAction::Labelled));
        let (l, a) = attach_label(&[(20, 1), (30, 2)], (20, 1));
        assert_eq!((l, a), (vec![(30, 2)], LabelAction::Unlabelled));
        let (l, _) = attach_label(&[(20, 1)], (30, 2));
        assert_eq!(l, vec![(20, 1), (30, 2)]);
        assert!(check_label_set(&[(20, 1), (21, 1)]).is_err());
        assert!(check_label_set(&[(20, 1), (20, 1)]).is_err());
        assert!(check_label_set(&[(20, 1), (30, 2)]).is_ok());
    }

    #[test]
    fn duration_clamp_shrinks_or_deletes() {
        let rows = [(1, 0, Some(5_000), false), (2, 9_000, Some(12_000), false), (3, 9_990, None, true), (4, 9_970, Some(11_000), false)];
        let (u, d) = clamp_to_duration(&rows, 10_000);
        assert_eq!(u, vec![(2, 9_000, Some(10_000)), (4, 9_960, Some(10_000))]);
        assert_eq!(d, vec![3]);
    }
}
