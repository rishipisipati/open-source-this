//! Plain-language graph description for screen readers. Recognises lines, parabolas, circles,
//! ellipses and sine-like curves by cheap numeric probing; everything else gets a generic sentence.

use super::eval::{Code, Program, Vars};
use super::geom::{quant, round_sig};
use super::poi::PoiKind;
use super::resolve::{Orient, Plan, Resolved};
use super::{EvalInput, ExprResult};

const MAX_LEN: usize = 2000;

pub fn num(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return "0".into();
    }
    let r = if v.abs() >= 1e5 || v.abs() < 1e-3 {
        return format!("{v:.2e}");
    } else if v.abs() >= 1.0 {
        quant(v, 2)
    } else {
        round_sig(v, 2)
    };
    if r == 0.0 {
        "0".into()
    } else {
        format!("{r}")
    }
}

fn list(xs: &[String]) -> String {
    match xs.len() {
        0 => String::new(),
        1 => xs[0].clone(),
        n => format!("{} and {}", xs[..n - 1].join(", "), xs[n - 1]),
    }
}

/// Fit a x^2 + b x + c through probes; None when f is not a quadratic.
fn quadratic(f: &dyn Fn(f64) -> f64) -> Option<(f64, f64, f64)> {
    let (fm, f0, f1) = (f(-1.0), f(0.0), f(1.0));
    let a = (f1 + fm - 2.0 * f0) / 2.0;
    let b = (f1 - fm) / 2.0;
    let c = f0;
    if ![a, b, c].iter().all(|v| v.is_finite()) {
        return None;
    }
    for x in [2.0, -2.5, 3.5, 0.37] {
        let y = f(x);
        if !y.is_finite() || (a * x * x + b * x + c - y).abs() > 1e-9 * (1.0 + y.abs()) {
            return None;
        }
    }
    let scale = 1.0 + b.abs() + c.abs();
    let snap = |v: f64| if v.abs() < 1e-12 * scale { 0.0 } else { v };
    Some((snap(a), snap(b), snap(c)))
}

fn term(coef: f64, var: &str, first: bool) -> String {
    if coef == 0.0 {
        return String::new();
    }
    let sign = if coef < 0.0 {
        if first {
            "-"
        } else {
            " - "
        }
    } else if first {
        ""
    } else {
        " + "
    };
    let mag = coef.abs();
    let m = if mag == 1.0 && !var.is_empty() { String::new() } else { num(mag) };
    format!("{sign}{m}{var}")
}

fn poly(a: f64, b: f64, c: f64) -> String {
    let mut s = String::new();
    for (coef, var) in [(a, "x^2"), (b, "x"), (c, "")] {
        let t = term(coef, var, s.is_empty());
        s.push_str(&t);
    }
    if s.is_empty() {
        "0".into()
    } else {
        s
    }
}

/// A x^2 + C y^2 + D x + E y + F (no xy term) -> circle / ellipse sentence.
fn conic(p: &Program, f: &Code) -> Option<String> {
    let g = |x: f64, y: f64| p.eval(f, &Vars::xy(x, y), 0.0);
    let f0 = g(0.0, 0.0);
    let a = (g(1.0, 0.0) + g(-1.0, 0.0) - 2.0 * f0) / 2.0;
    let d = (g(1.0, 0.0) - g(-1.0, 0.0)) / 2.0;
    let c = (g(0.0, 1.0) + g(0.0, -1.0) - 2.0 * f0) / 2.0;
    let e = (g(0.0, 1.0) - g(0.0, -1.0)) / 2.0;
    let b = g(1.0, 1.0) - f0 - a - c - d - e;
    if ![a, c, d, e, b, f0].iter().all(|v| v.is_finite()) || b.abs() > 1e-9 * (1.0 + a.abs()) || a == 0.0 || a * c <= 0.0 {
        return None;
    }
    for (x, y) in [(2.0, -1.0), (-1.5, 2.5), (3.0, 0.5)] {
        let v = g(x, y);
        let pred = a * x * x + c * y * y + d * x + e * y + f0;
        if !v.is_finite() || (v - pred).abs() > 1e-9 * (1.0 + v.abs()) {
            return None;
        }
    }
    let (h, k) = (-d / (2.0 * a), -e / (2.0 * c));
    let rhs = -(f0 - d * d / (4.0 * a) - e * e / (4.0 * c));
    let (rx2, ry2) = (rhs / a, rhs / c);
    if rx2 <= 0.0 || ry2 <= 0.0 {
        return None;
    }
    if ((a - c) / a).abs() < 1e-9 {
        Some(format!("Circle centred at ({}, {}) with radius {}", num(h), num(k), num(rx2.sqrt())))
    } else {
        Some(format!(
            "Ellipse centred at ({}, {}) with semi-axes {} and {}",
            num(h),
            num(k),
            num(rx2.sqrt()),
            num(ry2.sqrt())
        ))
    }
}

fn pois_text(r: &ExprResult, rowno: &dyn Fn(&str) -> Option<usize>) -> String {
    let mut parts = Vec::new();
    let roots: Vec<String> = r.pois.iter().filter(|p| p.kind == PoiKind::Root).take(4).map(|p| num(p.x)).collect();
    if !roots.is_empty() {
        parts.push(format!("{} at x ≈ {}", if roots.len() == 1 { "root" } else { "roots" }, list(&roots)));
    }
    let cross: Vec<String> = r
        .pois
        .iter()
        .filter(|p| p.kind == PoiKind::Intersection)
        .take(4)
        .map(|p| {
            let with = p.with_id.as_deref().and_then(rowno).map_or(String::new(), |n| format!(" row {n}"));
            format!("meets{with} at ({}, {})", num(p.x), num(p.y))
        })
        .collect();
    parts.extend(cross);
    if parts.is_empty() {
        String::new()
    } else {
        format!("; {}", parts.join("; "))
    }
}

pub fn describe(inp: &EvalInput, res: &Resolved, results: &[ExprResult]) -> String {
    let p = &res.program;
    let rowno = |id: &str| inp.expressions.iter().position(|e| e.id == id).map(|i| i + 1);
    let mut sentences: Vec<String> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    // Points of interest turned off (assessment profile): no roots, extrema, intercepts or intersections.
    let no_pois = inp.gate.pois;
    for (i, ((e, row), r)) in inp.expressions.iter().zip(&res.rows).zip(results).enumerate() {
        if r.error.is_some() {
            errors.push((i + 1).to_string());
            continue;
        }
        let text = e.text.trim();
        let s = match &row.plan {
            Plan::Empty | Plan::Error(_) => continue,
            _ if e.is_hidden() => continue,
            Plan::Value(v) => format!("{text} equals {}", num(*v)),
            Plan::Variable { value, slider } => {
                let name = text.split('=').next().unwrap_or("").trim();
                if slider.is_some() {
                    format!("Slider {name} = {}", num(*value))
                } else {
                    format!("{name} = {}", num(*value))
                }
            }
            Plan::Curve { orient: Orient::Y, code, function } => {
                let f = |x: f64| p.eval(code, &Vars::xy(x, 0.0), 0.0);
                let restricted = if row.restrict.conds.is_empty() { "" } else { " (restricted)" };
                let what = match (quadratic(&f), *function) {
                    (Some((0.0, 0.0, c)), false) => format!("Horizontal line y = {}", num(c)),
                    (Some((0.0, b, c)), false) if no_pois => format!("Line y = {} with slope {}", poly(0.0, b, c), num(b)),
                    (Some((0.0, b, c)), false) => {
                        format!("Line y = {} with slope {} and y-intercept {}", poly(0.0, b, c), num(b), num(c))
                    }
                    (Some((a, b, c)), false) if no_pois => {
                        format!("Parabola y = {} opening {}", poly(a, b, c), if a > 0.0 { "up" } else { "down" })
                    }
                    (Some((a, b, c)), false) => {
                        let (h, k) = (-b / (2.0 * a), c - b * b / (4.0 * a));
                        format!(
                            "Parabola y = {} opening {}; vertex ({}, {})",
                            poly(a, b, c),
                            if a > 0.0 { "up" } else { "down" },
                            num(h),
                            num(k)
                        )
                    }
                    (_, true) => format!("Function {text}"),
                    (None, false) if row.text.contains("sin") || row.text.contains("cos") => {
                        let ys = r.polylines.iter().flat_map(|l| l.iter().skip(1).step_by(2).copied());
                        let (lo, hi) = ys.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), y| (lo.min(y), hi.max(y)));
                        if lo.is_finite() && !no_pois {
                            format!("Wave y = {}; between y ≈ {} and {} in view", row.text, num(lo), num(hi))
                        } else {
                            format!("Wave y = {}", row.text)
                        }
                    }
                    (None, false) => format!("Curve y = {}", row.text),
                };
                format!("{what}{restricted}{}", pois_text(r, &rowno))
            }
            Plan::Curve { orient: Orient::X, .. } => format!("Curve x = {}", row.text),
            Plan::Parametric { range, .. } => {
                format!("Parametric curve {} for t from {} to {}", row.text, num(range.0), num(range.1))
            }
            Plan::Polar { range, .. } => format!("Polar curve r = {} for θ from {} to {}", row.text, num(range.0), num(range.1)),
            Plan::Implicit { f } => conic(p, f).unwrap_or_else(|| format!("Implicit curve {text}")),
            Plan::IneqExplicit { .. } | Plan::IneqImplicit { .. } => format!(
                "Shaded region {text}{}",
                if r.strict == Some(true) { " (boundary dashed, not included)" } else { " (boundary included)" }
            ),
            Plan::Point(x, y) => format!("Point ({}, {})", num(*x), num(*y)),
            Plan::Table { columns } => {
                let rows = columns.iter().map(|c| c.1.len()).max().unwrap_or(0);
                let names: Vec<String> = columns.iter().map(|c| c.0.clone()).collect();
                format!("Table of {rows} rows with columns {}", list(&names))
            }
            Plan::Regression(_) => match &r.regression {
                Some(reg) => {
                    let ps: Vec<String> = reg.params.0.iter().map(|(k, v)| format!("{k} ≈ {}", num(*v))).collect();
                    let r2 = reg.r2.map_or("R² undefined".to_string(), |v| format!("R² = {}", round_sig(v, 4)));
                    format!("Regression {text}: {}{}{r2}", ps.join(", "), if ps.is_empty() { "" } else { ", " })
                }
                None => format!("Regression {text}"),
            },
        };
        sentences.push(s);
    }
    let mut out = sentences.iter().map(|s| format!("{s}.")).collect::<Vec<_>>().join(" ");
    if !errors.is_empty() {
        let e = if errors.len() == 1 {
            format!("Row {} has an error.", errors[0])
        } else {
            format!("Rows {} have errors.", list(&errors))
        };
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&e);
    }
    if out.is_empty() {
        out = "Empty graph.".into();
    }
    if out.chars().count() > MAX_LEN {
        out = out.chars().take(MAX_LEN - 1).collect::<String>() + "…";
    }
    out
}
