//! Pure domain engine (no I/O): CAT, scale, norms/tiers, decision rule, simulator, item templates.

pub mod cat;
pub mod items;
pub mod norms;
pub mod rule;
pub mod scale;
pub mod sim;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Domain {
    NumberSense,
    Operations,
    Fractions,
    Measurement,
    Ratio,
}

impl Domain {
    /// Fixed round-robin order.
    pub const ALL: [Domain; 5] = [
        Domain::NumberSense,
        Domain::Operations,
        Domain::Fractions,
        Domain::Measurement,
        Domain::Ratio,
    ];
    pub fn index(self) -> usize {
        match self {
            Domain::NumberSense => 0,
            Domain::Operations => 1,
            Domain::Fractions => 2,
            Domain::Measurement => 3,
            Domain::Ratio => 4,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Domain::NumberSense => "number_sense",
            Domain::Operations => "operations",
            Domain::Fractions => "fractions",
            Domain::Measurement => "measurement",
            Domain::Ratio => "ratio",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Domain::NumberSense => "Number sense",
            Domain::Operations => "Operations",
            Domain::Fractions => "Fractions",
            Domain::Measurement => "Measurement",
            Domain::Ratio => "Ratio",
        }
    }
    pub fn parse(s: &str) -> Option<Domain> {
        Domain::ALL.iter().copied().find(|d| d.as_str() == s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TestKind {
    Screening,
    Probe,
}

impl TestKind {
    pub fn as_str(self) -> &'static str {
        match self {
            TestKind::Screening => "screening",
            TestKind::Probe => "probe",
        }
    }
    pub fn parse(s: &str) -> Option<TestKind> {
        match s {
            "screening" => Some(TestKind::Screening),
            "probe" => Some(TestKind::Probe),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Season {
    Fall,
    Winter,
    Spring,
}

impl Season {
    pub const ALL: [Season; 3] = [Season::Fall, Season::Winter, Season::Spring];
    pub fn as_str(self) -> &'static str {
        match self {
            Season::Fall => "fall",
            Season::Winter => "winter",
            Season::Spring => "spring",
        }
    }
    pub fn parse(s: &str) -> Option<Season> {
        Season::ALL.iter().copied().find(|d| d.as_str() == s)
    }
}

/// Tier, ordered from least to most intensive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    OnTrack,
    Watch,
    Support,
    Intensive,
}

impl Tier {
    pub const ALL: [Tier; 4] = [Tier::OnTrack, Tier::Watch, Tier::Support, Tier::Intensive];
    pub fn rank(self) -> u8 {
        match self {
            Tier::OnTrack => 0,
            Tier::Watch => 1,
            Tier::Support => 2,
            Tier::Intensive => 3,
        }
    }
}
