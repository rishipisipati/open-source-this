//! Expression AST. Spans are UTF-16 offsets `[start, end)` into the row text.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    pub start: u32,
    pub end: u32,
}

impl Span {
    pub fn new(start: u32, end: u32) -> Self {
        Span { start, end }
    }
    pub fn to(self, other: Span) -> Span {
        Span { start: self.start.min(other.start), end: self.end.max(other.end) }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Func {
    Sin,
    Cos,
    Tan,
    Sec,
    Csc,
    Cot,
    Asin,
    Acos,
    Atan,
    Sinh,
    Cosh,
    Tanh,
    Sqrt,
    Abs,
    Ln,
    Log,
    Exp,
    Floor,
    Ceil,
    Round,
    Sign,
    Min,
    Max,
    Mod,
}

/// Lexer table: (source name, function). Longest names are matched first by the lexer.
pub const FUNC_NAMES: &[(&str, Func)] = &[
    ("arcsin", Func::Asin),
    ("arccos", Func::Acos),
    ("arctan", Func::Atan),
    ("floor", Func::Floor),
    ("round", Func::Round),
    ("asin", Func::Asin),
    ("acos", Func::Acos),
    ("atan", Func::Atan),
    ("sinh", Func::Sinh),
    ("cosh", Func::Cosh),
    ("tanh", Func::Tanh),
    ("sqrt", Func::Sqrt),
    ("ceil", Func::Ceil),
    ("sign", Func::Sign),
    ("sin", Func::Sin),
    ("cos", Func::Cos),
    ("tan", Func::Tan),
    ("sec", Func::Sec),
    ("csc", Func::Csc),
    ("cot", Func::Cot),
    ("abs", Func::Abs),
    ("log", Func::Log),
    ("exp", Func::Exp),
    ("min", Func::Min),
    ("max", Func::Max),
    ("mod", Func::Mod),
    ("ln", Func::Ln),
];

impl Func {
    pub fn name(self) -> &'static str {
        match self {
            Func::Sin => "sin",
            Func::Cos => "cos",
            Func::Tan => "tan",
            Func::Sec => "sec",
            Func::Csc => "csc",
            Func::Cot => "cot",
            Func::Asin => "asin",
            Func::Acos => "acos",
            Func::Atan => "atan",
            Func::Sinh => "sinh",
            Func::Cosh => "cosh",
            Func::Tanh => "tanh",
            Func::Sqrt => "sqrt",
            Func::Abs => "abs",
            Func::Ln => "ln",
            Func::Log => "log",
            Func::Exp => "exp",
            Func::Floor => "floor",
            Func::Ceil => "ceil",
            Func::Round => "round",
            Func::Sign => "sign",
            Func::Min => "min",
            Func::Max => "max",
            Func::Mod => "mod",
        }
    }
    /// (min, max) argument count.
    pub fn arity(self) -> (usize, usize) {
        match self {
            Func::Min | Func::Max => (1, 16),
            Func::Mod => (2, 2),
            _ => (1, 1),
        }
    }
    /// sin^-1 x and friends.
    pub fn inverse(self) -> Option<Func> {
        match self {
            Func::Sin => Some(Func::Asin),
            Func::Cos => Some(Func::Acos),
            Func::Tan => Some(Func::Atan),
            _ => None,
        }
    }
    pub fn is_trig(self) -> bool {
        matches!(self, Func::Sin | Func::Cos | Func::Tan | Func::Sec | Func::Csc | Func::Cot)
    }
    pub fn is_inverse_trig(self) -> bool {
        matches!(self, Func::Asin | Func::Acos | Func::Atan)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Constant {
    Pi,
    E,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    Num(f64),
    /// Letter identifier (`a`, `x1`, `y_2` normalised to `y2`) or `θ`.
    Ident(String),
    Const(Constant),
    Neg(Box<Expr>),
    Bin(BinOp, Box<Expr>, Box<Expr>),
    Call(Func, Vec<Expr>),
    /// `name(arg)`: a user function call when `name` is defined as a function, else `name · (arg)`.
    Apply(String, Span, Box<Expr>),
    Pair(Box<Expr>, Box<Expr>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

impl Expr {
    pub fn new(kind: ExprKind, span: Span) -> Self {
        Expr { kind, span }
    }
    pub fn ident(&self) -> Option<&str> {
        match &self.kind {
            ExprKind::Ident(n) => Some(n),
            _ => None,
        }
    }
    /// A plain numeric literal (optionally negated): what makes `a = 2` a slider.
    pub fn literal(&self) -> Option<f64> {
        match &self.kind {
            ExprKind::Num(v) => Some(*v),
            ExprKind::Neg(e) => e.literal().map(|v| -v),
            _ => None,
        }
    }
    /// Visit every node (pre-order).
    pub fn walk<'a>(&'a self, f: &mut dyn FnMut(&'a Expr)) {
        f(self);
        match &self.kind {
            ExprKind::Neg(a) | ExprKind::Apply(_, _, a) => a.walk(f),
            ExprKind::Bin(_, a, b) | ExprKind::Pair(a, b) => {
                a.walk(f);
                b.walk(f);
            }
            ExprKind::Call(_, args) => args.iter().for_each(|a| a.walk(f)),
            ExprKind::Num(_) | ExprKind::Ident(_) | ExprKind::Const(_) => {}
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelOp {
    Eq,
    Lt,
    Gt,
    Le,
    Ge,
    Tilde,
}

impl RelOp {
    pub fn is_ineq(self) -> bool {
        matches!(self, RelOp::Lt | RelOp::Gt | RelOp::Le | RelOp::Ge)
    }
    /// Swap sides: a < b  <=>  b > a.
    pub fn flipped(self) -> RelOp {
        match self {
            RelOp::Lt => RelOp::Gt,
            RelOp::Gt => RelOp::Lt,
            RelOp::Le => RelOp::Ge,
            RelOp::Ge => RelOp::Le,
            o => o,
        }
    }
    pub fn holds(self, a: f64, b: f64) -> bool {
        match self {
            RelOp::Lt => a < b,
            RelOp::Gt => a > b,
            RelOp::Le => a <= b,
            RelOp::Ge => a >= b,
            RelOp::Eq => a == b,
            RelOp::Tilde => false,
        }
    }
    pub fn text(self) -> &'static str {
        match self {
            RelOp::Eq => "=",
            RelOp::Lt => "<",
            RelOp::Gt => ">",
            RelOp::Le => "<=",
            RelOp::Ge => ">=",
            RelOp::Tilde => "~",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    FuncDef { name: String, name_span: Span, param: String, body: Expr },
    Relation { lhs: Expr, op: RelOp, rhs: Expr },
    Expr(Expr),
}

/// `{a < x < b}`: 2 or 3 terms joined by inequalities.
#[derive(Debug, Clone, PartialEq)]
pub struct Cond {
    pub terms: Vec<Expr>,
    pub ops: Vec<RelOp>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub stmt: Option<Stmt>,
    pub restrictions: Vec<Cond>,
}

pub const RESERVED: &[&str] = &["x", "y", "t", "r", "θ"];

pub fn is_reserved(name: &str) -> bool {
    RESERVED.contains(&name)
}
