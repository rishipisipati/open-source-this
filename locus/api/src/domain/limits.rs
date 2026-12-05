//! Caps (ADR section 4) and the cooperative `Deadline`, the only clock the engine sees.

use std::time::{Duration, Instant};

pub const MAX_EXPRESSIONS: usize = 100;
pub const MAX_TEXT_CHARS: usize = 500;
pub const MAX_AST_DEPTH: usize = 64;
pub const MAX_CALL_DEPTH: usize = 32;
/// Operations per evaluation with user functions expanded (f(x) = g(x) + g(x) chains double).
pub const MAX_EVAL_COST: usize = 5000;
pub const MAX_RESPONSE_VERTICES: usize = 100_000;
pub const MAX_POIS_PER_ROW: usize = 30;
pub const MAX_POIS_PER_RESPONSE: usize = 200;
pub const MAX_INTERSECTION_ROWS: usize = 10;
pub const MAX_TABLE_COLUMNS: usize = 10;
pub const MAX_TABLE_ROWS: usize = 1000;
pub const MAX_REGRESSION_PARAMS: usize = 8;
pub const MAX_LM_ITERATIONS: usize = 100;
pub const MAX_IMPLICIT_CELLS: usize = 256;

/// Per-request engine budget.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub samples_per_curve: usize,
}

impl Limits {
    pub const EVALUATE: Limits = Limits { samples_per_curve: 2000 };
    pub const THUMBNAIL: Limits = Limits { samples_per_curve: 400 };
}

/// Cooperative deadline: solvers and samplers poll it and stop early, flagging `truncated`.
#[derive(Debug, Clone, Copy)]
pub struct Deadline {
    end: Option<Instant>,
}

impl Deadline {
    pub fn after(d: Duration) -> Self {
        Deadline { end: Instant::now().checked_add(d) }
    }
    /// Never expires (tests, deterministic runs).
    pub fn never() -> Self {
        Deadline { end: None }
    }
    pub fn expired(&self) -> bool {
        self.end.is_some_and(|e| Instant::now() >= e)
    }
}
