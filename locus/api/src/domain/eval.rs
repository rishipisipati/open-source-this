//! Compile the AST into a small f64 expression tree (constants folded, variables substituted)
//! and interpret it. User functions take one argument; call depth is bounded statically.

use std::collections::{BTreeMap, BTreeSet};

use super::ast::{is_reserved, BinOp, Constant, Expr, ExprKind, Func};
use super::limits::{MAX_CALL_DEPTH, MAX_EVAL_COST};
use super::{EngineError, ErrCode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    X,
    Y,
    T,
    Theta,
}

pub const USE_X: u8 = 1;
pub const USE_Y: u8 = 2;
pub const USE_T: u8 = 4;
pub const USE_THETA: u8 = 8;

#[derive(Debug, Clone, PartialEq)]
pub enum Code {
    Num(f64),
    Var(Slot),
    Param,
    /// Index into `Vars::ext` (regression parameters and table columns).
    Ext(usize),
    Neg(Box<Code>),
    Bin(BinOp, Box<Code>, Box<Code>),
    F1(Func, Box<Code>),
    FN(Func, Vec<Code>),
    User(usize, Box<Code>),
}

#[derive(Debug, Clone, Copy)]
pub struct Vars<'a> {
    pub x: f64,
    pub y: f64,
    pub t: f64,
    pub theta: f64,
    pub ext: &'a [f64],
}

impl Vars<'_> {
    pub fn xy(x: f64, y: f64) -> Vars<'static> {
        Vars { x, y, t: 0.0, theta: 0.0, ext: &[] }
    }
}

/// Compiled user functions plus evaluation settings.
#[derive(Debug, Clone, Default)]
pub struct Program {
    pub funcs: Vec<Code>,
    pub degrees: bool,
}

const DEG: f64 = std::f64::consts::PI / 180.0;

impl Program {
    pub fn eval(&self, c: &Code, v: &Vars, param: f64) -> f64 {
        match c {
            Code::Num(n) => *n,
            Code::Var(Slot::X) => v.x,
            Code::Var(Slot::Y) => v.y,
            Code::Var(Slot::T) => v.t,
            Code::Var(Slot::Theta) => v.theta,
            Code::Param => param,
            Code::Ext(i) => v.ext.get(*i).copied().unwrap_or(f64::NAN),
            Code::Neg(a) => -self.eval(a, v, param),
            Code::Bin(op, a, b) => bin(*op, self.eval(a, v, param), self.eval(b, v, param)),
            Code::F1(f, a) => self.f1(*f, self.eval(a, v, param)),
            Code::FN(f, args) => {
                let mut vals = [0.0f64; 16];
                let n = args.len().min(16);
                for (slot, a) in vals.iter_mut().zip(args.iter()) {
                    *slot = self.eval(a, v, param);
                }
                fnn(*f, &vals[..n])
            }
            Code::User(i, a) => {
                let arg = self.eval(a, v, param);
                match self.funcs.get(*i) {
                    Some(body) => self.eval(body, v, arg),
                    None => f64::NAN,
                }
            }
        }
    }

    pub fn f1(&self, f: Func, a: f64) -> f64 {
        let r = if self.degrees && f.is_trig() { a * DEG } else { a };
        let out = match f {
            Func::Sin => r.sin(),
            Func::Cos => r.cos(),
            Func::Tan => r.tan(),
            Func::Sec => 1.0 / r.cos(),
            Func::Csc => 1.0 / r.sin(),
            Func::Cot => 1.0 / r.tan(),
            Func::Asin => a.asin(),
            Func::Acos => a.acos(),
            Func::Atan => a.atan(),
            Func::Sinh => a.sinh(),
            Func::Cosh => a.cosh(),
            Func::Tanh => a.tanh(),
            Func::Sqrt => a.sqrt(),
            Func::Abs => a.abs(),
            Func::Ln => a.ln(),
            Func::Log => a.log10(),
            Func::Exp => a.exp(),
            Func::Floor => a.floor(),
            Func::Ceil => a.ceil(),
            Func::Round => a.round(),
            Func::Sign => {
                if a > 0.0 {
                    1.0
                } else if a < 0.0 {
                    -1.0
                } else {
                    a * 0.0
                }
            }
            Func::Min | Func::Max | Func::Mod => fnn(f, &[a]),
        };
        if self.degrees && f.is_inverse_trig() {
            out / DEG
        } else {
            out
        }
    }
}

fn fnn(f: Func, vals: &[f64]) -> f64 {
    if vals.iter().any(|v| v.is_nan()) {
        return f64::NAN;
    }
    match f {
        Func::Min => vals.iter().copied().fold(f64::INFINITY, f64::min),
        Func::Max => vals.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        Func::Mod => match vals {
            [a, b] if *b != 0.0 => a - b * (a / b).floor(),
            _ => f64::NAN,
        },
        _ => f64::NAN,
    }
}

/// Real power with odd-root support: (-8)^(1/3) = -2.
pub fn pow(a: f64, b: f64) -> f64 {
    if a >= 0.0 || b.fract() == 0.0 || !b.is_finite() || !a.is_finite() {
        return a.powf(b);
    }
    // b ~ p/q with small odd q
    for q in (1..=99u32).step_by(2) {
        let p = b * f64::from(q);
        if (p - p.round()).abs() < 1e-9 {
            let mag = (-a).powf(b);
            let p = p.round() as i64;
            return if p % 2 == 0 { mag } else { -mag };
        }
    }
    f64::NAN
}

fn bin(op: BinOp, a: f64, b: f64) -> f64 {
    match op {
        BinOp::Add => a + b,
        BinOp::Sub => a - b,
        BinOp::Mul => a * b,
        BinOp::Div => a / b,
        BinOp::Pow => pow(a, b),
    }
}

/// Names visible while compiling.
pub struct Scope<'a> {
    /// Resolved constant variables.
    pub values: &'a BTreeMap<String, f64>,
    /// User functions: name -> (index, static call depth, operations per call).
    pub funcs: &'a BTreeMap<String, (usize, usize, usize)>,
    pub columns: &'a BTreeSet<String>,
    /// Defined names that failed (cycle, redefinition, error).
    pub failed: &'a BTreeSet<String>,
    /// Inside a function body: its parameter name.
    pub param: Option<&'a str>,
    /// Names bound to `Vars::ext` slots (regression columns and parameters).
    pub ext: &'a [String],
    pub degrees: bool,
}

pub struct Compiled {
    pub code: Code,
    pub uses: u8,
    /// Deepest user-function call chain inside.
    pub depth: usize,
    /// Operations per evaluation with user functions expanded (bounds the work per sample).
    pub cost: usize,
}

struct Acc {
    uses: u8,
    depth: usize,
    cost: usize,
}

pub fn compile(e: &Expr, s: &Scope) -> Result<Compiled, EngineError> {
    let mut acc = Acc { uses: 0, depth: 0, cost: 0 };
    let code = comp(e, s, &mut acc)?;
    if acc.cost > MAX_EVAL_COST {
        return Err(EngineError::new(
            ErrCode::TooComplex,
            e.span,
            "This expands to too many operations per point.",
            Some("Functions that call other functions several times multiply the work; simplify them."),
        ));
    }
    Ok(Compiled { code, uses: acc.uses, depth: acc.depth, cost: acc.cost })
}

fn undefined(name: &str, e: &Expr, apply: bool) -> EngineError {
    let mut err = EngineError::new(
        ErrCode::UndefinedVariable,
        e.span,
        &format!("\"{name}\" is not defined."),
        Some(&if apply {
            format!("Add a slider for {name}, or define a function {name}(x) = ….")
        } else {
            format!("Add a slider for {name}?")
        }),
    );
    err.variable = Some(name.to_string());
    err
}

fn comp(e: &Expr, s: &Scope, acc: &mut Acc) -> Result<Code, EngineError> {
    acc.cost = acc.cost.saturating_add(1);
    Ok(match &e.kind {
        ExprKind::Num(v) => Code::Num(*v),
        ExprKind::Const(Constant::Pi) => Code::Num(std::f64::consts::PI),
        ExprKind::Const(Constant::E) => Code::Num(std::f64::consts::E),
        ExprKind::Ident(name) => ident(name, e, s, &mut acc.uses)?,
        ExprKind::Neg(a) => match comp(a, s, acc)? {
            Code::Num(v) => Code::Num(-v),
            c => Code::Neg(Box::new(c)),
        },
        ExprKind::Bin(op, a, b) => {
            let ca = comp(a, s, acc)?;
            let cb = comp(b, s, acc)?;
            match (&ca, &cb) {
                (Code::Num(x), Code::Num(y)) => Code::Num(bin(*op, *x, *y)),
                _ => Code::Bin(*op, Box::new(ca), Box::new(cb)),
            }
        }
        ExprKind::Call(f, args) => {
            let mut cs = Vec::with_capacity(args.len());
            for a in args {
                if matches!(a.kind, ExprKind::Pair(..)) {
                    return Err(pair_here(a));
                }
                cs.push(comp(a, s, acc)?);
            }
            let prog = Program { funcs: Vec::new(), degrees: s.degrees };
            if cs.len() == 1 {
                let c = cs.pop().unwrap_or(Code::Num(f64::NAN));
                match c {
                    Code::Num(v) => Code::Num(prog.f1(*f, v)),
                    c => Code::F1(*f, Box::new(c)),
                }
            } else if cs.iter().all(|c| matches!(c, Code::Num(_))) {
                let vals: Vec<f64> = cs.iter().map(|c| if let Code::Num(v) = c { *v } else { f64::NAN }).collect();
                Code::Num(fnn(*f, &vals))
            } else {
                Code::FN(*f, cs)
            }
        }
        ExprKind::Apply(name, name_span, arg) => {
            if matches!(arg.kind, ExprKind::Pair(..)) {
                return Err(pair_here(arg));
            }
            if s.param != Some(name.as_str()) && !s.ext.contains(name) {
                if let Some((idx, d, c)) = s.funcs.get(name) {
                    if s.failed.contains(name) {
                        return Err(failed_dep(name, *name_span));
                    }
                    let ca = comp(arg, s, acc)?;
                    acc.cost = acc.cost.saturating_add(*c);
                    acc.depth = acc.depth.max(d + 1);
                    if acc.depth > MAX_CALL_DEPTH {
                        return Err(EngineError::new(
                            ErrCode::TooComplex,
                            e.span,
                            "Functions call each other too deeply.",
                            Some(&format!("At most {MAX_CALL_DEPTH} nested function calls.")),
                        ));
                    }
                    return Ok(Code::User(*idx, Box::new(ca)));
                }
            }
            let id = Expr::new(ExprKind::Ident(name.clone()), *name_span);
            let ci = match ident(name, &id, s, &mut acc.uses) {
                Ok(c) => c,
                Err(err) if err.variable.is_some() && matches!(name.as_str(), "f" | "g" | "h") => {
                    return Err(EngineError::new(
                        ErrCode::UndefinedFunction,
                        *name_span,
                        &format!("Function {name} is not defined."),
                        Some(&format!("Define it in another row, like {name}(x) = x^2.")),
                    ));
                }
                Err(mut err) if err.code == ErrCode::UndefinedVariable && err.variable.is_some() => {
                    err.hint = Some(format!("Add a slider for {name}, or define a function {name}(x) = …."));
                    return Err(err);
                }
                Err(err) => return Err(err),
            };
            let ca = comp(arg, s, acc)?;
            match (&ci, &ca) {
                (Code::Num(x), Code::Num(y)) => Code::Num(x * y),
                _ => Code::Bin(BinOp::Mul, Box::new(ci), Box::new(ca)),
            }
        }
        ExprKind::Pair(..) => return Err(pair_here(e)),
    })
}

fn pair_here(e: &Expr) -> EngineError {
    EngineError::new(
        ErrCode::Unsupported,
        e.span,
        "A point can't be used inside a calculation.",
        Some("Points and parametric curves must be the whole row, like (cos t, sin t)."),
    )
}

fn failed_dep(name: &str, span: super::ast::Span) -> EngineError {
    EngineError::new(
        ErrCode::UndefinedVariable,
        span,
        &format!("\"{name}\" has an error, so this row can't be evaluated."),
        Some(&format!("Fix the row that defines {name}.")),
    )
}

fn ident(name: &str, e: &Expr, s: &Scope, uses: &mut u8) -> Result<Code, EngineError> {
    if s.param == Some(name) {
        return Ok(Code::Param);
    }
    if let Some(i) = s.ext.iter().position(|n| n == name) {
        return Ok(Code::Ext(i));
    }
    let slot = match name {
        "x" => Some((Slot::X, USE_X)),
        "y" => Some((Slot::Y, USE_Y)),
        "t" => Some((Slot::T, USE_T)),
        "θ" => Some((Slot::Theta, USE_THETA)),
        _ => None,
    };
    if let Some((sl, bit)) = slot {
        *uses |= bit;
        return Ok(Code::Var(sl));
    }
    if is_reserved(name) {
        // "r"
        return Err(EngineError::new(
            ErrCode::Unsupported,
            e.span,
            "r can only be used on the left of a polar equation, like r = 1 + cos θ.",
            None,
        ));
    }
    if s.failed.contains(name) {
        return Err(failed_dep(name, e.span));
    }
    if let Some(v) = s.values.get(name) {
        return Ok(Code::Num(*v));
    }
    if s.funcs.contains_key(name) {
        return Err(EngineError::new(
            ErrCode::Arity,
            e.span,
            &format!("{name} is a function, so it needs an argument."),
            Some(&format!("Write {name}(x).")),
        ));
    }
    if s.columns.contains(name) {
        return Err(EngineError::new(
            ErrCode::Unsupported,
            e.span,
            &format!("Table column {name} can only be used in a regression (~)."),
            Some(&format!("Fit it with a row like {name} ~ m x1 + b.")),
        ));
    }
    Err(undefined(name, e, false))
}

/// Free identifiers of an expression (used for dependencies), excluding `exclude`.
pub fn free_names(e: &Expr, exclude: Option<&str>, out: &mut BTreeSet<String>) {
    e.walk(&mut |n| match &n.kind {
        ExprKind::Ident(name) | ExprKind::Apply(name, _, _) if Some(name.as_str()) != exclude && !is_reserved(name) => {
            out.insert(name.clone());
        }
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ast::Stmt;
    use crate::domain::parser::parse_row;

    fn ev(src: &str, x: f64, degrees: bool) -> f64 {
        let Stmt::Expr(e) = parse_row(src).unwrap().stmt.unwrap() else { panic!() };
        let values = BTreeMap::from([("a".to_string(), 2.0)]);
        let funcs = BTreeMap::new();
        let empty = BTreeSet::new();
        let s = Scope { values: &values, funcs: &funcs, columns: &empty, failed: &empty, param: None, ext: &[], degrees };
        let c = compile(&e, &s).unwrap();
        Program { funcs: vec![], degrees }.eval(&c.code, &Vars::xy(x, 0.0), 0.0)
    }

    #[test]
    fn arithmetic_functions_and_folding() {
        assert_eq!(ev("1 + 2 * 3", 0.0, false), 7.0);
        assert_eq!(ev("2^3^2", 0.0, false), 512.0);
        assert_eq!(ev("-2^2", 0.0, false), -4.0);
        assert!((ev("sin(pi/2)", 0.0, false) - 1.0).abs() < 1e-15);
        assert!((ev("sin 90", 0.0, true) - 1.0).abs() < 1e-15);
        assert!((ev("asin 1", 0.0, true) - 90.0).abs() < 1e-12);
        assert_eq!(ev("a x", 3.0, false), 6.0);
        assert_eq!(ev("mod(-1, 3)", 0.0, false), 2.0);
        assert_eq!(ev("max(1, x, 2)", 5.0, false), 5.0);
        assert!((ev("x^(1/3)", -8.0, false) + 2.0).abs() < 1e-12);
        assert!(ev("sqrt(x)", -1.0, false).is_nan());
        assert!(ev("ln 0", 0.0, false).is_infinite());
        assert_eq!(ev("sign(x)", -3.0, false), -1.0);
        assert!((ev("e^1", 0.0, false) - std::f64::consts::E).abs() < 1e-15);
        assert_eq!(ev("log 1000", 0.0, false), 3.0);
    }

    #[test]
    fn undefined_variable_offers_slider() {
        let Stmt::Relation { rhs, .. } = parse_row("y = k x").unwrap().stmt.unwrap() else { panic!() };
        let values = BTreeMap::new();
        let funcs = BTreeMap::new();
        let empty = BTreeSet::new();
        let s = Scope { values: &values, funcs: &funcs, columns: &empty, failed: &empty, param: None, ext: &[], degrees: false };
        let err = compile(&rhs, &s).err().unwrap();
        assert_eq!(err.code, ErrCode::UndefinedVariable);
        assert_eq!(err.variable.as_deref(), Some("k"));
        assert_eq!((err.span.start, err.span.end), (4, 5));
    }
}
