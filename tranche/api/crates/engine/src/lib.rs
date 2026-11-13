//! Tranche engine: pure, deterministic cap table math in exact rationals.
//!
//! No I/O, no clock, no async. Every number the product shows is computed here (ADR D1), following
//! `handoff/arch/domain-math.md`; the unit tests are the golden examples from that document.

pub mod captable;
pub mod explain;
pub mod ledger;
pub mod num;
pub mod round;
pub mod vesting;
pub mod waterfall;

/// Engine version stamped on projections, scenarios and waterfalls.
pub const ENGINE_VERSION: &str = "1.0.0";
