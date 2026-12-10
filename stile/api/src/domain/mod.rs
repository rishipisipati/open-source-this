//! Pure domain rules (no IO, no async, no sqlx). The only place math lives.
//! Every function is deterministic given its inputs; randomness is passed in as an RNG.

pub mod bkt;
pub mod check;
pub mod expr;
pub mod generator;
pub mod ideal;
pub mod live;
pub mod rational;
pub mod selection;
pub mod simulator;
pub mod skills;
pub mod tutor;
