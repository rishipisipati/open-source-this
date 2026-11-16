#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! Lintel policy engine. Pure: no I/O, no async, no database. The ONLY place sign-on rules are evaluated;
//! simulate, impact, user access and real OIDC sign-ins all call these functions.

pub mod diff;
pub mod engine;
pub mod impact;
pub mod model;
pub mod validate;

pub use diff::{diff, Change, ChangeKind};
pub use engine::{
    decide, evaluate, platform_from_user_agent, resolve_zone, verdict, Cidr, Compiled, Matched, Verdict, ZoneNets,
    DEFAULT_RULE_NAME,
};
pub use impact::{impact, ImpactInput, ImpactResult, OutcomeCounts};
pub use model::*;
pub use validate::{validate, validate_action, Errors, Known};

#[cfg(test)]
mod tests;
