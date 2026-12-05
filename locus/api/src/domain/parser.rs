//! Recursive-descent parser (ADR grammar + changes.md C1: paren-less function application takes
//! the following implicit-multiplication run, so `sin 2x` = sin(2x), `sin x cos x` = sin(x)·cos(x)).

use super::ast::{is_reserved, BinOp, Cond, Expr, ExprKind, Func, RelOp, Row, Span, Stmt};
use super::lexer::{lex, utf16_len, Tok, Token};
use super::limits::MAX_AST_DEPTH;
use super::{EngineError, ErrCode};

struct Parser<'a> {
    toks: &'a [Token],
    pos: usize,
    len16: u32,
    depth: usize,
}

type PResult<T> = Result<T, EngineError>;

pub fn parse_row(text: &str) -> PResult<Row> {
    let toks = lex(text)?;
    let mut p = Parser { toks: &toks, pos: 0, len16: utf16_len(text), depth: 0 };
    p.row()
}

fn starts_atom(t: &Tok) -> bool {
    matches!(t, Tok::Num(_) | Tok::Ident(_) | Tok::Func(_) | Tok::Const(_) | Tok::LParen)
}

fn relop(t: &Tok) -> Option<RelOp> {
    Some(match t {
        Tok::Eq => RelOp::Eq,
        Tok::Lt => RelOp::Lt,
        Tok::Gt => RelOp::Gt,
        Tok::Le => RelOp::Le,
        Tok::Ge => RelOp::Ge,
        Tok::Tilde => RelOp::Tilde,
        _ => return None,
    })
}

fn describe(t: &Tok) -> String {
    match t {
        Tok::Num(_) => "a number".into(),
        Tok::Ident(n) => format!("\"{n}\""),
        Tok::Func(f) => format!("\"{}\"", f.name()),
        Tok::Const(_) => "a constant".into(),
        Tok::Plus => "\"+\"".into(),
        Tok::Minus => "\"-\"".into(),
        Tok::Star => "\"*\"".into(),
        Tok::Slash => "\"/\"".into(),
        Tok::Caret => "\"^\"".into(),
        Tok::LParen => "\"(\"".into(),
        Tok::RParen => "\")\"".into(),
        Tok::LBrace => "\"{\"".into(),
        Tok::RBrace => "\"}\"".into(),
        Tok::Comma => "\",\"".into(),
        Tok::Eq => "\"=\"".into(),
        Tok::Lt | Tok::Gt | Tok::Le | Tok::Ge => "an inequality".into(),
        Tok::Tilde => "\"~\"".into(),
    }
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&'a Tok> {
        self.toks.get(self.pos).map(|t| &t.tok)
    }
    fn peek_at(&self, k: usize) -> Option<&'a Tok> {
        self.toks.get(self.pos + k).map(|t| &t.tok)
    }
    fn span_here(&self) -> Span {
        self.toks.get(self.pos).map_or(Span::new(self.len16, self.len16), |t| t.span)
    }
    fn prev_span(&self) -> Span {
        self.pos.checked_sub(1).and_then(|i| self.toks.get(i)).map_or(Span::default(), |t| t.span)
    }
    fn eat(&mut self, t: &Tok) -> bool {
        if self.peek() == Some(t) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn enter(&mut self) -> PResult<()> {
        self.depth += 1;
        if self.depth > MAX_AST_DEPTH {
            return Err(EngineError::new(
                ErrCode::TooComplex,
                self.span_here(),
                "This expression is nested too deeply.",
                Some("Simplify it or split it into function definitions."),
            ));
        }
        Ok(())
    }
    fn leave(&mut self) {
        self.depth -= 1;
    }

    /// Error for a missing operand at the current position.
    fn missing(&self) -> EngineError {
        match self.toks.get(self.pos) {
            None => {
                let prev = self.prev_span();
                let after = self
                    .pos
                    .checked_sub(1)
                    .and_then(|i| self.toks.get(i))
                    .map_or("the start".to_string(), |t| describe(&t.tok));
                EngineError::syntax(
                    Span::new(prev.start, self.len16.max(prev.end)),
                    &format!("Something is missing after {after}."),
                    Some("Finish the expression, or remove the trailing operator."),
                    None,
                )
            }
            Some(t) if t.tok == Tok::RParen => EngineError::syntax(
                t.span,
                "This bracket closes nothing, or the brackets are empty.",
                Some("Remove it, or put an expression inside the brackets."),
                None,
            ),
            Some(t) => EngineError::syntax(
                t.span,
                &format!("Expected a number, variable or bracket, found {}.", describe(&t.tok)),
                None,
                None,
            ),
        }
    }

    fn row(&mut self) -> PResult<Row> {
        let mut stmt = None;
        if self.peek().is_some() && self.peek() != Some(&Tok::LBrace) {
            stmt = Some(self.statement()?);
        }
        let mut restrictions = Vec::new();
        while self.peek() == Some(&Tok::LBrace) {
            restrictions.extend(self.restriction()?);
        }
        if let Some(t) = self.toks.get(self.pos) {
            let (msg, hint, fix) = match t.tok {
                Tok::RParen => (
                    "This bracket closes nothing.".to_string(),
                    Some("Remove it, or press Tab to apply the fix."),
                    Some((t.span, String::new())),
                ),
                Tok::Eq | Tok::Lt | Tok::Gt | Tok::Le | Tok::Ge | Tok::Tilde => (
                    "Only one \"=\", inequality or \"~\" is allowed per row.".to_string(),
                    Some("Split it into two rows, or use a restriction like {0 < x < 2}."),
                    None,
                ),
                _ => (format!("Unexpected {}.", describe(&t.tok)), None, None),
            };
            return Err(EngineError::syntax(t.span, &msg, hint, fix));
        }
        Ok(Row { stmt, restrictions })
    }

    fn statement(&mut self) -> PResult<Stmt> {
        let lhs = self.expr()?;
        let Some(op) = self.peek().and_then(relop) else {
            return Ok(Stmt::Expr(lhs));
        };
        self.pos += 1;
        if self.peek().is_none() || self.peek() == Some(&Tok::LBrace) {
            return Err(self.missing());
        }
        let rhs = self.expr()?;
        if op == RelOp::Eq {
            if let ExprKind::Apply(name, name_span, arg) = &lhs.kind {
                if let ExprKind::Ident(param) = &arg.kind {
                    if !is_reserved(name) {
                        return Ok(Stmt::FuncDef {
                            name: name.clone(),
                            name_span: *name_span,
                            param: param.clone(),
                            body: rhs,
                        });
                    }
                }
            }
        }
        Ok(Stmt::Relation { lhs, op, rhs })
    }

    fn restriction(&mut self) -> PResult<Vec<Cond>> {
        let open = self.span_here();
        self.pos += 1; // {
        let mut conds = Vec::new();
        loop {
            if self.peek().is_none() {
                return Err(self.unclosed(open, "}"));
            }
            let first = self.expr()?;
            let mut terms = vec![first];
            let mut ops = Vec::new();
            while let Some(op) = self.peek().and_then(relop) {
                if !op.is_ineq() {
                    return Err(EngineError::syntax(
                        self.span_here(),
                        "Restrictions use <, >, <= or >=.",
                        Some("Write a condition like {0 < x < 2}."),
                        None,
                    ));
                }
                self.pos += 1;
                if self.peek().is_none() {
                    return Err(self.missing());
                }
                ops.push(op);
                terms.push(self.expr()?);
            }
            let span = terms[0].span.to(terms[terms.len() - 1].span);
            if ops.is_empty() || ops.len() > 2 {
                return Err(EngineError::syntax(
                    span,
                    "A restriction needs one or two inequalities.",
                    Some("Write a condition like {x > 0} or {0 < x < 2}."),
                    None,
                ));
            }
            conds.push(Cond { terms, ops, span });
            if self.eat(&Tok::Comma) {
                continue;
            }
            if self.eat(&Tok::RBrace) {
                return Ok(conds);
            }
            if self.peek().is_none() {
                return Err(self.unclosed(open, "}"));
            }
            return Err(EngineError::syntax(self.span_here(), "Expected \",\" or \"}\" in the restriction.", None, None));
        }
    }

    fn unclosed(&self, open: Span, close: &str) -> EngineError {
        EngineError::syntax(
            open,
            "This bracket is never closed.",
            Some(&format!("Add \"{close}\" at the end, or press Tab to apply the fix.")),
            Some((Span::new(self.len16, self.len16), close.to_string())),
        )
    }

    fn expr(&mut self) -> PResult<Expr> {
        self.enter()?;
        let mut lhs = self.term()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Plus) => BinOp::Add,
                Some(Tok::Minus) => BinOp::Sub,
                _ => break,
            };
            self.pos += 1;
            let rhs = self.term()?;
            let span = lhs.span.to(rhs.span);
            lhs = Expr::new(ExprKind::Bin(op, Box::new(lhs), Box::new(rhs)), span);
        }
        self.leave();
        Ok(lhs)
    }

    fn term(&mut self) -> PResult<Expr> {
        let mut lhs = self.unary()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Star) => {
                    if self.peek_at(1) == Some(&Tok::Star) {
                        let s = self.span_here().to(self.toks[self.pos + 1].span);
                        return Err(EngineError::syntax(
                            s,
                            "Powers use \"^\", not \"**\".",
                            Some("Press Tab to replace it with \"^\"."),
                            Some((s, "^".into())),
                        ));
                    }
                    self.pos += 1;
                    BinOp::Mul
                }
                Some(Tok::Slash) => {
                    self.pos += 1;
                    BinOp::Div
                }
                Some(t) if starts_atom(t) => BinOp::Mul, // juxtaposition
                _ => break,
            };
            let rhs = self.unary()?;
            let span = lhs.span.to(rhs.span);
            lhs = Expr::new(ExprKind::Bin(op, Box::new(lhs), Box::new(rhs)), span);
        }
        Ok(lhs)
    }

    fn unary(&mut self) -> PResult<Expr> {
        if self.peek() == Some(&Tok::Minus) {
            let s = self.span_here();
            self.pos += 1;
            self.enter()?;
            let inner = self.unary()?;
            self.leave();
            let span = s.to(inner.span);
            return Ok(Expr::new(ExprKind::Neg(Box::new(inner)), span));
        }
        if self.peek() == Some(&Tok::Plus) {
            self.pos += 1;
            return self.unary();
        }
        self.power()
    }

    fn power(&mut self) -> PResult<Expr> {
        let base = self.atom()?;
        self.power_tail(base)
    }

    fn power_tail(&mut self, base: Expr) -> PResult<Expr> {
        if self.eat(&Tok::Caret) {
            if self.peek().is_none() {
                return Err(self.missing());
            }
            self.enter()?;
            let exp = self.unary()?;
            self.leave();
            let span = base.span.to(exp.span);
            return Ok(Expr::new(ExprKind::Bin(BinOp::Pow, Box::new(base), Box::new(exp)), span));
        }
        Ok(base)
    }

    fn atom(&mut self) -> PResult<Expr> {
        let Some(t) = self.toks.get(self.pos) else { return Err(self.missing()) };
        match &t.tok {
            Tok::Num(v) => {
                self.pos += 1;
                Ok(Expr::new(ExprKind::Num(*v), t.span))
            }
            Tok::Const(c) => {
                self.pos += 1;
                Ok(Expr::new(ExprKind::Const(*c), t.span))
            }
            Tok::Ident(name) => {
                self.pos += 1;
                if self.peek() == Some(&Tok::LParen) {
                    let inner = self.paren()?;
                    let span = t.span.to(inner.span);
                    if is_reserved(name) {
                        let id = Expr::new(ExprKind::Ident(name.clone()), t.span);
                        return Ok(Expr::new(ExprKind::Bin(BinOp::Mul, Box::new(id), Box::new(inner)), span));
                    }
                    return Ok(Expr::new(ExprKind::Apply(name.clone(), t.span, Box::new(inner)), span));
                }
                Ok(Expr::new(ExprKind::Ident(name.clone()), t.span))
            }
            Tok::LParen => self.paren(),
            Tok::Func(f) => {
                self.pos += 1;
                self.call(*f, t.span)
            }
            _ => Err(self.missing()),
        }
    }

    /// "(" expr ")" or the pair "(" expr "," expr ")".
    fn paren(&mut self) -> PResult<Expr> {
        let open = self.span_here();
        self.pos += 1;
        self.enter()?;
        if self.peek().is_none() {
            return Err(self.unclosed(open, ")"));
        }
        let a = self.expr()?;
        let result = if self.eat(&Tok::Comma) {
            if self.peek().is_none() {
                return Err(self.missing());
            }
            let b = self.expr()?;
            ExprKind::Pair(Box::new(a), Box::new(b))
        } else {
            a.kind
        };
        let close = self.span_here();
        if !self.eat(&Tok::RParen) {
            if self.peek().is_none() {
                return Err(self.unclosed(open, ")"));
            }
            if self.peek() == Some(&Tok::Comma) {
                return Err(EngineError::new(
                    ErrCode::Unsupported,
                    self.span_here(),
                    "Only points with two coordinates are supported.",
                    None,
                ));
            }
            return Err(EngineError::syntax(
                self.span_here(),
                &format!("Expected \")\" but found {}.", describe(self.peek().unwrap_or(&Tok::RParen))),
                None,
                None,
            ));
        }
        self.leave();
        Ok(Expr::new(result, open.to(close)))
    }

    fn call(&mut self, f: Func, name_span: Span) -> PResult<Expr> {
        // sin^2 x = (sin x)^2; sin^-1 x = asin x.
        let mut f = f;
        let mut post_exp: Option<Expr> = None;
        if self.peek() == Some(&Tok::Caret) {
            self.pos += 1;
            let e = self.unary()?;
            if e.literal() == Some(-1.0) && f.inverse().is_some() {
                f = f.inverse().unwrap_or(f);
            } else {
                post_exp = Some(e);
            }
        }
        let call = if self.peek() == Some(&Tok::LParen) {
            let open = self.span_here();
            self.pos += 1;
            self.enter()?;
            let mut args = Vec::new();
            if self.peek() == Some(&Tok::RParen) {
                return Err(EngineError::new(
                    ErrCode::Arity,
                    name_span.to(self.span_here()),
                    &format!("{} needs an argument.", f.name()),
                    Some(&format!("Write {}(x).", f.name())),
                ));
            }
            loop {
                if self.peek().is_none() {
                    return Err(self.unclosed(open, ")"));
                }
                args.push(self.expr()?);
                if self.eat(&Tok::Comma) {
                    continue;
                }
                break;
            }
            let close = self.span_here();
            if !self.eat(&Tok::RParen) {
                if self.peek().is_none() {
                    return Err(self.unclosed(open, ")"));
                }
                return Err(EngineError::syntax(self.span_here(), "Expected \",\" or \")\".", None, None));
            }
            self.leave();
            let span = name_span.to(close);
            check_arity(f, args.len(), span)?;
            Expr::new(ExprKind::Call(f, args), span)
        } else {
            // Paren-less: [-] run of juxtaposed powers whose atoms are not builtins.
            let neg = self.peek() == Some(&Tok::Minus);
            if neg {
                self.pos += 1;
            }
            match self.peek() {
                Some(t) if starts_atom(t) && !matches!(t, Tok::Func(_)) => {}
                _ => {
                    return Err(EngineError::syntax(
                        name_span,
                        &format!("{} needs an argument.", f.name()),
                        Some(&format!("Write {}(x) or {} x.", f.name(), f.name())),
                        None,
                    ))
                }
            }
            self.enter()?;
            let mut arg = self.power()?;
            while matches!(self.peek(), Some(t) if starts_atom(t) && !matches!(t, Tok::Func(_))) {
                let rhs = self.power()?;
                let span = arg.span.to(rhs.span);
                arg = Expr::new(ExprKind::Bin(BinOp::Mul, Box::new(arg), Box::new(rhs)), span);
            }
            self.leave();
            if neg {
                let s = arg.span;
                arg = Expr::new(ExprKind::Neg(Box::new(arg)), s);
            }
            check_arity(f, 1, name_span)?;
            let span = name_span.to(arg.span);
            Expr::new(ExprKind::Call(f, vec![arg]), span)
        };
        let call = match post_exp {
            Some(e) => {
                let span = call.span.to(e.span);
                Expr::new(ExprKind::Bin(BinOp::Pow, Box::new(call), Box::new(e)), span)
            }
            None => call,
        };
        // sin(x)^2 binds as (sin x)^2.
        self.power_tail(call)
    }
}

fn check_arity(f: Func, n: usize, span: Span) -> PResult<()> {
    let (lo, hi) = f.arity();
    if n < lo || n > hi {
        let want = if lo == hi { format!("{lo}") } else { format!("{lo} to {hi}") };
        return Err(EngineError::new(
            ErrCode::Arity,
            span,
            &format!("{} takes {want} argument{}, not {n}.", f.name(), if hi == 1 { "" } else { "s" }),
            None,
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ast::Constant;

    /// S-expression rendering for compact assertions.
    fn sx(e: &Expr) -> String {
        match &e.kind {
            ExprKind::Num(v) => format!("{v}"),
            ExprKind::Ident(n) => n.clone(),
            ExprKind::Const(Constant::Pi) => "pi".into(),
            ExprKind::Const(Constant::E) => "e".into(),
            ExprKind::Neg(a) => format!("(neg {})", sx(a)),
            ExprKind::Bin(op, a, b) => {
                let o = match op {
                    BinOp::Add => "+",
                    BinOp::Sub => "-",
                    BinOp::Mul => "*",
                    BinOp::Div => "/",
                    BinOp::Pow => "^",
                };
                format!("({o} {} {})", sx(a), sx(b))
            }
            ExprKind::Call(f, args) => {
                format!("({} {})", f.name(), args.iter().map(sx).collect::<Vec<_>>().join(" "))
            }
            ExprKind::Apply(n, _, a) => format!("(apply {n} {})", sx(a)),
            ExprKind::Pair(a, b) => format!("(pair {} {})", sx(a), sx(b)),
        }
    }

    fn p(s: &str) -> String {
        match parse_row(s).unwrap().stmt.unwrap() {
            Stmt::Expr(e) => sx(&e),
            Stmt::Relation { lhs, op, rhs } => format!("{} {} {}", sx(&lhs), op.text(), sx(&rhs)),
            Stmt::FuncDef { name, param, body, .. } => format!("def {name}({param}) {}", sx(&body)),
        }
    }

    #[test]
    fn implicit_multiplication_and_precedence() {
        assert_eq!(p("2x"), "(* 2 x)");
        assert_eq!(p("1/2x"), "(* (/ 1 2) x)");
        assert_eq!(p("-x^2"), "(neg (^ x 2))");
        assert_eq!(p("2^-x"), "(^ 2 (neg x))");
        assert_eq!(p("2^3^2"), "(^ 2 (^ 3 2))");
        assert_eq!(p("a sin(x)"), "(* a (sin x))");
        assert_eq!(p("3(x+1)"), "(* 3 (+ x 1))");
        assert_eq!(p("xy"), "(* x y)");
        assert_eq!(p("x(x+1)"), "(* x (+ x 1))");
        assert_eq!(p("f(x - 1)"), "(apply f (- x 1))");
    }

    #[test]
    fn paren_less_function_application() {
        assert_eq!(p("sin x"), "(sin x)");
        assert_eq!(p("sin 2x"), "(sin (* 2 x))");
        assert_eq!(p("sin x cos x"), "(* (sin x) (cos x))");
        assert_eq!(p("sin x + 1"), "(+ (sin x) 1)");
        assert_eq!(p("2 sin x^2"), "(* 2 (sin (^ x 2)))");
        assert_eq!(p("sin(x)^2"), "(^ (sin x) 2)");
        assert_eq!(p("sin^2 x"), "(^ (sin x) 2)");
        assert_eq!(p("sin^-1 x"), "(asin x)");
        assert_eq!(p("cos -t"), "(cos (neg t))");
        assert_eq!(p("max(1, x, 2)"), "(max 1 x 2)");
    }

    #[test]
    fn statements_and_restrictions() {
        assert_eq!(p("f(x) = x^2 - 3"), "def f(x) (- (^ x 2) 3)");
        assert_eq!(p("y = x^2"), "y = (^ x 2)");
        assert_eq!(p("y1 ~ m x1 + b"), "y1 ~ (+ (* m x1) b)");
        assert_eq!(p("(cos t, 2 sin t)"), "(pair (cos t) (* 2 (sin t)))");
        assert_eq!(p("r = 1 + cos(θ)"), "r = (+ 1 (cos θ))");
        assert_eq!(p("y ≤ sin x"), "y <= (sin x)");
        let row = parse_row("y = x^2 {0 < x < 2, x != 1}".replace(", x != 1", "").as_str()).unwrap();
        assert_eq!(row.restrictions.len(), 1);
        assert_eq!(row.restrictions[0].ops, vec![RelOp::Lt, RelOp::Lt]);
        assert!(parse_row("").unwrap().stmt.is_none());
    }

    #[test]
    fn errors_have_spans_and_fixes() {
        let e = parse_row("y = sin(x").unwrap_err();
        assert_eq!((e.code, e.span.start, e.span.end), (ErrCode::Syntax, 7, 8));
        let fix = e.fix.unwrap();
        assert_eq!((fix.0.start, fix.0.end, fix.1.as_str()), (9, 9, ")"));
        let e = parse_row("y = x**2").unwrap_err();
        assert_eq!((e.span.start, e.span.end), (5, 7));
        assert_eq!(e.fix.unwrap().1, "^");
        let e = parse_row("y = 2 +").unwrap_err();
        assert!(e.message.contains("missing"), "{}", e.message);
        let e = parse_row("y = x)").unwrap_err();
        assert_eq!((e.span.start, e.span.end), (5, 6));
        let e = parse_row("y = x^2 {x > 0").unwrap_err();
        assert_eq!(e.fix.unwrap().1, "}");
        let e = parse_row("y = mod(x)").unwrap_err();
        assert_eq!(e.code, ErrCode::Arity);
        let e = parse_row("y = x = 2").unwrap_err();
        assert_eq!(e.span, Span::new(6, 7));
        let e = parse_row("θ = π + ¢").unwrap_err();
        assert_eq!((e.span.start, e.span.end), (8, 9));
        let deep = format!("{}x{}", "(".repeat(80), ")".repeat(80));
        assert_eq!(parse_row(&deep).unwrap_err().code, ErrCode::TooComplex);
    }
}
