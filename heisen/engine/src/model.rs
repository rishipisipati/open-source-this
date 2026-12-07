//! Input types shared by the analysis functions.

/// The analysis windows (days) the product supports.
pub const WINDOWS: [u16; 4] = [7, 14, 30, 90];

/// Outcome of one test in one attempt of one run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Outcome {
    Pass,
    /// `<failure>` or `<error>`.
    Fail,
    Skip,
}

impl Outcome {
    /// Storage code used by the `results.outcome` column (0 pass, 1 fail, 2 skipped).
    pub fn code(self) -> i16 {
        match self {
            Outcome::Pass => 0,
            Outcome::Fail => 1,
            Outcome::Skip => 2,
        }
    }

    /// Inverse of [`Outcome::code`]; unknown codes are treated as skipped (ignored).
    pub fn from_code(code: i16) -> Self {
        match code {
            0 => Outcome::Pass,
            1 => Outcome::Fail,
            _ => Outcome::Skip,
        }
    }

    /// Severity used when two reports disagree about the same attempt: fail beats pass
    /// beats skipped.
    pub fn severity(self) -> u8 {
        match self {
            Outcome::Fail => 2,
            Outcome::Pass => 1,
            Outcome::Skip => 0,
        }
    }
}

/// Engine classification of a test in a window. Quarantine is an overlay, not a status.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Status {
    Broken,
    Flaky,
    Healthy,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Healthy => "healthy",
            Status::Flaky => "flaky",
            Status::Broken => "broken",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "healthy" => Some(Status::Healthy),
            "flaky" => Some(Status::Flaky),
            "broken" => Some(Status::Broken),
            _ => None,
        }
    }
}

/// One CI run (all attempts share the run id).
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub id: i64,
    pub sha: String,
    /// Unix seconds of the first attempt.
    pub started_at: i64,
    /// Wall time per attempt in ms; index 0 is attempt 1.
    pub attempt_durations_ms: Vec<i64>,
}

/// One result row: a test in one attempt of one run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TestResult {
    pub test_id: i64,
    pub run_id: i64,
    /// 1-based attempt number.
    pub attempt: i16,
    pub outcome: Outcome,
    pub duration_ms: i32,
}

/// Everything [`crate::analyze`] needs about one project.
#[derive(Clone, Debug, Default)]
pub struct History {
    /// Runs in any order. Analysis orders them by start time (then id), so a test's
    /// results are compared in the order CI produced them.
    pub runs: Vec<Run>,
    /// Results in any order. Results whose run is missing from `runs` are ignored.
    pub results: Vec<TestResult>,
    /// Every known test of the project, including ones without results in the horizon.
    pub test_ids: Vec<i64>,
}
