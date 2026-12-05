//! The Locus math engine: pure and deterministic. No DB, no I/O, no clock except the injected
//! `Deadline`. `evaluate` is the single entry point used by `POST /api/evaluate` and thumbnails.

pub mod ast;
pub mod describe;
pub mod eval;
pub mod examples;
pub mod geom;
pub mod implicit;
pub mod latex;
pub mod lexer;
pub mod limits;
pub mod parser;
pub mod poi;
pub mod profile;
pub mod regress;
pub mod resolve;
pub mod sample;
pub mod state;
pub mod svg;

use serde::ser::SerializeMap;
use serde::{Serialize, Serializer};

use ast::{RelOp, Span};
use eval::{Code, Program, Vars};
use geom::{round_sig, Frame, Sink};
use limits::{Deadline, Limits, MAX_INTERSECTION_ROWS, MAX_POIS_PER_RESPONSE, MAX_POIS_PER_ROW, MAX_RESPONSE_VERTICES};
use poi::Poi;
use profile::FeatureGate;
use resolve::{Orient, Plan, Restrict};
use sample::Piece;
use state::{Expression, Viewport};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrCode {
    Syntax,
    UndefinedVariable,
    UndefinedFunction,
    Cycle,
    Arity,
    Redefinition,
    Unsupported,
    TooComplex,
    DisabledFeature,
}

/// A per-row error with a UTF-16 span and an optional one-keystroke fix.
#[derive(Debug, Clone, PartialEq)]
pub struct EngineError {
    pub code: ErrCode,
    pub span: Span,
    pub message: String,
    pub hint: Option<String>,
    pub variable: Option<String>,
    pub fix: Option<(Span, String)>,
}

impl EngineError {
    pub fn new(code: ErrCode, span: Span, message: &str, hint: Option<&str>) -> Self {
        EngineError { code, span, message: message.into(), hint: hint.map(str::to_string), variable: None, fix: None }
    }
    pub fn syntax(span: Span, message: &str, hint: Option<&str>, fix: Option<(Span, String)>) -> Self {
        EngineError { fix, ..Self::new(ErrCode::Syntax, span, message, hint) }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TextFix {
    pub start: u32,
    pub end: u32,
    pub replacement: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExprError {
    pub code: ErrCode,
    pub start: u32,
    pub end: u32,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variable: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<TextFix>,
}

impl From<&EngineError> for ExprError {
    fn from(e: &EngineError) -> Self {
        ExprError {
            code: e.code,
            start: e.span.start,
            end: e.span.end,
            message: e.message.clone(),
            hint: e.hint.clone(),
            variable: e.variable.clone(),
            fix: e.fix.as_ref().map(|(s, r)| TextFix { start: s.start, end: s.end, replacement: r.clone() }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SliderInfo {
    pub name: String,
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

/// Name -> value map serialised in insertion order (first appearance in the model).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Ordered(pub Vec<(String, f64)>);

impl Serialize for Ordered {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut m = s.serialize_map(Some(self.0.len()))?;
        for (k, v) in &self.0 {
            m.serialize_entry(k, v)?;
        }
        m.end()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RegressionExplain {
    pub method: &'static str,
    pub start: Ordered,
    pub stop_reason: regress::StopReason,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RegressionOut {
    pub params: Ordered,
    pub r2: Option<f64>,
    pub rmse: f64,
    pub residuals: Vec<f64>,
    pub iterations: u32,
    pub converged: bool,
    pub source_table_id: String,
    pub explain: RegressionExplain,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExprResult {
    pub id: String,
    pub kind: &'static str,
    pub latex: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ExprError>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slider: Option<SliderInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strict: Option<bool>,
    pub polylines: Vec<Vec<f64>>,
    pub points: Vec<f64>,
    pub fills: Vec<Vec<f64>>,
    pub pois: Vec<Poi>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub regression: Option<RegressionOut>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EvalOutput {
    pub results: Vec<ExprResult>,
    pub description: String,
    pub elapsed_ms: u64,
    pub truncated: bool,
}

pub struct EvalInput<'a> {
    pub expressions: &'a [Expression],
    pub viewport: Viewport,
    pub width_px: u32,
    pub height_px: u32,
    pub degrees: bool,
    /// Features turned off by a share link's assessment profile (`FeatureGate::OPEN` elsewhere).
    pub gate: FeatureGate,
}

fn finite(v: f64) -> Option<f64> {
    v.is_finite().then_some(v)
}

/// y = f(x) (or x = g(y)) with the row's restriction applied (NaN outside).
fn curve_fn<'a>(p: &'a Program, code: &'a Code, orient: Orient, r: &'a Restrict) -> impl Fn(f64) -> f64 + 'a {
    move |s: f64| {
        let v = match orient {
            Orient::Y => Vars::xy(s, 0.0),
            Orient::X => Vars::xy(0.0, s),
        };
        let d = p.eval(code, &v, 0.0);
        if r.conds.is_empty() {
            return d;
        }
        let v = match orient {
            Orient::Y => Vars::xy(s, d),
            Orient::X => Vars::xy(d, s),
        };
        if r.ok(p, &v) {
            d
        } else {
            f64::NAN
        }
    }
}

/// Sampling range on the independent axis: viewport ∩ constant restriction bounds.
fn indep_range(vp: &Viewport, orient: Orient, r: &Restrict) -> (f64, f64) {
    let (lo, hi, slot) = match orient {
        Orient::Y => (vp.xmin, vp.xmax, eval::Slot::X),
        Orient::X => (vp.ymin, vp.ymax, eval::Slot::Y),
    };
    let (blo, bhi) = r.bounds(slot);
    (lo.max(blo), hi.min(bhi))
}

fn oriented(p: &[(f64, f64)], orient: Orient) -> Vec<(f64, f64)> {
    match orient {
        Orient::Y => p.to_vec(),
        Orient::X => p.iter().map(|&(a, b)| (b, a)).collect(),
    }
}

/// Evaluate a request. `elapsed_ms` is filled in by the caller.
pub fn evaluate(inp: &EvalInput, limits: Limits, deadline: &Deadline) -> EvalOutput {
    let res = resolve::resolve(inp.expressions, inp.degrees);
    let prog = &res.program;
    let fr = Frame::new(inp.viewport, inp.width_px, inp.height_px);
    let vp = inp.viewport;
    let mut budget = MAX_RESPONSE_VERTICES;
    let mut results: Vec<ExprResult> = Vec::with_capacity(res.rows.len());
    let mut truncated = false;
    // (row index, code, restriction) of visible y = f(x) curves, for intersections
    let mut ycurves: Vec<usize> = Vec::new();

    for (i, (e, row)) in inp.expressions.iter().zip(&res.rows).enumerate() {
        let mut out = ExprResult {
            id: e.id.clone(),
            kind: row.plan.kind(),
            latex: row.latex.clone(),
            value: None,
            error: None,
            slider: None,
            strict: None,
            polylines: Vec::new(),
            points: Vec::new(),
            fills: Vec::new(),
            pois: Vec::new(),
            regression: None,
            truncated: false,
        };
        if let Some(message) = inp.gate.blocks(&row.plan) {
            out.kind = "error";
            out.latex = String::new();
            out.error = Some(ExprError {
                code: ErrCode::DisabledFeature,
                start: 0,
                end: lexer::utf16_len(&e.text),
                message: message.into(),
                hint: None,
                variable: None,
                fix: None,
            });
            results.push(out);
            continue;
        }
        let r = &row.restrict;
        let visible = !e.is_hidden();
        let has_geometry = !matches!(row.plan, Plan::Empty | Plan::Error(_) | Plan::Value(_) | Plan::Variable { .. });
        if visible && has_geometry && deadline.expired() {
            out.truncated = true;
        }
        let draw = visible && !out.truncated;
        let mut sink = Sink { frame: fr, budget: &mut budget, truncated: false };
        match &row.plan {
            Plan::Empty => {}
            Plan::Error(err) => out.error = Some(err.into()),
            Plan::Value(v) => out.value = finite(*v),
            Plan::Variable { value, slider } => {
                out.value = finite(*value);
                out.slider = slider.clone().filter(|s| s.value.is_finite());
            }
            Plan::Curve { orient, code, .. } => {
                if draw {
                    let f = curve_fn(prog, code, *orient, r);
                    let (a, b) = indep_range(&vp, *orient, r);
                    let (si, sd) = match orient {
                        Orient::Y => (fr.sx(), fr.sy()),
                        Orient::X => (fr.sy(), fr.sx()),
                    };
                    let s = sample::explicit(&f, a, b, si, sd, limits.samples_per_curve, deadline);
                    out.truncated |= s.truncated;
                    for p in &s.pieces {
                        sink.polyline(&oriented(p, *orient), &mut out.polylines);
                    }
                    if *orient == Orient::Y && !inp.gate.pois {
                        let (pois, t) = poi::curve_pois(&f, &s.pieces, &fr, &row.text, deadline);
                        out.pois = pois;
                        out.truncated |= t;
                        if ycurves.len() < MAX_INTERSECTION_ROWS {
                            ycurves.push(i);
                        }
                    }
                }
            }
            Plan::Parametric { x, y, range } => {
                if draw {
                    let f = |t: f64| {
                        let v = Vars { x: 0.0, y: 0.0, t, theta: 0.0, ext: &[] };
                        let (px, py) = (prog.eval(x, &v, 0.0), prog.eval(y, &v, 0.0));
                        let v = Vars { x: px, y: py, t, theta: 0.0, ext: &[] };
                        if r.conds.is_empty() || r.ok(prog, &v) {
                            (px, py)
                        } else {
                            (f64::NAN, f64::NAN)
                        }
                    };
                    let s = sample::parametric(&f, range.0, range.1, fr.sx(), fr.sy(), fr.w.max(fr.h), limits.samples_per_curve, deadline);
                    out.truncated |= s.truncated;
                    for p in &s.pieces {
                        sink.polyline(p, &mut out.polylines);
                    }
                }
            }
            Plan::Polar { r: rc, range } => {
                if draw {
                    let k = if inp.degrees { std::f64::consts::PI / 180.0 } else { 1.0 };
                    let f = |th: f64| {
                        let v = Vars { x: 0.0, y: 0.0, t: 0.0, theta: th, ext: &[] };
                        let rr = prog.eval(rc, &v, 0.0);
                        let (px, py) = (rr * (th * k).cos(), rr * (th * k).sin());
                        let v = Vars { x: px, y: py, t: 0.0, theta: th, ext: &[] };
                        if r.conds.is_empty() || r.ok(prog, &v) {
                            (px, py)
                        } else {
                            (f64::NAN, f64::NAN)
                        }
                    };
                    let s = sample::parametric(&f, range.0, range.1, fr.sx(), fr.sy(), fr.w.max(fr.h), limits.samples_per_curve, deadline);
                    out.truncated |= s.truncated;
                    for p in &s.pieces {
                        sink.polyline(p, &mut out.polylines);
                    }
                }
            }
            Plan::Implicit { f: fc } | Plan::IneqImplicit { f: fc, .. } => {
                if let Plan::IneqImplicit { op, .. } = &row.plan {
                    out.strict = Some(matches!(op, RelOp::Lt | RelOp::Gt));
                }
                if draw {
                    let f = |x: f64, y: f64| {
                        let v = Vars::xy(x, y);
                        if r.conds.is_empty() || r.ok(prog, &v) {
                            prog.eval(fc, &v, 0.0)
                        } else {
                            f64::NAN
                        }
                    };
                    match implicit::grid(&f, &fr, deadline) {
                        Some(g) => {
                            for p in implicit::contour(&f, &g) {
                                sink.polyline(&p, &mut out.polylines);
                            }
                            if let Plan::IneqImplicit { op, .. } = &row.plan {
                                for ring in implicit::region(&g, *op) {
                                    sink.ring(&ring, &mut out.fills);
                                }
                            }
                        }
                        None => out.truncated = true,
                    }
                }
            }
            Plan::IneqExplicit { orient, code, op } => {
                out.strict = Some(matches!(op, RelOp::Lt | RelOp::Gt));
                if draw {
                    let f = curve_fn(prog, code, *orient, r);
                    let (a, b) = indep_range(&vp, *orient, r);
                    let (si, sd, dmin, dmax) = match orient {
                        Orient::Y => (fr.sx(), fr.sy(), vp.ymin, vp.ymax),
                        Orient::X => (fr.sy(), fr.sx(), vp.xmin, vp.xmax),
                    };
                    let s = sample::explicit(&f, a, b, si, sd, limits.samples_per_curve, deadline);
                    out.truncated |= s.truncated;
                    let edge = if matches!(op, RelOp::Lt | RelOp::Le) { dmin } else { dmax };
                    for p in &s.pieces {
                        sink.polyline(&oriented(p, *orient), &mut out.polylines);
                        let mut ring: Piece = p.iter().map(|&(s, d)| (s, d.clamp(dmin, dmax))).collect();
                        if let (Some(&(s0, _)), Some(&(s1, _))) = (p.first(), p.last()) {
                            ring.push((s1, edge));
                            ring.push((s0, edge));
                        }
                        sink.ring(&oriented(&ring, *orient), &mut out.fills);
                    }
                }
            }
            Plan::Point(x, y) => {
                if draw {
                    sink.point(*x, *y, &mut out.points);
                }
            }
            Plan::Table { columns } => {
                if draw && columns.len() >= 2 {
                    let xs = &columns[0].1;
                    for (_, ys) in &columns[1..] {
                        for (xv, yv) in xs.iter().zip(ys) {
                            if let (Some(x), Some(y)) = (xv, yv) {
                                sink.point(*x, *y, &mut out.points);
                            }
                        }
                    }
                }
            }
            Plan::Regression(reg) => {
                let problem = regress::Problem { prog, lhs: &reg.lhs, rhs: &reg.rhs, data: &reg.data, n_cols: reg.n_cols };
                match problem.fit(&reg.start, &reg.fixed, deadline) {
                    None => {
                        out.kind = "error";
                        out.latex = String::new();
                        let len = lexer::utf16_len(&e.text);
                        out.error = Some((&EngineError::new(
                            ErrCode::Unsupported,
                            Span::new(0, len),
                            "The model can't be evaluated at every table row.",
                            Some("Check for division by zero or logs of negative numbers."),
                        ))
                            .into());
                    }
                    Some(fit) => {
                        if fit.stop == regress::StopReason::Deadline {
                            out.truncated = true;
                        }
                        if let (true, Some(k)) = (draw, reg.curve_col) {
                            let mut base = [0.0f64; 32];
                            let n = reg.n_cols + fit.params.len();
                            base[reg.n_cols..n].copy_from_slice(&fit.params);
                            let f = |x: f64| {
                                let mut ext = base;
                                ext[k] = x;
                                prog.eval(&reg.rhs, &Vars { x: 0.0, y: 0.0, t: 0.0, theta: 0.0, ext: &ext[..n] }, 0.0)
                            };
                            let s = sample::explicit(&f, vp.xmin, vp.xmax, fr.sx(), fr.sy(), limits.samples_per_curve, deadline);
                            out.truncated |= s.truncated;
                            for p in &s.pieces {
                                sink.polyline(p, &mut out.polylines);
                            }
                        }
                        let names = &reg.param_names;
                        let params = Ordered(names.iter().cloned().zip(fit.params.iter().map(|v| round_sig(*v, 12))).collect());
                        let start = Ordered(names.iter().cloned().zip(fit.start.iter().copied()).collect());
                        let restart = if fit.restarted {
                            " The default start (slider values, else 1) did not converge well, so a fixed alternative start was used."
                        } else {
                            ""
                        };
                        let note = format!(
                            "Fitted {} parameter{} to {} table row{} by Levenberg-Marquardt in {} iteration{}; stopped because {}.{restart}",
                            names.len(),
                            if names.len() == 1 { "" } else { "s" },
                            reg.data.len(),
                            if reg.data.len() == 1 { "" } else { "s" },
                            fit.iterations,
                            if fit.iterations == 1 { "" } else { "s" },
                            fit.stop.text(),
                        );
                        out.regression = Some(RegressionOut {
                            params,
                            r2: fit.r2.filter(|v| v.is_finite()).map(|v| round_sig(v, 12)),
                            rmse: if fit.rmse.is_finite() { round_sig(fit.rmse, 12) } else { 0.0 },
                            residuals: fit.residuals.iter().map(|v| round_sig(*v, 12)).collect(),
                            iterations: fit.iterations,
                            converged: fit.stop.converged(),
                            source_table_id: reg.table_id.clone(),
                            explain: RegressionExplain { method: "levenberg_marquardt", start, stop_reason: fit.stop, note },
                        });
                    }
                }
            }
        }
        out.truncated |= sink.truncated;
        truncated |= out.truncated;
        results.push(out);
    }

    // Pairwise intersections among the first visible explicit curves.
    if ycurves.len() >= 2 && !inp.gate.pois {
        let fns: Vec<Box<dyn Fn(f64) -> f64 + '_>> = ycurves
            .iter()
            .map(|&i| match &res.rows[i].plan {
                Plan::Curve { orient, code, .. } => Box::new(curve_fn(prog, code, *orient, &res.rows[i].restrict)) as Box<dyn Fn(f64) -> f64>,
                _ => Box::new(|_x: f64| f64::NAN) as Box<dyn Fn(f64) -> f64>,
            })
            .collect();
        let curves: Vec<poi::Curve> = ycurves
            .iter()
            .zip(&fns)
            .map(|(&i, f)| poi::Curve { row: i, id: &inp.expressions[i].id, text: &res.rows[i].text, f: f.as_ref() })
            .collect();
        let (found, t) = poi::intersections(&curves, &fr, deadline);
        truncated |= t;
        for (row, p) in found {
            let r = &mut results[row];
            if r.pois.len() < MAX_POIS_PER_ROW {
                r.pois.push(p);
            } else {
                r.truncated = true;
                truncated = true;
            }
        }
    }
    let mut total = 0;
    for r in &mut results {
        let room = MAX_POIS_PER_RESPONSE.saturating_sub(total);
        if r.pois.len() > room {
            r.pois.truncate(room);
            r.truncated = true;
            truncated = true;
        }
        total += r.pois.len();
    }
    let description = describe::describe(inp, &res, &results);
    EvalOutput { results, description, elapsed_ms: 0, truncated }
}

#[cfg(test)]
mod tests;
