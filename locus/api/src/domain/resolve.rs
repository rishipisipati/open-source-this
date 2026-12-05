//! Row classification, symbol table, dependency DAG (Tarjan SCC: cycles), topological
//! evaluation of variables and functions, and a per-row `Plan` for the geometry stage.

use std::collections::{BTreeMap, BTreeSet};

use super::ast::{is_reserved, Expr, ExprKind, RelOp, Row, Span, Stmt};
use super::eval::{compile, free_names, Code, Program, Scope, Slot, Vars, USE_T, USE_THETA, USE_X, USE_Y};
use super::latex;
use super::lexer::utf16_len;
use super::limits::MAX_REGRESSION_PARAMS;
use super::parser::parse_row;
use super::state::Expression;
use super::{EngineError, ErrCode, SliderInfo};

/// Compiled restriction conditions plus bounds on the sampling variable.
#[derive(Debug, Clone, Default)]
pub struct Restrict {
    pub conds: Vec<(Vec<Code>, Vec<RelOp>)>,
}

impl Restrict {
    pub fn ok(&self, p: &Program, v: &Vars) -> bool {
        self.conds.iter().all(|(terms, ops)| {
            let vals: Vec<f64> = terms.iter().map(|c| p.eval(c, v, 0.0)).collect();
            // Boundaries are drawn: strict inequalities are treated as non-strict here.
            ops.iter().enumerate().all(|(i, op)| {
                let op = match op {
                    RelOp::Lt => RelOp::Le,
                    RelOp::Gt => RelOp::Ge,
                    o => *o,
                };
                op.holds(vals[i], vals[i + 1])
            })
        })
    }
    /// Constant bounds `lo <= s <= hi` on one slot, from conditions like `0 < x < 2`.
    pub fn bounds(&self, slot: Slot) -> (f64, f64) {
        let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
        for (terms, ops) in &self.conds {
            for (i, op) in ops.iter().enumerate() {
                let (a, b) = (&terms[i], &terms[i + 1]);
                let (op, c) = match (a, b) {
                    (Code::Var(s), Code::Num(c)) if *s == slot => (*op, *c),
                    (Code::Num(c), Code::Var(s)) if *s == slot => (op.flipped(), *c),
                    _ => continue,
                };
                match op {
                    RelOp::Lt | RelOp::Le => hi = hi.min(c),
                    RelOp::Gt | RelOp::Ge => lo = lo.max(c),
                    _ => {}
                }
            }
        }
        (lo, hi)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Orient {
    /// y = f(x)
    Y,
    /// x = g(y)
    X,
}

#[derive(Debug, Clone)]
pub struct Regression {
    pub lhs: Code,
    pub rhs: Code,
    pub data: Vec<Vec<f64>>,
    pub n_cols: usize,
    pub param_names: Vec<String>,
    pub start: Vec<f64>,
    pub fixed: Vec<bool>,
    pub table_id: String,
    /// Ext slot of the single rhs column, when the fit can be drawn as y = model(x).
    pub curve_col: Option<usize>,
}

#[derive(Debug, Clone)]
pub enum Plan {
    Empty,
    Error(EngineError),
    Value(f64),
    Variable { value: f64, slider: Option<SliderInfo> },
    Curve { orient: Orient, code: Code, function: bool },
    Parametric { x: Code, y: Code, range: (f64, f64) },
    Polar { r: Code, range: (f64, f64) },
    Implicit { f: Code },
    IneqExplicit { orient: Orient, code: Code, op: RelOp },
    IneqImplicit { f: Code, op: RelOp },
    Point(f64, f64),
    Table { columns: Vec<(String, Vec<Option<f64>>)> },
    Regression(Box<Regression>),
}

impl Plan {
    pub fn kind(&self) -> &'static str {
        match self {
            Plan::Empty => "empty",
            Plan::Error(_) => "error",
            Plan::Value(_) => "value",
            Plan::Variable { .. } => "variable",
            Plan::Curve { function: true, .. } => "function",
            Plan::Curve { .. } => "explicit",
            Plan::Parametric { .. } => "parametric",
            Plan::Polar { .. } => "polar",
            Plan::Implicit { .. } => "implicit",
            Plan::IneqExplicit { .. } | Plan::IneqImplicit { .. } => "inequality",
            Plan::Point(..) => "point",
            Plan::Table { .. } => "table",
            Plan::Regression(_) => "regression",
        }
    }
}

pub struct ResolvedRow {
    pub plan: Plan,
    pub restrict: Restrict,
    pub latex: String,
    /// Source text of the defining expression (for POI notes and descriptions).
    pub text: String,
    pub parsed: Option<Row>,
}

pub struct Resolved {
    pub program: Program,
    pub rows: Vec<ResolvedRow>,
}

/// Slice a string by UTF-16 offsets.
pub fn slice16(s: &str, span: Span) -> String {
    let mut out = String::new();
    let mut pos = 0u32;
    for c in s.chars() {
        let n = c.len_utf16() as u32;
        if pos >= span.start && pos + n <= span.end {
            out.push(c);
        }
        pos += n;
    }
    out.trim().to_string()
}

fn whole(text: &str) -> Span {
    Span::new(0, utf16_len(text))
}

fn unsupported(text: &str, msg: &str, hint: Option<&str>) -> EngineError {
    EngineError::new(ErrCode::Unsupported, whole(text), msg, hint)
}

enum Def<'a> {
    Var { rhs: &'a Expr },
    Func { param: &'a str, body: &'a Expr },
}

/// Default slider bounds (-10..10, step 0.1) widened to include the value.
fn slider_info(name: &str, value: f64, bounds: Option<&super::state::SliderBounds>) -> SliderInfo {
    match bounds {
        Some(b) => SliderInfo { name: name.into(), value, min: b.min, max: b.max, step: b.step },
        None => {
            let (mut min, mut max) = (-10.0f64, 10.0f64);
            if value.is_finite() {
                min = min.min(value.floor());
                max = max.max(value.ceil());
            }
            SliderInfo { name: name.into(), value, min, max, step: 0.1 }
        }
    }
}

/// Default parameter range for t / θ: [0, 2π] (or [0, 360] in degrees mode).
fn default_range(degrees: bool) -> (f64, f64) {
    (0.0, if degrees { 360.0 } else { std::f64::consts::TAU })
}

/// Tarjan's SCC; emits components dependencies-first.
fn tarjan(n: usize, edges: &[Vec<usize>]) -> Vec<Vec<usize>> {
    struct T<'a> {
        edges: &'a [Vec<usize>],
        index: Vec<Option<usize>>,
        low: Vec<usize>,
        on: Vec<bool>,
        stack: Vec<usize>,
        next: usize,
        out: Vec<Vec<usize>>,
    }
    fn visit(t: &mut T, v: usize) {
        t.index[v] = Some(t.next);
        t.low[v] = t.next;
        t.next += 1;
        t.stack.push(v);
        t.on[v] = true;
        for &w in &t.edges[v] {
            match t.index[w] {
                None => {
                    visit(t, w);
                    t.low[v] = t.low[v].min(t.low[w]);
                }
                Some(iw) if t.on[w] => t.low[v] = t.low[v].min(iw),
                _ => {}
            }
        }
        if Some(t.low[v]) == t.index[v] {
            let mut comp = Vec::new();
            while let Some(w) = t.stack.pop() {
                t.on[w] = false;
                comp.push(w);
                if w == v {
                    break;
                }
            }
            comp.sort_unstable();
            t.out.push(comp);
        }
    }
    let mut t = T { edges, index: vec![None; n], low: vec![0; n], on: vec![false; n], stack: Vec::new(), next: 0, out: Vec::new() };
    for v in 0..n {
        if t.index[v].is_none() {
            visit(&mut t, v);
        }
    }
    t.out
}

pub fn resolve(exprs: &[Expression], degrees: bool) -> Resolved {
    let n = exprs.len();
    // 1. parse
    let parsed: Vec<Result<Option<Row>, EngineError>> = exprs
        .iter()
        .map(|e| {
            if e.table.is_some() || e.text.trim().is_empty() {
                Ok(None)
            } else {
                parse_row(&e.text).map(Some)
            }
        })
        .collect();

    // 2. definitions
    let mut defs: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut columns: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut row_def: Vec<Option<(String, Def)>> = (0..n).map(|_| None).collect();
    for (i, p) in parsed.iter().enumerate() {
        if let Some(t) = &exprs[i].table {
            for (ci, c) in t.columns.iter().enumerate() {
                columns.entry(c.name.clone()).or_insert((i, ci));
                defs.entry(c.name.clone()).or_default().push(i);
            }
        }
        let Ok(Some(row)) = p else { continue };
        match &row.stmt {
            Some(Stmt::Relation { lhs, op: RelOp::Eq, rhs }) => {
                if let Some(name) = lhs.ident().filter(|n| !is_reserved(n)) {
                    defs.entry(name.to_string()).or_default().push(i);
                    row_def[i] = Some((name.to_string(), Def::Var { rhs }));
                }
            }
            Some(Stmt::FuncDef { name, param, body, .. }) => {
                defs.entry(name.clone()).or_default().push(i);
                row_def[i] = Some((name.clone(), Def::Func { param, body }));
            }
            _ => {}
        }
    }
    let mut failed: BTreeSet<String> = BTreeSet::new();
    let mut row_err: Vec<Option<EngineError>> = vec![None; n];
    for (name, rows) in &defs {
        if rows.len() > 1 {
            failed.insert(name.clone());
            for &r in rows {
                if exprs[r].table.is_none() {
                    row_err[r] = Some(EngineError::new(
                        ErrCode::Redefinition,
                        whole(&exprs[r].text),
                        &format!("\"{name}\" is defined more than once."),
                        Some("Rename one of the definitions."),
                    ));
                }
            }
        }
    }

    // 3. dependency graph over valid definitions
    let def_rows: Vec<usize> = (0..n).filter(|&i| row_def[i].is_some() && row_err[i].is_none()).collect();
    let node_of: BTreeMap<&str, usize> =
        def_rows.iter().enumerate().filter_map(|(k, &r)| row_def[r].as_ref().map(|(nm, _)| (nm.as_str(), k))).collect();
    let mut func_idx: BTreeMap<String, (usize, usize, usize)> = BTreeMap::new();
    for &r in &def_rows {
        if let Some((name, Def::Func { .. })) = &row_def[r] {
            let idx = func_idx.len();
            func_idx.insert(name.clone(), (idx, 0, 1));
        }
    }
    let edges: Vec<Vec<usize>> = def_rows
        .iter()
        .map(|&r| {
            let mut names = BTreeSet::new();
            match &row_def[r] {
                Some((_, Def::Var { rhs })) => free_names(rhs, None, &mut names),
                Some((_, Def::Func { param, body })) => free_names(body, Some(param), &mut names),
                None => {}
            }
            names.iter().filter_map(|nm| node_of.get(nm.as_str()).copied()).collect()
        })
        .collect();

    // 4. evaluate definitions dependencies-first
    let column_names: BTreeSet<String> = columns.keys().cloned().collect();
    let mut values: BTreeMap<String, f64> = BTreeMap::new();
    let mut sliders: BTreeSet<String> = BTreeSet::new();
    let mut program = Program { funcs: vec![Code::Num(f64::NAN); func_idx.len()], degrees };
    for comp in tarjan(def_rows.len(), &edges) {
        let cyclic = comp.len() > 1 || edges[comp[0]].contains(&comp[0]);
        if cyclic {
            let names: Vec<String> = comp.iter().filter_map(|&k| row_def[def_rows[k]].as_ref().map(|d| d.0.clone())).collect();
            for &k in &comp {
                let r = def_rows[k];
                if let Some((nm, _)) = &row_def[r] {
                    failed.insert(nm.clone());
                }
                row_err[r] = Some(EngineError::new(
                    ErrCode::Cycle,
                    whole(&exprs[r].text),
                    &if names.len() == 1 {
                        format!("\"{}\" is defined in terms of itself.", names[0])
                    } else {
                        format!("{} depend on each other.", names.join(", "))
                    },
                    Some("Break the cycle by giving one of them a number."),
                ));
            }
            continue;
        }
        let r = def_rows[comp[0]];
        let Some((name, def)) = &row_def[r] else { continue };
        let scope = Scope {
            values: &values,
            funcs: &func_idx,
            columns: &column_names,
            failed: &failed,
            param: None,
            ext: &[],
            degrees,
        };
        match def {
            Def::Var { rhs } => match compile(rhs, &scope) {
                Ok(c) if c.uses != 0 => {
                    row_err[r] = Some(unsupported(
                        &exprs[r].text,
                        &format!("\"{name}\" can't depend on x, y, t or θ."),
                        Some(&format!("Define a function instead, like {name}(x) = ….")),
                    ));
                    failed.insert(name.clone());
                }
                Ok(c) => {
                    let v = program.eval(&c.code, &Vars::xy(0.0, 0.0), 0.0);
                    values.insert(name.clone(), v);
                    if rhs.literal().is_some() {
                        sliders.insert(name.clone());
                    }
                }
                Err(e) => {
                    row_err[r] = Some(e);
                    failed.insert(name.clone());
                }
            },
            Def::Func { param, body } => {
                let scope = Scope { param: Some(param), ..scope };
                match compile(body, &scope) {
                    Ok(c) if c.uses != 0 => {
                        row_err[r] = Some(unsupported(
                            &exprs[r].text,
                            &format!("{name}({param}) can only use its argument {param}."),
                            None,
                        ));
                        failed.insert(name.clone());
                    }
                    Ok(c) => {
                        if let Some(entry) = func_idx.get_mut(name) {
                            entry.1 = c.depth;
                            entry.2 = c.cost;
                            program.funcs[entry.0] = c.code;
                        }
                    }
                    Err(e) => {
                        row_err[r] = Some(e);
                        failed.insert(name.clone());
                    }
                }
            }
        }
    }

    // 5. plans
    let scope = Scope {
        values: &values,
        funcs: &func_idx,
        columns: &column_names,
        failed: &failed,
        param: None,
        ext: &[],
        degrees,
    };
    let mut rows = Vec::with_capacity(n);
    for (i, p) in parsed.into_iter().enumerate() {
        let e = &exprs[i];
        if let Some(t) = &e.table {
            rows.push(ResolvedRow {
                plan: Plan::Table { columns: t.columns.iter().map(|c| (c.name.clone(), c.values.clone())).collect() },
                restrict: Restrict::default(),
                latex: String::new(),
                text: String::new(),
                parsed: None,
            });
            continue;
        }
        let row = match p {
            Err(err) => {
                rows.push(ResolvedRow { plan: Plan::Error(err), restrict: Restrict::default(), latex: String::new(), text: String::new(), parsed: None });
                continue;
            }
            Ok(None) => {
                rows.push(ResolvedRow { plan: Plan::Empty, restrict: Restrict::default(), latex: String::new(), text: String::new(), parsed: None });
                continue;
            }
            Ok(Some(r)) => r,
        };
        let tex = latex::row(&row);
        let (plan, text) = match row_err[i].take() {
            Some(err) => (Plan::Error(err), String::new()),
            None => plan_row(&row, e, &scope, &program, &sliders, &columns, exprs),
        };
        let mut restrict = Restrict::default();
        let mut plan = plan;
        if !matches!(plan, Plan::Error(_)) {
            for c in &row.restrictions {
                let mut terms = Vec::new();
                for t in &c.terms {
                    match compile(t, &scope) {
                        Ok(ct) => terms.push(ct.code),
                        Err(err) => {
                            plan = Plan::Error(err);
                            break;
                        }
                    }
                }
                if matches!(plan, Plan::Error(_)) {
                    break;
                }
                restrict.conds.push((terms, c.ops.clone()));
            }
        }
        // t / θ ranges from restrictions
        match &mut plan {
            Plan::Parametric { range, .. } => {
                let (lo, hi) = restrict.bounds(Slot::T);
                apply_bounds(range, lo, hi);
            }
            Plan::Polar { range, .. } => {
                let (lo, hi) = restrict.bounds(Slot::Theta);
                apply_bounds(range, lo, hi);
            }
            _ => {}
        }
        let latex = if matches!(plan, Plan::Error(_)) { String::new() } else { tex };
        rows.push(ResolvedRow { plan, restrict, latex, text, parsed: Some(row) });
    }
    Resolved { program, rows }
}

fn apply_bounds(range: &mut (f64, f64), lo: f64, hi: f64) {
    if lo.is_finite() {
        range.0 = lo;
    }
    if hi.is_finite() {
        range.1 = hi;
    }
    // keep the sampled range finite and bounded
    let span = (range.1 - range.0).abs();
    if !(span.is_finite()) || span > 1e6 {
        range.1 = range.0 + 1e6;
    }
}

fn ordered_names(e: &Expr, out: &mut Vec<String>) {
    e.walk(&mut |n| {
        if let ExprKind::Ident(name) | ExprKind::Apply(name, _, _) = &n.kind {
            if !out.contains(name) {
                out.push(name.clone());
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn plan_row(
    row: &Row,
    e: &Expression,
    scope: &Scope,
    program: &Program,
    sliders: &BTreeSet<String>,
    columns: &BTreeMap<String, (usize, usize)>,
    exprs: &[Expression],
) -> (Plan, String) {
    let text = &e.text;
    let src = |x: &Expr| slice16(text, x.span);
    let comp = |x: &Expr| compile(x, scope);
    let fail = |err: EngineError| (Plan::Error(err), String::new());
    let Some(stmt) = &row.stmt else {
        return fail(EngineError::syntax(whole(text), "A restriction needs something to restrict.", Some("Write an equation before the {…}."), None));
    };
    match stmt {
        Stmt::FuncDef { name, body, .. } => match scope.funcs.get(name) {
            Some((idx, _, _)) => (
                Plan::Curve { orient: Orient::Y, code: Code::User(*idx, Box::new(Code::Var(Slot::X))), function: true },
                src(body),
            ),
            None => fail(unsupported(text, "This function could not be defined.", None)),
        },
        Stmt::Expr(ex) => {
            if let ExprKind::Pair(a, b) = &ex.kind {
                let (ca, cb) = match (comp(a), comp(b)) {
                    (Ok(ca), Ok(cb)) => (ca, cb),
                    (Err(err), _) | (_, Err(err)) => return fail(err),
                };
                return match ca.uses | cb.uses {
                    0 => {
                        let v = Vars::xy(0.0, 0.0);
                        (Plan::Point(program.eval(&ca.code, &v, 0.0), program.eval(&cb.code, &v, 0.0)), src(ex))
                    }
                    USE_T => (Plan::Parametric { x: ca.code, y: cb.code, range: default_range(program.degrees) }, src(ex)),
                    _ => fail(unsupported(text, "Points and parametric curves can only use t.", Some("Try (cos t, sin t)."))),
                };
            }
            match comp(ex) {
                Err(err) => fail(err),
                Ok(c) if c.uses == 0 => (Plan::Value(program.eval(&c.code, &Vars::xy(0.0, 0.0), 0.0)), src(ex)),
                Ok(c) if c.uses == USE_X => (Plan::Curve { orient: Orient::Y, code: c.code, function: false }, src(ex)),
                Ok(c) if c.uses & USE_Y != 0 => {
                    fail(unsupported(text, "An expression in y needs an equation.", Some("Add \"= 0\", or write x = … for a curve in y.")))
                }
                Ok(_) => fail(unsupported(
                    text,
                    "t and θ are only for parametric and polar curves.",
                    Some("Write (cos t, sin t) or r = 1 + cos θ."),
                )),
            }
        }
        Stmt::Relation { lhs, op: RelOp::Tilde, rhs } => regression(lhs, rhs, text, scope, sliders, columns, exprs),
        Stmt::Relation { lhs, op, rhs } => {
            if let Some(name) = lhs.ident().filter(|n| !is_reserved(n)) {
                if *op == RelOp::Eq {
                    let value = scope.values.get(name).copied().unwrap_or(f64::NAN);
                    let slider = sliders.contains(name).then(|| slider_info(name, value, e.slider.as_ref()));
                    return (Plan::Variable { value, slider }, src(rhs));
                }
            }
            if lhs.ident() == Some("r") || rhs.ident() == Some("r") {
                let other = if lhs.ident() == Some("r") { rhs } else { lhs };
                if *op != RelOp::Eq {
                    return fail(unsupported(text, "Polar inequalities are not supported yet.", Some("Use r = … for a polar curve.")));
                }
                return match comp(other) {
                    Err(err) => fail(err),
                    Ok(c) if c.uses & !USE_THETA == 0 => (Plan::Polar { r: c.code, range: default_range(program.degrees) }, src(other)),
                    Ok(_) => fail(unsupported(text, "A polar curve r = … can only use θ.", Some("Try r = 1 + cos θ."))),
                };
            }
            let (cl, cr) = match (comp(lhs), comp(rhs)) {
                (Ok(a), Ok(b)) => (a, b),
                (Err(err), _) | (_, Err(err)) => return fail(err),
            };
            let all = cl.uses | cr.uses;
            if all & (USE_T | USE_THETA) != 0 {
                return fail(unsupported(text, "t and θ are only for parametric and polar curves.", Some("Use x and y in equations.")));
            }
            if all == 0 {
                return fail(unsupported(text, "This equation has no x or y.", Some("Use x or y, or define a variable like a = 2.")));
            }
            // y = f(x), f(x) = y, x = g(y), g(y) = x
            let explicit = [
                (lhs.ident() == Some("y") && cr.uses & !USE_X == 0, Orient::Y, &cr, *op, rhs),
                (rhs.ident() == Some("y") && cl.uses & !USE_X == 0, Orient::Y, &cl, op.flipped(), lhs),
                (lhs.ident() == Some("x") && cr.uses & !USE_Y == 0, Orient::X, &cr, *op, rhs),
                (rhs.ident() == Some("x") && cl.uses & !USE_Y == 0, Orient::X, &cl, op.flipped(), lhs),
            ];
            if let Some((_, orient, c, o, side)) = explicit.into_iter().find(|t| t.0) {
                let code = c.code.clone();
                return if o == RelOp::Eq {
                    (Plan::Curve { orient, code, function: false }, src(side))
                } else {
                    (Plan::IneqExplicit { orient, code, op: o }, src(side))
                };
            }
            let f = Code::Bin(super::ast::BinOp::Sub, Box::new(cl.code), Box::new(cr.code));
            let t = format!("({}) - ({})", src(lhs), src(rhs));
            if *op == RelOp::Eq {
                (Plan::Implicit { f }, t)
            } else {
                (Plan::IneqImplicit { f, op: *op }, t)
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn regression(
    lhs: &Expr,
    rhs: &Expr,
    text: &str,
    scope: &Scope,
    sliders: &BTreeSet<String>,
    columns: &BTreeMap<String, (usize, usize)>,
    exprs: &[Expression],
) -> (Plan, String) {
    let fail = |err: EngineError| (Plan::Error(err), String::new());
    let mut names = Vec::new();
    ordered_names(lhs, &mut names);
    ordered_names(rhs, &mut names);
    if let Some(r) = names.iter().find(|n| is_reserved(n)) {
        return fail(unsupported(
            text,
            &format!("A regression fits table columns, so it can't use {r}."),
            Some("Use column names like y1 ~ m x1 + b."),
        ));
    }
    let cols: Vec<String> = names.iter().filter(|n| columns.contains_key(*n)).cloned().collect();
    if cols.is_empty() {
        return fail(unsupported(text, "A regression needs table columns.", Some("Add a table with columns x1 and y1, then write y1 ~ m x1 + b.")));
    }
    let table_row = columns[&cols[0]].0;
    if cols.iter().any(|c| columns[c].0 != table_row) {
        return fail(unsupported(text, "All columns in a regression must come from the same table.", None));
    }
    let mut params = Vec::new();
    let mut start = Vec::new();
    let mut fixed = Vec::new();
    for n in names.iter().filter(|n| !columns.contains_key(*n)) {
        if scope.funcs.contains_key(n) {
            continue;
        }
        if scope.failed.contains(n) {
            return fail(EngineError::new(
                ErrCode::UndefinedVariable,
                whole(text),
                &format!("\"{n}\" has an error, so this regression can't run."),
                None,
            ));
        }
        match scope.values.get(n) {
            Some(v) if sliders.contains(n) => {
                params.push(n.clone());
                start.push(if v.is_finite() { *v } else { 1.0 });
                fixed.push(true);
            }
            Some(_) => {}
            None => {
                params.push(n.clone());
                start.push(1.0);
                fixed.push(false);
            }
        }
    }
    if params.len() > MAX_REGRESSION_PARAMS {
        return fail(EngineError::new(
            ErrCode::TooComplex,
            whole(text),
            &format!("A regression can fit at most {MAX_REGRESSION_PARAMS} parameters."),
            None,
        ));
    }
    let mut ext = cols.clone();
    ext.extend(params.iter().cloned());
    let rscope = Scope { ext: &ext, ..*scope };
    let (cl, cr) = match (compile(lhs, &rscope), compile(rhs, &rscope)) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(err), _) | (_, Err(err)) => return fail(err),
    };
    let Some(table) = exprs.get(table_row).and_then(|e| e.table.as_ref()) else {
        return fail(unsupported(text, "The table for this regression is missing.", None));
    };
    let col_values: Vec<&Vec<Option<f64>>> = cols
        .iter()
        .filter_map(|c| table.columns.iter().find(|tc| &tc.name == c).map(|tc| &tc.values))
        .collect();
    let rows_n = col_values.iter().map(|v| v.len()).max().unwrap_or(0);
    let mut data = Vec::new();
    for r in 0..rows_n {
        let vals: Option<Vec<f64>> = col_values.iter().map(|v| v.get(r).copied().flatten()).collect();
        if let Some(v) = vals {
            data.push(v);
        }
    }
    if data.is_empty() {
        return fail(unsupported(text, "The table has no complete rows to fit.", Some("Fill in both columns of at least one row.")));
    }
    let mut rhs_names = Vec::new();
    ordered_names(rhs, &mut rhs_names);
    let rhs_cols: Vec<usize> = cols.iter().enumerate().filter(|(_, c)| rhs_names.contains(c)).map(|(k, _)| k).collect();
    let curve_col = match (lhs.ident(), rhs_cols.as_slice()) {
        (Some(l), [k]) if columns.contains_key(l) && cols[*k] != l => Some(*k),
        _ => None,
    };
    (
        Plan::Regression(Box::new(Regression {
            lhs: cl.code,
            rhs: cr.code,
            data,
            n_cols: cols.len(),
            param_names: params,
            start,
            fixed,
            table_id: exprs[table_row].id.clone(),
            curve_col,
        })),
        slice16(text, rhs.span),
    )
}
