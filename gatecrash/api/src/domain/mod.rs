//! Pure domain rules (no IO), adapted from the reference Rasch CAT engine:
//! - `rasch`: P(correct), information, EAP θ/SE (N(0,1) prior, 61 nodes)
//! - `rng`: seeded SplitMix64 streams per (ride seed, gate seq)
//! - `ride`: selection, option shuffle, speed limit, gate distance, scoring, health, streak
//! - `scale`: friendly rating
//! - `calibrate`: JMLE-style recalibration with centring and shrinkage
//! - `import`: CSV / JSON bank file parsing and per-row validation

pub mod calibrate;
pub mod import;
pub mod rasch;
pub mod ride;
pub mod rng;
pub mod scale;
