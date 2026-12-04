//! Plumbline engine: all psychometrics, evaluation, auto-fill, simulation and scoring.
//! Pure: no I/O, no clock, no global RNG. Same input, same output.

pub mod analysis;
pub mod assemble;
pub mod bank;
pub mod evaluate;
pub mod normal;
pub mod simulate;
pub mod types;

pub use types::{ExplainTrace, FlagCode, InputValue, ItemStatus, OptionLabel, Stat};

/// Number-correct score of one attempt against the keys (index = position - 1).
pub fn score(keys: &[OptionLabel], choices: &[Option<OptionLabel>]) -> i32 {
    keys.iter().zip(choices.iter()).filter(|(k, c)| c.as_ref() == Some(*k)).count() as i32
}

/// Pass rule: score at or above the cut.
pub fn passed(score: i32, cut: i32) -> bool {
    score >= cut
}

/// Allowed minutes for an accommodation multiplier stored as a percentage: ceil(duration x pct / 100).
pub fn allowed_minutes(duration_minutes: i32, multiplier_pct: i16) -> i64 {
    let num = i64::from(duration_minutes) * i64::from(multiplier_pct);
    (num + 99) / 100
}

#[cfg(test)]
mod tests {
    use super::*;
    use OptionLabel::*;

    #[test]
    fn scoring_counts_matches() {
        assert_eq!(score(&[A, B, C], &[Some(A), None, Some(C)]), 2);
        assert_eq!(score(&[A, B], &[Some(A)]), 1);
        assert!(passed(42, 42));
        assert!(!passed(41, 42));
    }

    #[test]
    fn accommodation_rounds_up() {
        assert_eq!(allowed_minutes(60, 150), 90);
        assert_eq!(allowed_minutes(45, 125), 57);
        assert_eq!(allowed_minutes(1, 100), 1);
    }
}
