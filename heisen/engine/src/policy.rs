//! Auto-quarantine policy simulation over precomputed per-test stats.

use crate::model::Status;

/// Draft thresholds; the window is chosen by the caller when it loads the stats.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Draft {
    pub min_flip_rate: f64,
    pub min_evidence_pairs: i32,
}

/// Who created a test's open, unexpired quarantine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuarantineSource {
    Manual,
    Policy,
}

/// One test's stats for the simulated window plus its current quarantine.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub test_id: i64,
    pub status: Status,
    pub flip_rate: f64,
    pub evidence_pairs: i32,
    pub reruns_caused: i32,
    pub ci_ms_lost: i64,
    pub broken_failures: i32,
    /// Open and unexpired quarantine, if any. Expired quarantines no longer protect CI.
    pub quarantine: Option<QuarantineSource>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    /// Newly quarantined by the policy.
    In,
    /// Policy quarantine that would be released.
    Out,
    /// Stays quarantined; only listed when it hides broken failures.
    Stay,
}

impl ChangeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ChangeKind::In => "in",
            ChangeKind::Out => "out",
            ChangeKind::Stay => "stay",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub test_id: i64,
    pub kind: ChangeKind,
    pub flip_rate: f64,
    pub evidence_pairs: i32,
    pub risk_hidden_failures: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Impact {
    /// Size of the resulting set (open manual quarantines + matches).
    pub would_quarantine: i32,
    /// Open, unexpired quarantines today.
    pub currently_quarantined: i32,
    pub delta: i32,
    pub reruns_saved: i32,
    pub ci_ms_saved: i64,
    /// Broken-classified failures of tests in the resulting set.
    pub risk_hidden_failures: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Simulation {
    pub impact: Impact,
    /// Risky first (risk desc), then `in` (flip rate desc), then `out` (flip rate desc).
    pub changes: Vec<Change>,
}

impl Draft {
    /// Flaky in the window with enough flip rate and evidence. Broken tests never match.
    pub fn matches(&self, c: &Candidate) -> bool {
        c.status == Status::Flaky
            && c.flip_rate >= self.min_flip_rate
            && c.evidence_pairs >= self.min_evidence_pairs
    }
}

/// Simulate `draft` over `candidates` (one per test).
pub fn simulate(candidates: &[Candidate], draft: Draft) -> Simulation {
    let mut sim = Simulation::default();
    for c in candidates {
        let matched = draft.matches(c);
        if c.quarantine.is_some() {
            sim.impact.currently_quarantined += 1;
        }
        let in_set = matched || c.quarantine == Some(QuarantineSource::Manual);
        let kind = match (c.quarantine, matched) {
            (None, true) => Some(ChangeKind::In),
            (Some(QuarantineSource::Policy), false) => Some(ChangeKind::Out),
            (Some(_), _) if c.broken_failures > 0 => Some(ChangeKind::Stay),
            _ => None,
        };
        if in_set {
            sim.impact.would_quarantine += 1;
            sim.impact.reruns_saved += c.reruns_caused;
            sim.impact.ci_ms_saved += c.ci_ms_lost;
            sim.impact.risk_hidden_failures += c.broken_failures;
        }
        if let Some(kind) = kind {
            sim.changes.push(Change {
                test_id: c.test_id,
                kind,
                flip_rate: c.flip_rate,
                evidence_pairs: c.evidence_pairs,
                risk_hidden_failures: if in_set { c.broken_failures } else { 0 },
            });
        }
    }
    sim.impact.delta = sim.impact.would_quarantine - sim.impact.currently_quarantined;

    let group = |c: &Change| match (c.risk_hidden_failures > 0, c.kind) {
        (true, _) => 0,
        (false, ChangeKind::In) => 1,
        (false, ChangeKind::Out) => 2,
        (false, ChangeKind::Stay) => 3,
    };
    sim.changes.sort_by(|a, b| {
        group(a)
            .cmp(&group(b))
            .then(b.risk_hidden_failures.cmp(&a.risk_hidden_failures))
            .then(b.flip_rate.total_cmp(&a.flip_rate))
            .then(a.test_id.cmp(&b.test_id))
    });
    sim
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(
        id: i64,
        status: Status,
        flip: f64,
        pairs: i32,
        q: Option<QuarantineSource>,
    ) -> Candidate {
        Candidate {
            test_id: id,
            status,
            flip_rate: flip,
            evidence_pairs: pairs,
            reruns_caused: 2,
            ci_ms_lost: 1_000,
            broken_failures: 0,
            quarantine: q,
        }
    }

    const DRAFT: Draft = Draft {
        min_flip_rate: 0.1,
        min_evidence_pairs: 2,
    };

    #[test]
    fn matching_requires_flaky_rate_and_evidence() {
        assert!(DRAFT.matches(&cand(1, Status::Flaky, 0.1, 2, None)));
        assert!(!DRAFT.matches(&cand(1, Status::Flaky, 0.09, 5, None)));
        assert!(!DRAFT.matches(&cand(1, Status::Flaky, 0.5, 1, None)));
        assert!(!DRAFT.matches(&cand(1, Status::Broken, 0.5, 5, None)));
        assert!(!DRAFT.matches(&cand(1, Status::Healthy, 0.5, 5, None)));
    }

    #[test]
    fn in_out_and_savings() {
        let cands = [
            cand(1, Status::Flaky, 0.3, 4, None), // in
            cand(2, Status::Flaky, 0.2, 3, Some(QuarantineSource::Policy)), // stays silently
            cand(3, Status::Flaky, 0.05, 3, Some(QuarantineSource::Policy)), // out
            cand(4, Status::Healthy, 0.0, 0, Some(QuarantineSource::Manual)), // manual, kept
            cand(5, Status::Healthy, 0.0, 0, None),
        ];
        let sim = simulate(&cands, DRAFT);
        assert_eq!(sim.impact.currently_quarantined, 3);
        assert_eq!(sim.impact.would_quarantine, 3); // 1, 2, 4
        assert_eq!(sim.impact.delta, 0);
        assert_eq!(sim.impact.reruns_saved, 6);
        assert_eq!(sim.impact.ci_ms_saved, 3_000);
        assert_eq!(sim.impact.risk_hidden_failures, 0);
        let kinds: Vec<(i64, ChangeKind)> =
            sim.changes.iter().map(|c| (c.test_id, c.kind)).collect();
        assert_eq!(kinds, [(1, ChangeKind::In), (3, ChangeKind::Out)]);
    }

    #[test]
    fn manual_quarantine_hiding_a_regression_is_risk() {
        let mut hidden = cand(7, Status::Broken, 0.02, 0, Some(QuarantineSource::Manual));
        hidden.broken_failures = 11;
        let cands = [cand(1, Status::Flaky, 0.3, 4, None), hidden];
        let sim = simulate(&cands, DRAFT);
        assert_eq!(sim.impact.risk_hidden_failures, 11);
        assert_eq!(sim.changes[0].test_id, 7);
        assert_eq!(sim.changes[0].kind, ChangeKind::Stay);
        assert_eq!(sim.changes[0].risk_hidden_failures, 11);
        assert_eq!(sim.changes[1].kind, ChangeKind::In);
    }

    #[test]
    fn released_policy_quarantine_carries_no_risk() {
        let mut c = cand(3, Status::Broken, 0.0, 0, Some(QuarantineSource::Policy));
        c.broken_failures = 4;
        let sim = simulate(&[c], DRAFT);
        assert_eq!(sim.impact.risk_hidden_failures, 0);
        assert_eq!(sim.changes[0].kind, ChangeKind::Out);
        assert_eq!(sim.changes[0].risk_hidden_failures, 0);
    }
}
