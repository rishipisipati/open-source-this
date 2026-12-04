//! Shared value types of the engine: explain traces, stats and small enums.
//! They derive `Serialize`/`ToSchema` so the HTTP layer can emit them unchanged.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// Option label of a single-best-answer MCQ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, ToSchema)]
pub enum OptionLabel {
    A,
    B,
    C,
    D,
}

impl OptionLabel {
    pub const ALL: [OptionLabel; 4] = [OptionLabel::A, OptionLabel::B, OptionLabel::C, OptionLabel::D];

    pub fn index(self) -> u8 {
        match self {
            OptionLabel::A => 0,
            OptionLabel::B => 1,
            OptionLabel::C => 2,
            OptionLabel::D => 3,
        }
    }

    pub fn from_index(i: u8) -> Option<OptionLabel> {
        Self::ALL.get(usize::from(i)).copied()
    }

    pub fn as_str(self) -> &'static str {
        match self {
            OptionLabel::A => "A",
            OptionLabel::B => "B",
            OptionLabel::C => "C",
            OptionLabel::D => "D",
        }
    }

    pub fn parse(s: &str) -> Option<OptionLabel> {
        match s {
            "A" => Some(OptionLabel::A),
            "B" => Some(OptionLabel::B),
            "C" => Some(OptionLabel::C),
            "D" => Some(OptionLabel::D),
            _ => None,
        }
    }
}

/// Item workflow status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ItemStatus {
    Draft,
    InReview,
    Approved,
    Retired,
}

impl ItemStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            ItemStatus::Draft => "draft",
            ItemStatus::InReview => "in_review",
            ItemStatus::Approved => "approved",
            ItemStatus::Retired => "retired",
        }
    }

    pub fn parse(s: &str) -> Option<ItemStatus> {
        match s {
            "draft" => Some(ItemStatus::Draft),
            "in_review" => Some(ItemStatus::InReview),
            "approved" => Some(ItemStatus::Approved),
            "retired" => Some(ItemStatus::Retired),
            _ => None,
        }
    }

    /// Allowed workflow moves (contract: transitionItem description).
    pub fn can_move_to(self, to: ItemStatus) -> bool {
        use ItemStatus::*;
        matches!(
            (self, to),
            (Draft, InReview)
                | (Draft, Retired)
                | (InReview, Draft)
                | (InReview, Approved)
                | (InReview, Retired)
                | (Approved, InReview)
                | (Approved, Retired)
                | (Retired, Draft)
        )
    }
}

/// Automatic item-analysis flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum FlagCode {
    TooHard,
    TooEasy,
    Weak,
    Negative,
    DeadDistractor,
    PossibleMiskey,
}

impl FlagCode {
    pub fn label(self) -> &'static str {
        match self {
            FlagCode::TooHard => "Too hard",
            FlagCode::TooEasy => "Too easy",
            FlagCode::Weak => "Weak discrimination",
            FlagCode::Negative => "Negative discrimination",
            FlagCode::DeadDistractor => "Non-functioning distractor",
            FlagCode::PossibleMiskey => "Possible miskey",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            FlagCode::TooHard => "too_hard",
            FlagCode::TooEasy => "too_easy",
            FlagCode::Weak => "weak",
            FlagCode::Negative => "negative",
            FlagCode::DeadDistractor => "dead_distractor",
            FlagCode::PossibleMiskey => "possible_miskey",
        }
    }
}

/// Value of one explain-trace input: a number or a short text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(untagged)]
pub enum InputValue {
    Number(f64),
    Text(String),
}

impl From<f64> for InputValue {
    fn from(v: f64) -> Self {
        InputValue::Number(v)
    }
}
impl From<i64> for InputValue {
    fn from(v: i64) -> Self {
        InputValue::Number(v as f64)
    }
}
impl From<i32> for InputValue {
    fn from(v: i32) -> Self {
        InputValue::Number(f64::from(v))
    }
}
impl From<usize> for InputValue {
    fn from(v: usize) -> Self {
        InputValue::Number(v as f64)
    }
}
impl From<&str> for InputValue {
    fn from(v: &str) -> Self {
        InputValue::Text(v.to_string())
    }
}
impl From<String> for InputValue {
    fn from(v: String) -> Self {
        InputValue::Text(v)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct TraceInput {
    pub name: String,
    pub value: InputValue,
    /// Where the input came from, e.g. "Form A" or "domain prior (estimated)".
    pub source: String,
}

/// The "receipt" behind a number: formula, inputs, worked steps and a plain sentence.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ExplainTrace {
    pub key: String,
    pub label: String,
    pub formula: String,
    pub inputs: Vec<TraceInput>,
    pub steps: Vec<String>,
    #[schema(required = true)]
    pub result: Option<f64>,
    pub sentence: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub caveats: Vec<String>,
}

impl ExplainTrace {
    pub fn new(key: impl Into<String>, label: impl Into<String>, formula: impl Into<String>) -> Self {
        ExplainTrace {
            key: key.into(),
            label: label.into(),
            formula: formula.into(),
            inputs: Vec::new(),
            steps: Vec::new(),
            result: None,
            sentence: String::new(),
            caveats: Vec::new(),
        }
    }

    pub fn input(mut self, name: impl Into<String>, value: impl Into<InputValue>, source: impl Into<String>) -> Self {
        self.inputs.push(TraceInput { name: name.into(), value: value.into(), source: source.into() });
        self
    }

    pub fn step(mut self, s: impl Into<String>) -> Self {
        self.steps.push(s.into());
        self
    }

    pub fn result(mut self, r: Option<f64>) -> Self {
        self.result = r;
        self
    }

    pub fn sentence(mut self, s: impl Into<String>) -> Self {
        self.sentence = s.into();
        self
    }

    pub fn caveat(mut self, s: impl Into<String>) -> Self {
        self.caveats.push(s.into());
        self
    }
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// A number the UI can explain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Stat {
    #[schema(required = true)]
    pub value: Option<f64>,
    /// True when any input is a domain prior rather than observed history (omitted when false).
    #[serde(default, skip_serializing_if = "is_false")]
    pub estimated: bool,
    pub trace: ExplainTrace,
}

impl Stat {
    pub fn new(value: Option<f64>, trace: ExplainTrace) -> Self {
        Stat { value, estimated: false, trace: trace.result(value) }
    }

    pub fn estimated(mut self, e: bool) -> Self {
        self.estimated = e;
        self
    }
}

/// Round half away from zero to `dp` decimals (f64::round is half-away-from-zero).
pub fn round_dp(x: f64, dp: i32) -> f64 {
    let m = 10f64.powi(dp);
    let r = (x * m).round() / m;
    if r == 0.0 {
        0.0
    } else {
        r
    }
}

/// Format a number for trace steps: rounded to `dp` decimals, trailing zeros trimmed.
pub fn fmt(x: f64, dp: usize) -> String {
    if !x.is_finite() {
        return "undefined".to_string();
    }
    let r = round_dp(x, dp as i32);
    let s = format!("{r:.dp$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

/// Format a proportion as a percentage with one decimal ("61.3%").
pub fn pct(x: f64) -> String {
    format!("{}%", fmt(x * 100.0, 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounding_is_half_away_from_zero() {
        assert_eq!(round_dp(0.12345, 4), 0.1235);
        assert_eq!(round_dp(-0.12345, 4), -0.1235);
        assert_eq!(round_dp(-0.00001, 4), 0.0);
        assert_eq!(fmt(0.7100, 4), "0.71");
        assert_eq!(fmt(42.0, 2), "42");
        assert_eq!(pct(0.6125), "61.3%");
    }

    #[test]
    fn transitions_follow_contract() {
        use ItemStatus::*;
        assert!(Draft.can_move_to(InReview));
        assert!(Approved.can_move_to(InReview));
        assert!(!Draft.can_move_to(Approved));
        assert!(!Retired.can_move_to(Approved));
        assert!(!Approved.can_move_to(Approved));
    }
}
