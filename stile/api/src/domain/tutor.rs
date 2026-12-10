//! The tutoring core shared by the HTTP service and the simulator (live and seed history):
//! evaluate a submitted line against the current line, decide the BKT observation, build hints.

use super::check::{check, prepare, Verdict};
use super::expr::ParseError;
use super::ideal::{next_step, IdealStep};
use super::rational::MathError;
use super::skills::{RejectReason, SkillCode};

#[derive(Debug, Clone, PartialEq)]
pub enum EngineError {
    /// The submitted text does not parse (message with a 1-based position).
    Parse(ParseError),
    /// A value does not fit in i64.
    Overflow,
}

impl From<MathError> for EngineError {
    fn from(_: MathError) -> Self {
        EngineError::Overflow
    }
}

fn parse_err(e: ParseError) -> EngineError {
    if e.overflow {
        EngineError::Overflow
    } else {
        EngineError::Parse(e)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StepEval {
    pub display: String,
    pub verdict: Verdict,
    /// Skill of the ideal next step from the current line (credited on errors and `multi`).
    pub expected: Option<SkillCode>,
    /// Skill credited when accepted.
    pub credited: Option<SkillCode>,
}

impl StepEval {
    pub fn accepted(&self) -> bool {
        matches!(self.verdict, Verdict::Accepted { .. })
    }
    pub fn solved(&self) -> bool {
        matches!(self.verdict, Verdict::Accepted { solved: true, .. })
    }
    /// Counts toward `errors_count` (rejected, except no_progress).
    pub fn is_error(&self) -> bool {
        matches!(&self.verdict, Verdict::Rejected { reason, .. } if *reason != RejectReason::NoProgress)
    }

    /// BKT observation of this event when it is the first on its line.
    pub fn observation(&self, first_on_line: bool) -> Option<(SkillCode, bool)> {
        if !first_on_line {
            return None;
        }
        match &self.verdict {
            Verdict::Accepted { .. } => self.credited.map(|s| (s, true)),
            Verdict::Rejected { reason: RejectReason::NoProgress, .. } => None,
            Verdict::Rejected { .. } => self.expected.map(|s| (s, false)),
        }
    }
}

/// Check `input` as the next line after `current` (the last accepted line).
pub fn evaluate(current: &str, input: &str) -> Result<StepEval, EngineError> {
    let prev = prepare(current).map_err(parse_err)?;
    let new = prepare(input).map_err(parse_err)?;
    let expected = next_step(&prev)?.map(|s| s.skill);
    let verdict = check(&prev, &new)?;
    let credited = match &verdict {
        Verdict::Accepted { skill, .. } => skill.or(expected),
        Verdict::Rejected { .. } => None,
    };
    Ok(StepEval { display: new.display(), verdict, expected, credited })
}

/// The ideal next step from the current line (None when the line is already solved).
pub fn ideal(current: &str) -> Result<Option<IdealStep>, EngineError> {
    let prev = prepare(current).map_err(parse_err)?;
    Ok(next_step(&prev)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn observations_follow_the_first_event_rule() {
        let ok = evaluate("3(x-2)=2x+7", "3x-6=2x+7").unwrap();
        assert_eq!(ok.observation(true), Some((SkillCode::Distribute, true)));
        assert_eq!(ok.observation(false), None);
        let bad = evaluate("3(x-2)=2x+7", "3x-2=2x+7").unwrap();
        assert!(bad.is_error());
        assert_eq!(bad.observation(true), Some((SkillCode::Distribute, false)));
        let same = evaluate("3(x-2)=2x+7", "3(x - 2) = 2x + 7").unwrap();
        assert!(!same.is_error());
        assert_eq!(same.observation(true), None);
        // multi credits the expected skill
        let multi = evaluate("3(x-2)=2x+7", "x-6=7").unwrap();
        assert_eq!(multi.credited, Some(SkillCode::Distribute));
        let solved = evaluate("x-6=7", "x=13").unwrap();
        assert!(solved.solved());
    }

    #[test]
    fn engine_errors() {
        assert!(matches!(evaluate("x=1", "x*x=1"), Err(EngineError::Parse(e)) if e.position == 2));
        assert_eq!(evaluate("x=1", "x=99999999999999999999"), Err(EngineError::Overflow));
        assert_eq!(evaluate("x=1", "4611686018427387904x+4611686018427387904x=1"), Err(EngineError::Overflow));
    }
}
