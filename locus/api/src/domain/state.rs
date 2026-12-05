//! GraphState / Expression types (stored JSONB and evaluate input) and their validation.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

use super::limits::{MAX_EXPRESSIONS, MAX_TABLE_COLUMNS, MAX_TABLE_ROWS, MAX_TEXT_CHARS};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphState {
    pub schema_version: i64,
    pub expressions: Vec<Expression>,
    pub viewport: Viewport,
    pub settings: Settings,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Expression {
    pub id: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidden: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_style: Option<LineStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slider: Option<SliderBounds>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<Table>,
}

impl Expression {
    pub fn is_hidden(&self) -> bool {
        self.hidden.unwrap_or(false)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LineStyle {
    Solid,
    Dashed,
    Dotted,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SliderBounds {
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Table {
    pub columns: Vec<TableColumn>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TableColumn {
    pub name: String,
    pub values: Vec<Option<f64>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Viewport {
    pub xmin: f64,
    pub xmax: f64,
    pub ymin: f64,
    pub ymax: f64,
}

impl Viewport {
    pub const DEFAULT: Viewport = Viewport { xmin: -10.0, xmax: 10.0, ymin: -6.25, ymax: 6.25 };
    pub fn width(&self) -> f64 {
        self.xmax - self.xmin
    }
    pub fn height(&self) -> f64 {
        self.ymax - self.ymin
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub grid: bool,
    pub axis_labels: bool,
    #[serde(default)]
    pub degrees: bool,
}

impl GraphState {
    pub fn blank() -> Self {
        GraphState {
            schema_version: 1,
            expressions: Vec::new(),
            viewport: Viewport::DEFAULT,
            settings: Settings { grid: true, axis_labels: true, degrees: false },
        }
    }
}

/// Field path -> message pairs; empty means valid.
pub type Problems = Vec<(String, String)>;

pub fn valid_id(id: &str) -> bool {
    (1..=36).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// `^[A-Za-z](_?[0-9]{1,2})?$`
pub fn valid_column_name(n: &str) -> bool {
    let b = n.as_bytes();
    let Some((first, rest)) = b.split_first() else { return false };
    if !first.is_ascii_alphabetic() {
        return false;
    }
    let digits = rest.strip_prefix(b"_").unwrap_or(rest);
    if rest.starts_with(b"_") && digits.is_empty() {
        return false;
    }
    digits.len() <= 2 && digits.iter().all(u8::is_ascii_digit) && (rest.is_empty() || !digits.is_empty())
}

pub fn validate_viewport(v: &Viewport, path: &str, out: &mut Problems) {
    let vals = [v.xmin, v.xmax, v.ymin, v.ymax];
    if vals.iter().any(|x| !x.is_finite() || x.abs() > 1e12) {
        out.push((path.into(), "Viewport values must be finite and at most 1e12 in size.".into()));
        return;
    }
    for (span, axis) in [(v.width(), "x"), (v.height(), "y")] {
        if !(1e-9..=1e12).contains(&span) {
            out.push((path.into(), format!("The {axis} range must be increasing with a span between 1e-9 and 1e12.")));
        }
    }
}

/// Validate expressions (ids unique, caps, slider bounds, tables). `path` is the field prefix.
pub fn validate_expressions(exprs: &[Expression], path: &str, out: &mut Problems) {
    if exprs.len() > MAX_EXPRESSIONS {
        out.push((path.into(), format!("At most {MAX_EXPRESSIONS} expressions.")));
        return;
    }
    let mut ids = BTreeSet::new();
    let mut columns = BTreeSet::new();
    for (i, e) in exprs.iter().enumerate() {
        let p = format!("{path}[{i}]");
        if !valid_id(&e.id) {
            out.push((format!("{p}.id"), "Use 1-36 letters, digits, _ or -.".into()));
        } else if !ids.insert(e.id.as_str()) {
            out.push((format!("{p}.id"), "Expression ids must be unique.".into()));
        }
        if e.text.chars().count() > MAX_TEXT_CHARS {
            out.push((format!("{p}.text"), format!("At most {MAX_TEXT_CHARS} characters.")));
        }
        if let Some(c) = e.color {
            if !(1..=8).contains(&c) {
                out.push((format!("{p}.color"), "Colour must be 1-8.".into()));
            }
        }
        if let Some(s) = &e.slider {
            if !(s.min.is_finite() && s.max.is_finite() && s.step.is_finite()) || s.min >= s.max || s.step <= 0.0 {
                out.push((format!("{p}.slider"), "Slider needs finite min < max and step > 0.".into()));
            }
        }
        if let Some(t) = &e.table {
            if t.columns.is_empty() || t.columns.len() > MAX_TABLE_COLUMNS {
                out.push((format!("{p}.table.columns"), format!("A table has 1-{MAX_TABLE_COLUMNS} columns.")));
            }
            for (j, c) in t.columns.iter().enumerate() {
                let cp = format!("{p}.table.columns[{j}]");
                if !valid_column_name(&c.name) {
                    out.push((format!("{cp}.name"), "Use a letter with an optional subscript, like x1 or y_2.".into()));
                } else if !columns.insert(c.name.as_str()) {
                    out.push((format!("{cp}.name"), "Column names must be unique across tables.".into()));
                }
                if c.values.len() > MAX_TABLE_ROWS {
                    out.push((format!("{cp}.values"), format!("At most {MAX_TABLE_ROWS} rows.")));
                }
                if c.values.iter().flatten().any(|v| !v.is_finite()) {
                    out.push((format!("{cp}.values"), "Cells must be finite numbers or null.".into()));
                }
            }
        }
    }
}

pub fn validate_state(s: &GraphState, path: &str, out: &mut Problems) {
    if s.schema_version != 1 {
        out.push((format!("{path}.schema_version"), "Only schema_version 1 is supported.".into()));
    }
    validate_expressions(&s.expressions, &format!("{path}.expressions"), out);
    validate_viewport(&s.viewport, &format!("{path}.viewport"), out);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn column_names() {
        for ok in ["x", "x1", "y_2", "Q12", "a_10"] {
            assert!(valid_column_name(ok), "{ok}");
        }
        for bad in ["", "1x", "x_", "x123", "xy", "x_1a", "_1"] {
            assert!(!valid_column_name(bad), "{bad}");
        }
    }

    #[test]
    fn state_validation() {
        let mut s = GraphState::blank();
        let mut p = Vec::new();
        validate_state(&s, "state", &mut p);
        assert!(p.is_empty());
        s.viewport.xmax = s.viewport.xmin;
        s.expressions.push(Expression {
            id: "bad id".into(),
            text: "x".repeat(501),
            color: Some(9),
            hidden: None,
            line_style: None,
            slider: Some(SliderBounds { min: 1.0, max: 0.0, step: 0.1 }),
            table: None,
        });
        validate_state(&s, "state", &mut p);
        assert_eq!(p.len(), 5, "{p:?}");
    }
}
