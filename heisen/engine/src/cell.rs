//! The compact matrix/history cell string: `^q?[pfsx]*$`.

use crate::model::Outcome;

/// One attempt of a test in a run, in attempt order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellAttempt {
    pub outcome: Outcome,
    /// The failure lies inside a broken streak (rendered `x` instead of `f`).
    pub broken: bool,
}

/// Encode one test in one run: one char per attempt (`p` pass, `f` fail, `x` fail classified
/// as broken, `s` skipped), prefixed by `q` when the test was quarantined at the time.
/// No attempts means the test did not run (empty string, never `q` alone).
pub fn cell(attempts: &[CellAttempt], quarantined: bool) -> String {
    if attempts.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(attempts.len() + 1);
    if quarantined {
        out.push('q');
    }
    out.extend(attempts.iter().map(|a| match (a.outcome, a.broken) {
        (Outcome::Pass, _) => 'p',
        (Outcome::Fail, false) => 'f',
        (Outcome::Fail, true) => 'x',
        (Outcome::Skip, _) => 's',
    }));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(outcome: Outcome, broken: bool) -> CellAttempt {
        CellAttempt { outcome, broken }
    }

    #[test]
    fn encodes_attempts_in_order() {
        assert_eq!(cell(&[a(Outcome::Pass, false)], false), "p");
        assert_eq!(
            cell(&[a(Outcome::Fail, false), a(Outcome::Pass, false)], true),
            "qfp"
        );
        assert_eq!(
            cell(&[a(Outcome::Fail, true), a(Outcome::Fail, true)], false),
            "xx"
        );
        assert_eq!(cell(&[a(Outcome::Skip, false)], false), "s");
    }

    #[test]
    fn did_not_run_is_empty_even_when_quarantined() {
        assert_eq!(cell(&[], true), "");
    }
}
