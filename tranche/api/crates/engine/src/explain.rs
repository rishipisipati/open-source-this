//! Explain traces: steps emitted while computing, so an explanation can never disagree with the
//! number it explains (ADR D5).

use serde::{Deserialize, Serialize};

/// Unit of a computed value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    Shares,
    Money,
    Price,
    Ratio,
}

/// Where an input value came from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    /// `transaction`, `share_class`, `stakeholder`, `scenario_input`, `company_setting`, `captable`.
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seq: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    pub label: String,
}

impl Source {
    pub fn scenario_input(field: &str, label: &str) -> Self {
        Source { kind: "scenario_input".into(), field: Some(field.into()), label: label.into(), ..Default::default() }
    }
    pub fn transaction(id: String, seq: i64, label: String) -> Self {
        Source { kind: "transaction".into(), id: Some(id), seq: Some(seq), label, ..Default::default() }
    }
    pub fn share_class(id: String, label: String) -> Self {
        Source { kind: "share_class".into(), id: Some(id), label, ..Default::default() }
    }
    pub fn captable(label: String) -> Self {
        Source { kind: "captable".into(), label, ..Default::default() }
    }
}

/// One named input to a step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Input {
    pub name: String,
    pub value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step_ref: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
}

impl Input {
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Input { name: name.into(), value: value.into(), step_ref: None, source: None }
    }
    pub fn step(name: impl Into<String>, value: impl Into<String>, step: impl Into<String>) -> Self {
        Input { name: name.into(), value: value.into(), step_ref: Some(step.into()), source: None }
    }
    pub fn src(name: impl Into<String>, value: impl Into<String>, source: Source) -> Self {
        Input { name: name.into(), value: value.into(), step_ref: None, source: Some(source) }
    }
}

/// One derivation step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub id: String,
    pub label: String,
    pub formula: String,
    pub substituted: String,
    pub inputs: Vec<Input>,
    pub value: String,
    pub unit: Unit,
}

impl Step {
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        formula: impl Into<String>,
        substituted: impl Into<String>,
        inputs: Vec<Input>,
        value: impl Into<String>,
        unit: Unit,
    ) -> Self {
        Step {
            id: id.into(),
            label: label.into(),
            formula: formula.into(),
            substituted: substituted.into(),
            inputs,
            value: value.into(),
            unit,
        }
    }
}

/// Conventions quoted on explain panels.
pub const CONV_RATIO: &str = "Ratios are exact fractions rounded half-up to 10 decimal places.";
pub const CONV_FD: &str = "Fully diluted excludes unconverted SAFEs (shown separately as an estimate).";
pub const CONV_PRICE: &str = "Prices are rounded half-up to 6 decimal places; the issued price is the rounded value.";
pub const CONV_SHARES: &str = "Shares derived from money are rounded down; a pool top-up is rounded up.";
pub const CONV_CENTS: &str =
    "Payouts are allocated to the cent by largest remainder so they sum exactly to net proceeds.";
pub const SAFE_EXIT_NOTE: &str = "Unconverted SAFEs are modeled as non-participating at 1x with as-converted shares on the liquidity capitalization.";
