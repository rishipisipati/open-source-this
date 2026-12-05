//! AST -> KaTeX-ready LaTeX. Parentheses are re-inserted from precedence.

use super::ast::{BinOp, Cond, Constant, Expr, ExprKind, Func, RelOp, Row, Stmt};

fn num(v: f64) -> String {
    if v.is_finite() && v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

fn ident(n: &str) -> String {
    if n == "θ" {
        return "\\theta ".into();
    }
    let mut chars = n.chars();
    let first = chars.next().unwrap_or('?');
    let rest: String = chars.collect();
    if rest.is_empty() {
        first.to_string()
    } else {
        format!("{first}_{{{rest}}}")
    }
}

fn rel(op: RelOp) -> &'static str {
    match op {
        RelOp::Eq => "=",
        RelOp::Lt => "<",
        RelOp::Gt => ">",
        RelOp::Le => "\\le ",
        RelOp::Ge => "\\ge ",
        RelOp::Tilde => "\\sim ",
    }
}

fn paren(s: String) -> String {
    format!("\\left({s}\\right)")
}

/// Precedence: 1 sum, 2 product, 3 unary minus, 4 power, 5 atom.
fn prec(e: &Expr) -> u8 {
    match &e.kind {
        ExprKind::Bin(BinOp::Add | BinOp::Sub, ..) => 1,
        ExprKind::Bin(BinOp::Mul, ..) | ExprKind::Apply(..) => 2,
        ExprKind::Bin(BinOp::Div, ..) => 5, // \frac groups itself
        ExprKind::Neg(_) => 3,
        ExprKind::Num(v) if *v < 0.0 => 3,
        ExprKind::Bin(BinOp::Pow, ..) => 4,
        _ => 5,
    }
}

fn wrap(e: &Expr, min: u8) -> String {
    let s = expr(e);
    if prec(e) < min {
        paren(s)
    } else {
        s
    }
}

fn func(f: Func, args: &[Expr]) -> String {
    let inner = args.iter().map(expr).collect::<Vec<_>>().join(",");
    match f {
        Func::Sqrt => format!("\\sqrt{{{inner}}}"),
        Func::Abs => format!("\\left|{inner}\\right|"),
        Func::Floor => format!("\\left\\lfloor {inner}\\right\\rfloor "),
        Func::Ceil => format!("\\left\\lceil {inner}\\right\\rceil "),
        _ => {
            let name = match f {
                Func::Asin => "\\arcsin".to_string(),
                Func::Acos => "\\arccos".to_string(),
                Func::Atan => "\\arctan".to_string(),
                Func::Sec | Func::Csc | Func::Cot | Func::Sin | Func::Cos | Func::Tan | Func::Sinh | Func::Cosh
                | Func::Tanh | Func::Ln | Func::Log | Func::Exp | Func::Min | Func::Max => format!("\\{}", f.name()),
                _ => format!("\\operatorname{{{}}}", f.name()),
            };
            format!("{name}{}", paren(inner))
        }
    }
}

fn starts_with_digit(s: &str) -> bool {
    s.chars().next().is_some_and(|c| c.is_ascii_digit() || c == '.')
}

pub fn expr(e: &Expr) -> String {
    match &e.kind {
        ExprKind::Num(v) => num(*v),
        ExprKind::Ident(n) => ident(n),
        ExprKind::Const(Constant::Pi) => "\\pi ".into(),
        ExprKind::Const(Constant::E) => "e".into(),
        ExprKind::Neg(a) => format!("-{}", wrap(a, 2)),
        ExprKind::Bin(BinOp::Add, a, b) => format!("{}+{}", expr(a), wrap(b, 2)),
        ExprKind::Bin(BinOp::Sub, a, b) => format!("{}-{}", expr(a), wrap(b, 2)),
        ExprKind::Bin(BinOp::Mul, a, b) => {
            let l = wrap(a, 2);
            let r = wrap(b, 3);
            let r = if matches!(b.kind, ExprKind::Neg(_)) { paren(expr(b)) } else { r };
            if starts_with_digit(&r) {
                format!("{l}\\cdot {r}")
            } else {
                format!("{l}{r}")
            }
        }
        ExprKind::Bin(BinOp::Div, a, b) => format!("\\frac{{{}}}{{{}}}", expr(a), expr(b)),
        ExprKind::Bin(BinOp::Pow, a, b) => {
            let base = if matches!(a.kind, ExprKind::Call(..)) || prec(a) < 5 { paren(expr(a)) } else { expr(a) };
            format!("{base}^{{{}}}", expr(b))
        }
        ExprKind::Call(f, args) => func(*f, args),
        ExprKind::Apply(n, _, a) => format!("{}{}", ident(n), paren(expr(a))),
        ExprKind::Pair(a, b) => paren(format!("{},{}", expr(a), expr(b))),
    }
}

fn cond(c: &Cond) -> String {
    let mut s = expr(&c.terms[0]);
    for (op, t) in c.ops.iter().zip(&c.terms[1..]) {
        s.push_str(rel(*op));
        s.push_str(&expr(t));
    }
    s
}

pub fn row(r: &Row) -> String {
    let mut s = match &r.stmt {
        None => String::new(),
        Some(Stmt::Expr(e)) => expr(e),
        Some(Stmt::Relation { lhs, op, rhs }) => format!("{}{}{}", expr(lhs), rel(*op), expr(rhs)),
        Some(Stmt::FuncDef { name, param, body, .. }) => format!("{}{}={}", ident(name), paren(ident(param)), expr(body)),
    };
    if !r.restrictions.is_empty() {
        let inner = r.restrictions.iter().map(cond).collect::<Vec<_>>().join(",");
        s.push_str(&format!("\\left\\{{{inner}\\right\\}}"));
    }
    s
}

#[cfg(test)]
mod tests {
    use crate::domain::parser::parse_row;

    fn tex(s: &str) -> String {
        super::row(&parse_row(s).unwrap())
    }

    #[test]
    fn latex_printer() {
        assert_eq!(tex("y = x^2 - a"), "y=x^{2}-a");
        assert_eq!(tex("a = 2"), "a=2");
        assert_eq!(tex("y = (x+1)/(x-1)"), "y=\\frac{x+1}{x-1}");
        assert_eq!(tex("y = 2 sin(3x)"), "y=2\\sin\\left(3x\\right)");
        assert_eq!(tex("y = (x+1)^2"), "y=\\left(x+1\\right)^{2}");
        assert_eq!(tex("y = x - (x - 1)"), "y=x-\\left(x-1\\right)");
        assert_eq!(tex("y1 ~ m x1 + b"), "y_{1}\\sim mx_{1}+b");
        assert_eq!(tex("r = cos(4θ)"), "r=\\cos\\left(4\\theta \\right)");
        assert_eq!(tex("y <= sqrt(x) {0 < x < 2}"), "y\\le \\sqrt{x}\\left\\{0<x<2\\right\\}");
        assert_eq!(tex("f(x) = abs(x)"), "f\\left(x\\right)=\\left|x\\right|");
        assert_eq!(tex("(cos t, sin t)"), "\\left(\\cos\\left(t\\right),\\sin\\left(t\\right)\\right)");
        assert_eq!(tex("y = 2 * 3"), "y=2\\cdot 3");
        assert_eq!(tex("y = -x^2"), "y=-x^{2}");
        assert_eq!(tex("y = sin(x)^2"), "y=\\left(\\sin\\left(x\\right)\\right)^{2}");
        assert_eq!(tex("y = e^(-k x1)"), "y=e^{-kx_{1}}");
    }
}
