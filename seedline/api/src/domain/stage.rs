//! Creator pipeline stages and the forward-only transition rule used by the simulator and decisions.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Prospect,
    Invited,
    Accepted,
    SampleRequested,
    SampleApproved,
    Shipped,
    Posted,
    Selling,
    Declined,
    Rejected,
    Ghosted,
}

pub const ALL_STAGES: [Stage; 11] = [
    Stage::Prospect,
    Stage::Invited,
    Stage::Accepted,
    Stage::SampleRequested,
    Stage::SampleApproved,
    Stage::Shipped,
    Stage::Posted,
    Stage::Selling,
    Stage::Declined,
    Stage::Rejected,
    Stage::Ghosted,
];

/// Funnel stages in pipeline order (prospect excluded: every creator starts there).
pub const FUNNEL: [Stage; 7] = [
    Stage::Invited,
    Stage::Accepted,
    Stage::SampleRequested,
    Stage::SampleApproved,
    Stage::Shipped,
    Stage::Posted,
    Stage::Selling,
];

impl Stage {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Prospect => "prospect",
            Self::Invited => "invited",
            Self::Accepted => "accepted",
            Self::SampleRequested => "sample_requested",
            Self::SampleApproved => "sample_approved",
            Self::Shipped => "shipped",
            Self::Posted => "posted",
            Self::Selling => "selling",
            Self::Declined => "declined",
            Self::Rejected => "rejected",
            Self::Ghosted => "ghosted",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        ALL_STAGES.iter().copied().find(|st| st.as_str() == s)
    }

    pub fn is_negative(self) -> bool {
        matches!(self, Self::Declined | Self::Rejected | Self::Ghosted)
    }

    /// Pipeline rank; negative stages sit just after the stage they end.
    fn rank(self) -> u8 {
        match self {
            Self::Prospect => 0,
            Self::Invited => 2,
            Self::Declined => 3,
            Self::Accepted => 4,
            Self::SampleRequested => 6,
            Self::Rejected => 7,
            Self::SampleApproved => 8,
            Self::Shipped => 10,
            Self::Ghosted => 11,
            Self::Posted => 12,
            Self::Selling => 14,
        }
    }
}

/// Automatic (simulator/decision) transition: returns the new stage if the event moves the creator.
/// From a negative stage any positive event re-activates; otherwise only forward moves apply.
pub fn transition(current: Stage, event: Stage) -> Option<Stage> {
    if current == event {
        return None;
    }
    if current.is_negative() && !event.is_negative() {
        return Some(event);
    }
    (event.rank() > current.rank()).then_some(event)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forward_only() {
        assert_eq!(transition(Stage::Prospect, Stage::Invited), Some(Stage::Invited));
        assert_eq!(transition(Stage::Invited, Stage::Declined), Some(Stage::Declined));
        assert_eq!(transition(Stage::SampleRequested, Stage::Rejected), Some(Stage::Rejected));
        assert_eq!(transition(Stage::Selling, Stage::SampleRequested), None);
        assert_eq!(transition(Stage::Selling, Stage::Rejected), None);
        assert_eq!(transition(Stage::Shipped, Stage::Ghosted), Some(Stage::Ghosted));
        assert_eq!(transition(Stage::Ghosted, Stage::SampleRequested), Some(Stage::SampleRequested));
        assert_eq!(transition(Stage::Posted, Stage::Posted), None);
    }

    #[test]
    fn parse_round_trip() {
        for s in ALL_STAGES {
            assert_eq!(Stage::parse(s.as_str()), Some(s));
        }
        assert_eq!(Stage::parse("nope"), None);
    }
}
