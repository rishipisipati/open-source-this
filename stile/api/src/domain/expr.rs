//! Lexer, parser, AST, rendering and expansion of linear equations in x.
//!
//! Grammar (char positions are 1-based in every error):
//!   equation := expr '=' expr
//!   expr     := term (('+' | '-') term)*
//!   term     := unary (('*' | '/') unary | implicit-factor)*      implicit: x, '(' or {hole} follows
//!   unary    := ('-' | '+') unary | primary
//!   primary  := number | x | {hole} | '(' expr ')'
//! Linearity is structural: a product of two x-containing factors, or a divisor containing x, is
//! "not linear" at the operator's position.

use super::rational::{MathError, Rational};

pub const MAX_INPUT_CHARS: usize = 200;
const MAX_DEPTH: usize = 32;
const MINUS: char = '\u{2212}';

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    /// A literal as typed (`lit` keeps "0.25" vs "1/4"); generated literals may carry a sign.
    Num { value: Rational, lit: String },
    /// Template placeholder `{a}` (pattern mode only).
    Hole { name: char, pos: usize },
    X,
    Neg(Box<Expr>),
    Add(Box<Expr>, Box<Expr>),
    Sub(Box<Expr>, Box<Expr>),
    Mul { l: Box<Expr>, r: Box<Expr>, implicit: bool, pos: usize },
    Div { l: Box<Expr>, r: Box<Expr>, pos: usize },
    Paren(Box<Expr>),
}

impl Expr {
    pub fn num(v: Rational) -> Expr {
        Expr::Num { value: v, lit: v.text() }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Equation {
    pub lhs: Expr,
    pub rhs: Expr,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub message: String,
    pub position: usize,
    /// A literal or intermediate value does not fit in i64 (422 type `overflow` on submit).
    pub overflow: bool,
}

fn perr(position: usize, message: impl Into<String>) -> ParseError {
    ParseError { message: message.into(), position: position.max(1), overflow: false }
}

pub fn overflow_error(position: usize) -> ParseError {
    ParseError { message: "That number is too large to check.".into(), position: position.max(1), overflow: true }
}

// ------------------------------------------------------------------ lexer

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(Rational, String),
    X,
    Plus,
    Minus,
    Star,
    Slash,
    LParen,
    RParen,
    Eq,
    Hole(char),
}

#[derive(Debug, Clone)]
struct Token {
    tok: Tok,
    pos: usize,
}

fn lex(input: &str, holes: bool) -> Result<Vec<Token>, ParseError> {
    let chars: Vec<char> = input.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let pos = i + 1;
        let tok = match c {
            ' ' | '\t' | '\n' | '\r' => {
                i += 1;
                continue;
            }
            '0'..='9' | '.' => {
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                    i += 1;
                }
                let lit: String = chars[start..i].iter().collect();
                if lit.matches('.').count() > 1 {
                    return Err(perr(pos, format!("The number at character {pos} has two decimal points.")));
                }
                if lit.ends_with('.') {
                    return Err(perr(pos, format!("Add digits after the decimal point at character {pos}.")));
                }
                let v = Rational::parse_decimal(&lit).map_err(|_| overflow_error(pos))?;
                out.push(Token { tok: Tok::Num(v, lit), pos });
                continue;
            }
            'x' | 'X' => Tok::X,
            '+' => Tok::Plus,
            '-' | MINUS | '\u{2013}' => Tok::Minus,
            '*' | '\u{00B7}' | '\u{00D7}' => Tok::Star,
            '/' | '\u{00F7}' => Tok::Slash,
            '(' => Tok::LParen,
            ')' => Tok::RParen,
            '=' => Tok::Eq,
            '{' if holes => {
                let name = chars.get(i + 1).copied();
                let close = chars.get(i + 2).copied();
                match (name, close) {
                    (Some(n @ 'a'..='w'), Some('}')) => {
                        i += 3;
                        out.push(Token { tok: Tok::Hole(n), pos });
                        continue;
                    }
                    _ => {
                        return Err(perr(
                            pos,
                            format!("Pattern error at character {pos}: placeholders are one letter from a to w, like {{a}}."),
                        ))
                    }
                }
            }
            other => {
                return Err(perr(
                    pos,
                    format!("Unexpected character \"{other}\" at character {pos}. Use x, numbers, + − * / and parentheses."),
                ))
            }
        };
        out.push(Token { tok, pos });
        i += 1;
    }
    Ok(out)
}

// ------------------------------------------------------------------ parser

struct Parser<'a> {
    toks: &'a [Token],
    i: usize,
    depth: usize,
    end: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.i).map(|t| &t.tok)
    }
    fn pos(&self) -> usize {
        self.toks.get(self.i).map_or(self.end, |t| t.pos)
    }
    fn enter(&mut self) -> Result<(), ParseError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(perr(self.pos(), format!("Too much nesting at character {}. Simplify the line.", self.pos())));
        }
        Ok(())
    }

    fn expr(&mut self) -> Result<Expr, ParseError> {
        let mut e = self.term()?;
        loop {
            match self.peek() {
                Some(Tok::Plus) => {
                    self.i += 1;
                    let r = self.term()?;
                    e = Expr::Add(Box::new(e), Box::new(r));
                }
                Some(Tok::Minus) => {
                    self.i += 1;
                    let r = self.term()?;
                    e = Expr::Sub(Box::new(e), Box::new(r));
                }
                _ => return Ok(e),
            }
        }
    }

    fn term(&mut self) -> Result<Expr, ParseError> {
        let mut e = self.unary()?;
        loop {
            let pos = self.pos();
            match self.peek() {
                Some(Tok::Star) => {
                    self.i += 1;
                    let r = self.unary()?;
                    e = Expr::Mul { l: Box::new(e), r: Box::new(r), implicit: false, pos };
                }
                Some(Tok::Slash) => {
                    self.i += 1;
                    let r = self.unary()?;
                    e = Expr::Div { l: Box::new(e), r: Box::new(r), pos };
                }
                Some(Tok::X | Tok::LParen | Tok::Hole(_)) => {
                    let r = self.primary()?;
                    e = Expr::Mul { l: Box::new(e), r: Box::new(r), implicit: true, pos };
                }
                _ => return Ok(e),
            }
        }
    }

    fn unary(&mut self) -> Result<Expr, ParseError> {
        match self.peek() {
            Some(Tok::Minus) => {
                self.enter()?;
                self.i += 1;
                let inner = self.unary()?;
                self.depth -= 1;
                Ok(Expr::Neg(Box::new(inner)))
            }
            Some(Tok::Plus) => {
                self.enter()?;
                self.i += 1;
                let inner = self.unary()?;
                self.depth -= 1;
                Ok(inner)
            }
            _ => self.primary(),
        }
    }

    fn primary(&mut self) -> Result<Expr, ParseError> {
        let pos = self.pos();
        let Some(t) = self.toks.get(self.i) else {
            return Err(perr(pos, format!("The line ends too early. Add a number or x at character {pos}.")));
        };
        self.i += 1;
        match &t.tok {
            Tok::Num(v, lit) => Ok(Expr::Num { value: *v, lit: lit.clone() }),
            Tok::X => Ok(Expr::X),
            Tok::Hole(n) => Ok(Expr::Hole { name: *n, pos }),
            Tok::LParen => {
                self.enter()?;
                let inner = self.expr()?;
                if self.peek() != Some(&Tok::RParen) {
                    return Err(perr(
                        self.pos(),
                        format!("Close the parenthesis opened at character {pos}."),
                    ));
                }
                self.i += 1;
                self.depth -= 1;
                Ok(Expr::Paren(Box::new(inner)))
            }
            Tok::RParen => Err(perr(pos, format!("Unexpected closing parenthesis at character {pos}."))),
            Tok::Eq => Err(perr(pos, format!("Add a number or x before the equals sign at character {pos}."))),
            Tok::Plus | Tok::Minus | Tok::Star | Tok::Slash => {
                Err(perr(pos, format!("Expected a number, x or ( at character {pos}.")))
            }
        }
    }

    fn unexpected(&self) -> ParseError {
        let pos = self.pos();
        match self.peek() {
            Some(Tok::Num(..)) => perr(pos, format!("Unexpected number at character {pos}. Put an operator such as + or − before it.")),
            Some(Tok::RParen) => perr(pos, format!("Unexpected closing parenthesis at character {pos}.")),
            _ => perr(pos, format!("Unexpected symbol at character {pos}.")),
        }
    }
}

fn parse_inner(input: &str, holes: bool) -> Result<Equation, ParseError> {
    let n = input.chars().count();
    if n > MAX_INPUT_CHARS {
        return Err(perr(MAX_INPUT_CHARS + 1, format!("The line is too long. Use at most {MAX_INPUT_CHARS} characters.")));
    }
    if input.trim().is_empty() {
        return Err(perr(1, "Type an equation, for example x = 5."));
    }
    let toks = lex(input, holes)?;
    let eqs: Vec<usize> = toks.iter().filter(|t| t.tok == Tok::Eq).map(|t| t.pos).collect();
    match eqs.as_slice() {
        [] => return Err(perr(n + 1, "Add an equals sign. Each line is a whole equation, like 2x = 8.")),
        [_] => {}
        [_, second, ..] => {
            return Err(perr(*second, format!("Use only one equals sign. There is a second one at character {second}.")))
        }
    }
    let mut p = Parser { toks: &toks, i: 0, depth: 0, end: n + 1 };
    let lhs = p.expr()?;
    if p.peek() != Some(&Tok::Eq) {
        return Err(p.unexpected());
    }
    p.i += 1;
    let rhs = p.expr()?;
    if p.peek().is_some() {
        return Err(p.unexpected());
    }
    Ok(Equation { lhs, rhs })
}

/// Parse a solver line and check that both sides are linear (with exact values).
pub fn parse_equation(input: &str) -> Result<Equation, ParseError> {
    let eq = parse_inner(input, false)?;
    for side in [&eq.lhs, &eq.rhs] {
        expand(side, false).map_err(expand_error)?;
    }
    Ok(eq)
}

/// Parse a template pattern (placeholders allowed); linearity checked structurally.
pub fn parse_pattern(input: &str) -> Result<Equation, ParseError> {
    let eq = parse_inner(input, true)?;
    for side in [&eq.lhs, &eq.rhs] {
        if let Some(pos) = structural_nonlinear(side) {
            return Err(perr(pos, format!("Pattern error at character {pos}: the pattern must be linear in x.")));
        }
    }
    Ok(eq)
}

pub fn expand_error(e: ExpandError) -> ParseError {
    match e {
        ExpandError::NonLinear(pos) => {
            perr(pos, format!("Not linear at character {pos}. Remove the x·x or division by x."))
        }
        ExpandError::DivZero(pos) => perr(pos, format!("Division by zero at character {pos}.")),
        ExpandError::Overflow => overflow_error(1),
        ExpandError::Hole(pos) => perr(pos, format!("Unexpected placeholder at character {pos}.")),
    }
}

fn structural_nonlinear(e: &Expr) -> Option<usize> {
    match e {
        Expr::Mul { l, r, pos, .. } => {
            if contains_x(l) && contains_x(r) {
                return Some(*pos);
            }
            structural_nonlinear(l).or_else(|| structural_nonlinear(r))
        }
        Expr::Div { l, r, pos } => {
            if contains_x(r) {
                return Some(*pos);
            }
            structural_nonlinear(l).or_else(|| structural_nonlinear(r))
        }
        Expr::Add(l, r) | Expr::Sub(l, r) => structural_nonlinear(l).or_else(|| structural_nonlinear(r)),
        Expr::Neg(i) | Expr::Paren(i) => structural_nonlinear(i),
        _ => None,
    }
}

// ------------------------------------------------------------------ rendering

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// Spaces around + − =, U+2212 minus, "·" for explicit products.
    Display,
    /// ASCII input syntax, no spaces.
    Text,
}

impl Style {
    fn minus(self) -> &'static str {
        match self {
            Style::Display => "\u{2212}",
            Style::Text => "-",
        }
    }
    fn bin(self, op: char) -> String {
        match (self, op) {
            (Style::Display, '+') => " + ".into(),
            (Style::Display, _) => " \u{2212} ".into(),
            (Style::Text, '+') => "+".into(),
            (Style::Text, _) => "-".into(),
        }
    }
    fn eq(self) -> &'static str {
        match self {
            Style::Display => " = ",
            Style::Text => "=",
        }
    }
}

pub fn render(e: &Expr, s: Style) -> String {
    let mut out = String::new();
    render_into(e, s, &mut out);
    out
}

fn render_into(e: &Expr, s: Style, out: &mut String) {
    match e {
        Expr::Num { lit, .. } => match s {
            Style::Display => out.push_str(&lit.replace('-', "\u{2212}")),
            Style::Text => out.push_str(lit),
        },
        Expr::Hole { name, .. } => {
            out.push('{');
            out.push(*name);
            out.push('}');
        }
        Expr::X => out.push('x'),
        Expr::Neg(i) => {
            out.push_str(s.minus());
            render_into(i, s, out);
        }
        Expr::Add(l, r) => {
            render_into(l, s, out);
            out.push_str(&s.bin('+'));
            render_into(r, s, out);
        }
        Expr::Sub(l, r) => {
            render_into(l, s, out);
            out.push_str(&s.bin('-'));
            render_into(r, s, out);
        }
        Expr::Mul { l, r, implicit, .. } => {
            render_into(l, s, out);
            if !*implicit {
                out.push_str(match s {
                    Style::Display => "·",
                    Style::Text => "*",
                });
            }
            render_into(r, s, out);
        }
        Expr::Div { l, r, .. } => {
            render_into(l, s, out);
            out.push('/');
            render_into(r, s, out);
        }
        Expr::Paren(i) => {
            out.push('(');
            render_into(i, s, out);
            out.push(')');
        }
    }
}

pub fn render_equation(eq: &Equation, s: Style) -> String {
    format!("{}{}{}", render(&eq.lhs, s), s.eq(), render(&eq.rhs, s))
}

pub fn join_sides(l: &str, r: &str, s: Style) -> String {
    format!("{l}{}{r}", s.eq())
}

fn term_body(c_abs: Rational, x: bool) -> String {
    if !x {
        return c_abs.text();
    }
    if c_abs == Rational::ONE {
        "x".into()
    } else if c_abs.is_integer() {
        format!("{}x", c_abs.num())
    } else if c_abs.num() == 1 {
        format!("x/{}", c_abs.den())
    } else {
        format!("{}x/{}", c_abs.num(), c_abs.den())
    }
}

/// Render a list of terms in order ("3x − 6 + x"); zero terms are dropped, empty is "0".
pub fn render_terms(terms: &[Term], s: Style) -> String {
    let mut out = String::new();
    for t in terms.iter().filter(|t| !t.c.is_zero()) {
        let neg = t.c.is_negative();
        let body = term_body(t.c.abs().unwrap_or(t.c), t.x);
        if out.is_empty() {
            if neg {
                out.push_str(s.minus());
            }
        } else {
            out.push_str(&s.bin(if neg { '-' } else { '+' }));
        }
        out.push_str(&body);
    }
    if out.is_empty() {
        out.push('0');
    }
    out
}

/// Canonical "ax + b".
pub fn render_lin(l: Lin, s: Style) -> String {
    render_terms(&[Term { c: l.a, x: true }, Term { c: l.b, x: false }], s)
}

// ------------------------------------------------------------------ linear forms

/// a·x + b
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lin {
    pub a: Rational,
    pub b: Rational,
}

// Checked arithmetic returns Result, so the std operator traits do not fit.
#[allow(clippy::should_implement_trait)]
impl Lin {
    pub const ZERO: Lin = Lin { a: Rational::ZERO, b: Rational::ZERO };
    pub fn new(a: Rational, b: Rational) -> Lin {
        Lin { a, b }
    }
    pub fn konst(b: Rational) -> Lin {
        Lin { a: Rational::ZERO, b }
    }
    pub fn xterm(a: Rational) -> Lin {
        Lin { a, b: Rational::ZERO }
    }
    pub fn add(self, o: Lin) -> Result<Lin, MathError> {
        Ok(Lin { a: self.a.add(o.a)?, b: self.b.add(o.b)? })
    }
    pub fn sub(self, o: Lin) -> Result<Lin, MathError> {
        Ok(Lin { a: self.a.sub(o.a)?, b: self.b.sub(o.b)? })
    }
    pub fn scale(self, k: Rational) -> Result<Lin, MathError> {
        Ok(Lin { a: self.a.mul(k)?, b: self.b.mul(k)? })
    }
    pub fn neg(self) -> Result<Lin, MathError> {
        Ok(Lin { a: self.a.neg()?, b: self.b.neg()? })
    }
    pub fn is_zero(&self) -> bool {
        self.a.is_zero() && self.b.is_zero()
    }
    /// Sign of the leading nonzero part (x part first).
    pub fn is_negative(&self) -> bool {
        if !self.a.is_zero() {
            self.a.is_negative()
        } else {
            self.b.is_negative()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Term {
    pub c: Rational,
    pub x: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpandError {
    NonLinear(usize),
    DivZero(usize),
    Overflow,
    Hole(usize),
}

impl From<MathError> for ExpandError {
    fn from(e: MathError) -> Self {
        match e {
            MathError::Overflow => ExpandError::Overflow,
            MathError::DivByZero => ExpandError::DivZero(1),
        }
    }
}

pub fn contains_x(e: &Expr) -> bool {
    match e {
        Expr::X => true,
        Expr::Num { .. } | Expr::Hole { .. } => false,
        Expr::Neg(i) | Expr::Paren(i) => contains_x(i),
        Expr::Add(l, r) | Expr::Sub(l, r) => contains_x(l) || contains_x(r),
        Expr::Mul { l, r, .. } | Expr::Div { l, r, .. } => contains_x(l) || contains_x(r),
    }
}

fn is_group(e: &Expr) -> bool {
    matches!(e, Expr::Paren(_))
}

fn scale_terms(terms: Vec<Term>, k: Rational, first_only: bool) -> Result<Vec<Term>, ExpandError> {
    terms
        .into_iter()
        .enumerate()
        .map(|(i, t)| if first_only && i > 0 { Ok(t) } else { Ok(Term { c: t.c.mul(k)?, x: t.x }) })
        .collect()
}

fn sum_const(terms: &[Term]) -> Result<Rational, ExpandError> {
    terms.iter().try_fold(Rational::ZERO, |acc, t| acc.add(t.c).map_err(ExpandError::from))
}

/// Expand a side into its additive terms, in order, distributing constants over groups.
/// `partial` models the partial-distribution misconception: a factor multiplies only the first
/// term of a parenthesized group.
pub fn expand(e: &Expr, partial: bool) -> Result<Vec<Term>, ExpandError> {
    match e {
        Expr::Num { value, .. } => Ok(vec![Term { c: *value, x: false }]),
        Expr::X => Ok(vec![Term { c: Rational::ONE, x: true }]),
        Expr::Hole { pos, .. } => Err(ExpandError::Hole(*pos)),
        Expr::Paren(i) => expand(i, partial),
        Expr::Neg(i) => {
            let ei = expand(i, partial)?;
            let first_only = partial && is_group(i) && ei.len() > 1;
            scale_terms(ei, Rational::int(-1), first_only)
        }
        Expr::Add(l, r) => {
            let mut el = expand(l, partial)?;
            el.extend(expand(r, partial)?);
            Ok(el)
        }
        Expr::Sub(l, r) => {
            let mut el = expand(l, partial)?;
            let er = expand(r, partial)?;
            let first_only = partial && is_group(r) && er.len() > 1;
            el.extend(scale_terms(er, Rational::int(-1), first_only)?);
            Ok(el)
        }
        Expr::Mul { l, r, pos, .. } => {
            let (lx, rx) = (contains_x(l), contains_x(r));
            if lx && rx {
                return Err(ExpandError::NonLinear(*pos));
            }
            let el = expand(l, partial)?;
            let er = expand(r, partial)?;
            if !lx {
                let k = sum_const(&el)?;
                let first_only = partial && is_group(r) && er.len() > 1;
                scale_terms(er, k, first_only)
            } else {
                let k = sum_const(&er)?;
                let first_only = partial && is_group(l) && el.len() > 1;
                scale_terms(el, k, first_only)
            }
        }
        Expr::Div { l, r, pos } => {
            if contains_x(r) {
                return Err(ExpandError::NonLinear(*pos));
            }
            let k = sum_const(&expand(r, partial)?)?;
            if k.is_zero() {
                return Err(ExpandError::DivZero(*pos));
            }
            let el = expand(l, partial)?;
            let first_only = partial && is_group(l) && el.len() > 1;
            scale_terms(el, k.recip()?, first_only)
        }
    }
}

pub fn lin_of(terms: &[Term]) -> Result<Lin, MathError> {
    let mut out = Lin::ZERO;
    for t in terms {
        if t.x {
            out.a = out.a.add(t.c)?;
        } else {
            out.b = out.b.add(t.c)?;
        }
    }
    Ok(out)
}

// ------------------------------------------------------------------ structure features

pub fn strip_parens(e: &Expr) -> &Expr {
    match e {
        Expr::Paren(i) => strip_parens(i),
        other => other,
    }
}

/// A parenthesized sum that contains x (what distributing removes).
fn is_sum_group(e: &Expr) -> bool {
    match e {
        Expr::Paren(inner) => {
            let i = strip_parens(inner);
            matches!(i, Expr::Add(..) | Expr::Sub(..)) && contains_x(i)
        }
        _ => false,
    }
}

/// A distribution site: the factor that multiplies a group and the group's inner expression.
#[derive(Debug, Clone)]
pub struct DistSite {
    /// Display of the factor ("3", "−2"), the divisor for `(x + 4)/2`, or "−" for a leading minus.
    pub factor: String,
    pub divide: bool,
    pub inner: Expr,
}

pub fn dist_sites(e: &Expr, out: &mut Vec<DistSite>) {
    match e {
        Expr::Mul { l, r, .. } => {
            if is_sum_group(r) && !contains_x(l) {
                out.push(DistSite { factor: render(l, Style::Display), divide: false, inner: strip_parens(r).clone() });
            } else if is_sum_group(l) && !contains_x(r) {
                out.push(DistSite { factor: render(r, Style::Display), divide: false, inner: strip_parens(l).clone() });
            }
            dist_sites(l, out);
            dist_sites(r, out);
        }
        Expr::Div { l, r, .. } => {
            if is_sum_group(l) {
                out.push(DistSite { factor: render(r, Style::Display), divide: true, inner: strip_parens(l).clone() });
            }
            dist_sites(l, out);
            dist_sites(r, out);
        }
        Expr::Neg(i) => {
            if is_sum_group(i) {
                out.push(DistSite { factor: "\u{2212}".into(), divide: false, inner: strip_parens(i).clone() });
            }
            dist_sites(i, out);
        }
        Expr::Sub(l, r) => {
            dist_sites(l, out);
            if is_sum_group(r) {
                out.push(DistSite { factor: "\u{2212}".into(), divide: false, inner: strip_parens(r).clone() });
            }
            dist_sites(r, out);
        }
        Expr::Add(l, r) => {
            dist_sites(l, out);
            dist_sites(r, out);
        }
        Expr::Paren(i) => dist_sites(i, out),
        _ => {}
    }
}

/// "5", "−5", "0.5", "3/4", "−3/4" (reduced): a number that needs no simplifying.
pub fn is_simple_literal(e: &Expr) -> bool {
    match e {
        Expr::Num { .. } => true,
        Expr::Neg(i) => matches!(i.as_ref(), Expr::Num { .. }) || is_simple_fraction(i),
        other => is_simple_fraction(other),
    }
}

fn is_simple_fraction(e: &Expr) -> bool {
    let Expr::Div { l, r, .. } = e else { return false };
    let num = match l.as_ref() {
        Expr::Num { value, .. } => Some(*value),
        Expr::Neg(i) => match i.as_ref() {
            Expr::Num { value, .. } => value.neg().ok(),
            _ => None,
        },
        _ => None,
    };
    let den = match r.as_ref() {
        Expr::Num { value, .. } => Some(*value),
        _ => None,
    };
    match (num, den) {
        (Some(n), Some(d)) if n.is_integer() && d.is_integer() && d.num() > 1 => {
            Rational::new(n.num(), d.num()).is_ok_and(|q| q.den() == d.num())
        }
        _ => false,
    }
}

fn count_ops(e: &Expr) -> usize {
    match e {
        Expr::Num { .. } | Expr::X | Expr::Hole { .. } => 0,
        Expr::Neg(i) => count_ops(i),
        Expr::Paren(i) => 1 + count_ops(i),
        Expr::Add(l, r) | Expr::Sub(l, r) => 1 + count_ops(l) + count_ops(r),
        Expr::Mul { l, r, .. } | Expr::Div { l, r, .. } => 1 + count_ops(l) + count_ops(r),
    }
}

/// Constant sub-expressions that could be simplified ("2·3", "12/4", "(5)").
pub fn const_ops(e: &Expr) -> usize {
    if !contains_x(e) {
        return if is_simple_literal(e) { 0 } else { count_ops(e) };
    }
    match e {
        Expr::Add(l, r) | Expr::Sub(l, r) => const_ops(l) + const_ops(r),
        Expr::Mul { l, r, .. } | Expr::Div { l, r, .. } => const_ops(l) + const_ops(r),
        Expr::Neg(i) | Expr::Paren(i) => const_ops(i),
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disp(s: &str) -> String {
        render_equation(&parse_equation(s).unwrap(), Style::Display)
    }

    fn side_lin(s: &str) -> Lin {
        let eq = parse_equation(&format!("{s}=0")).unwrap();
        lin_of(&expand(&eq.lhs, false).unwrap()).unwrap()
    }

    fn r(n: i64, d: i64) -> Rational {
        Rational::new(n, d).unwrap()
    }

    #[test]
    fn renders_with_unicode_minus_and_keeps_literals() {
        assert_eq!(disp("3(x-2)=2x+7"), "3(x − 2) = 2x + 7");
        assert_eq!(disp("-(x-4)=0.5x"), "−(x − 4) = 0.5x");
        assert_eq!(disp("x/3 + 1/4 = 2*3"), "x/3 + 1/4 = 2·3");
        assert_eq!(disp("−2x = 6"), "−2x = 6");
        assert_eq!(render_equation(&parse_equation("3( x - 2 ) = 7").unwrap(), Style::Text), "3(x-2)=7");
    }

    #[test]
    fn linear_forms() {
        assert_eq!(side_lin("3(x-2)"), Lin::new(r(3, 1), r(-6, 1)));
        assert_eq!(side_lin("-(x-4)"), Lin::new(r(-1, 1), r(4, 1)));
        assert_eq!(side_lin("2x/3"), Lin::new(r(2, 3), Rational::ZERO));
        assert_eq!(side_lin("3/4x"), Lin::new(r(3, 4), Rational::ZERO));
        assert_eq!(side_lin("0.25x + .5"), Lin::new(r(1, 4), r(1, 2)));
        assert_eq!(side_lin("2(x+1)(3)"), Lin::new(r(6, 1), r(6, 1)));
        assert_eq!(side_lin("(x+4)/2"), Lin::new(r(1, 2), r(2, 1)));
        assert_eq!(side_lin("x - (2x - 5)"), Lin::new(r(-1, 1), r(5, 1)));
    }

    #[test]
    fn partial_expansion_multiplies_only_the_first_term() {
        let eq = parse_equation("3(x+2)=0").unwrap();
        assert_eq!(lin_of(&expand(&eq.lhs, true).unwrap()).unwrap(), Lin::new(r(3, 1), r(2, 1)));
        let eq = parse_equation("5-(x-4)=0").unwrap();
        assert_eq!(lin_of(&expand(&eq.lhs, true).unwrap()).unwrap(), Lin::new(r(-1, 1), r(1, 1)));
    }

    #[test]
    fn errors_carry_positions() {
        let e = parse_equation("x*x = 4").unwrap_err();
        assert_eq!(e.position, 2);
        assert!(e.message.starts_with("Not linear at character 2"));
        let e = parse_equation("3 = 4/x").unwrap_err();
        assert_eq!(e.position, 6);
        assert_eq!(parse_equation("2x + 3").unwrap_err().position, 7);
        assert_eq!(parse_equation("x = 2 = 3").unwrap_err().position, 7);
        let e = parse_equation("2y = 4").unwrap_err();
        assert_eq!(e.position, 2);
        assert!(e.message.contains("\"y\""));
        assert_eq!(parse_equation("3(x+1 = 2").unwrap_err().message, "Close the parenthesis opened at character 2.");
        assert_eq!(parse_equation("x) = 2").unwrap_err().position, 2);
        assert_eq!(parse_equation("x = 2 3").unwrap_err().position, 7);
        assert_eq!(parse_equation("x = 4/0").unwrap_err().position, 6);
        assert_eq!(parse_equation("").unwrap_err().position, 1);
        assert_eq!(parse_equation("x = ").unwrap_err().position, 5);
        assert_eq!(parse_equation("x2 = 4").unwrap_err().position, 2);
        let deep = format!("{}x{} = 1", "(".repeat(40), ")".repeat(40));
        assert!(parse_equation(&deep).unwrap_err().message.contains("nesting"));
        let e = parse_equation("x = 9999999999999999999").unwrap_err();
        assert!(e.overflow);
        let e = parse_equation("4611686018427387904x * 4 = 1").unwrap_err();
        assert!(e.overflow);
        assert!(parse_equation(&"1".repeat(201)).unwrap_err().message.contains("too long"));
    }

    #[test]
    fn features() {
        let eq = parse_equation("3(x-2) - (x+1) = 12/4 + 2*3").unwrap();
        let mut sites = Vec::new();
        dist_sites(&eq.lhs, &mut sites);
        assert_eq!(sites.len(), 2);
        assert_eq!(sites[0].factor, "3");
        assert_eq!(const_ops(&eq.rhs), 3);
        assert_eq!(const_ops(&parse_equation("x = 3/4").unwrap().rhs), 0);
        assert_eq!(const_ops(&parse_equation("x = 6/4").unwrap().rhs), 1);
        assert!(is_simple_literal(&parse_equation("x = -3/4").unwrap().rhs));
    }

    #[test]
    fn canonical_rendering() {
        assert_eq!(render_lin(Lin::new(r(2, 1), r(-3, 1)), Style::Display), "2x − 3");
        assert_eq!(render_lin(Lin::new(r(-1, 1), Rational::ZERO), Style::Text), "-x");
        assert_eq!(render_lin(Lin::new(r(1, 3), r(1, 2)), Style::Text), "x/3+1/2");
        assert_eq!(render_lin(Lin::new(r(-2, 3), Rational::ZERO), Style::Display), "−2x/3");
        assert_eq!(render_lin(Lin::ZERO, Style::Display), "0");
        // canonical text re-parses to the same linear form
        for l in [Lin::new(r(-2, 3), r(5, 7)), Lin::new(r(7, 1), r(-1, 2))] {
            assert_eq!(side_lin(&render_lin(l, Style::Text)), l);
        }
    }
}
