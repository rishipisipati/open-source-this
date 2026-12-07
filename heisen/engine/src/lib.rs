//! Heisen's domain rules in one place: no I/O, no clock, no async.
//!
//! Callers pass history in and get classifications, statistics and policy simulations
//! back. Time is always an argument (`now`, unix seconds), never read from the system.
//!
//! * [`analyze`] classifies every test (healthy / flaky / broken) per window, computes flip
//!   rates with a Wilson 95% interval, same-SHA evidence, broken streaks and headline KPIs.
//! * [`evidence_pairs`] picks the concrete pass/fail pair that proves a test is flaky.
//! * [`normalize`] turns a raw failure message into a grouping key.
//! * [`simulate`] re-scores a draft auto-quarantine policy over precomputed stats.
//! * [`cell`] encodes one test's attempts in one run as the compact matrix string.

mod analyze;
mod cell;
mod evidence;
mod model;
mod normalize;
mod policy;
mod stats;

pub use analyze::{analyze, Analysis, BrokenStreak, KpiValues, ProjectKpis, TestStats};
pub use cell::{cell, CellAttempt};
pub use evidence::{evidence_pairs, AttemptRef, EvidencePair};
pub use model::{History, Outcome, Run, Status, TestResult, WINDOWS};
pub use normalize::{normalize, NormalizedMessage};
pub use policy::{
    simulate, Candidate, Change, ChangeKind, Draft, Impact, QuarantineSource, Simulation,
};
pub use stats::{flip_rate, wilson_interval};

/// Seconds in one day; windows and KPI series are day-granular.
pub const DAY_SECS: i64 = 86_400;

/// A test needs this many consecutive red runs (no pass on any of their SHAs) to be
/// classified as broken rather than unlucky-flaky.
pub const MIN_BROKEN_STREAK_RUNS: usize = 3;
