//! Tells core: parsers, normalized model, metrics, findings and the view model.
//! No browser dependencies; everything here runs natively in tests and in wasm.
//!
//! Pipeline (handoff/arch/ADR.md): files -> `parse` (per file, via `zipread`) ->
//! `session` merge + dedupe + `Model::canonicalize` -> `metrics` -> `findings` ->
//! `view_build` -> `view::ViewModel` (the only thing that leaves the worker).

pub mod config;
pub mod findings;
pub mod ids;
pub mod metrics;
pub mod model;
pub mod parse;
pub mod session;
pub mod time;
pub mod view;
pub mod view_build;
pub mod zipread;

pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");
