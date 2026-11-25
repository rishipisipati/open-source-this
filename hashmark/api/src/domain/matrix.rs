//! Codes x labels matrix: per code row, per label column, count + total duration of closed
//! instances (running toggles count but add no duration), a no-label column and totals.

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tally {
    pub count: i64,
    pub duration_ms: i64,
}

impl Tally {
    fn add(&mut self, duration: Option<i64>) {
        self.count += 1;
        self.duration_ms += duration.unwrap_or(0);
    }
}

/// The facts the matrix needs about one instance.
#[derive(Debug, Clone)]
pub struct Fact {
    pub button_id: i64,
    /// end - start, None while a toggle runs.
    pub duration_ms: Option<i64>,
    pub label_ids: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub button_id: i64,
    pub total: Tally,
    pub no_label: Tally,
    /// One per column label, same order as the `labels` argument.
    pub cells: Vec<Tally>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Matrix {
    pub rows: Vec<Row>,
    pub column_totals: Vec<Tally>,
    pub grand_total: Tally,
}

/// Aggregate. `rows` = code button ids in display order (every instance's button should be listed;
/// instances of unlisted buttons still count in the grand total). `labels` = column label ids.
pub fn aggregate(rows: &[i64], labels: &[i64], facts: &[Fact]) -> Matrix {
    let mut out: Vec<Row> = rows
        .iter()
        .map(|&b| Row { button_id: b, total: Tally::default(), no_label: Tally::default(), cells: vec![Tally::default(); labels.len()] })
        .collect();
    let mut column_totals = vec![Tally::default(); labels.len()];
    let mut grand_total = Tally::default();
    for f in facts {
        grand_total.add(f.duration_ms);
        let row = out.iter_mut().find(|r| r.button_id == f.button_id);
        for (ci, l) in labels.iter().enumerate() {
            if f.label_ids.contains(l) {
                column_totals[ci].add(f.duration_ms);
            }
        }
        let Some(row) = row else { continue };
        row.total.add(f.duration_ms);
        if f.label_ids.is_empty() {
            row.no_label.add(f.duration_ms);
        }
        for (ci, l) in labels.iter().enumerate() {
            if f.label_ids.contains(l) {
                row.cells[ci].add(f.duration_ms);
            }
        }
    }
    Matrix { rows: out, column_totals, grand_total }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_durations_and_no_label() {
        let facts = vec![
            Fact { button_id: 3, duration_ms: Some(12_000), label_ids: vec![20, 30] },
            Fact { button_id: 3, duration_ms: Some(10_000), label_ids: vec![] },
            Fact { button_id: 4, duration_ms: None, label_ids: vec![20] },
            Fact { button_id: 9, duration_ms: Some(1_000), label_ids: vec![] },
        ];
        let m = aggregate(&[3, 4], &[20, 21, 30], &facts);
        assert_eq!(m.rows[0].total, Tally { count: 2, duration_ms: 22_000 });
        assert_eq!(m.rows[0].no_label, Tally { count: 1, duration_ms: 10_000 });
        assert_eq!(m.rows[0].cells, vec![Tally { count: 1, duration_ms: 12_000 }, Tally::default(), Tally { count: 1, duration_ms: 12_000 }]);
        assert_eq!(m.rows[1].cells[0], Tally { count: 1, duration_ms: 0 });
        assert_eq!(m.column_totals[0], Tally { count: 2, duration_ms: 12_000 });
        assert_eq!(m.grand_total, Tally { count: 4, duration_ms: 23_000 });
    }
}
