//! Pure domain rules (no IO, no clock, no randomness). See handoff/arch/ADR.md section 4.
//! - `engine`: evidence extraction, negation, criterion evaluation, rollup, recommendation
//! - `text`: sentences, tokens, phrase search, numbers, durations, dates, UTF-16 offsets
//! - `tree`: criteria tree validation (422 paths)
//! - `sla`, `decide`, `replay`, `metrics`, `catalog`

pub mod catalog;
pub mod decide;
pub mod engine;
pub mod metrics;
pub mod replay;
pub mod sla;
pub mod text;
pub mod tree;
pub mod types;
