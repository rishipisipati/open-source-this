//! Pure domain rules (no IO), adapted from the reference Rasch CAT engine:
//! - `rasch`: P(correct), information, EAP θ/SE (N(0,1) prior, 61 nodes)
//! - `rng`: seeded SplitMix64 streams per (ride seed, gate seq)
//! - `ride`: selection (P≈0.77, rematches, review; Speedrun course order), option shuffle, speed limit,
//!   gate distance, curve, scoring, health + pip regen, streak
//! - `speedrun`: courses, server gate timing, splits, sum of best, medals, rider titles
//! - `fluency`: per-item New/Learned/Fluent/Locked
//! - `streak`: daily streak with freezes (credit + read-time view)
//! - `scale`: friendly rating
//! - `calibrate`: JMLE-style recalibration with centring and shrinkage
//! - `import`: CSV / JSON bank file parsing and per-row validation

pub mod calibrate;
pub mod fluency;
pub mod import;
pub mod rasch;
pub mod ride;
pub mod rng;
pub mod scale;
pub mod speedrun;
pub mod streak;
