//! The same tiny, side-effect-free expression language as `web/src/lib/expr.ts`.

use serde_json::{Number, Value};

use crate::model::Vars;

#[derive(Debug, thiserror::Error, PartialEq)]
#[error("{0}")]
pub struct ExprError(pub String);

fn err<T>(msg: impl Into<String>) -> Result<T, ExprError> {
    Err(ExprError(msg.into()))
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
    Id(String),
    Op(&'static str),
    Eof,
}

const OPS: [&str; 15] = [
    "&&", "||", "==", "!=", "<=", ">=", "<", ">", "+", "-", "*", "/", "!", "(", ")",
];

fn tokenize(src: &str) -> Result<Vec<Tok>, ExprError> {
    let chars: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        let next_digit = chars.get(i + 1).is_some_and(|d| d.is_ascii_digit());
        if c.is_ascii_digit() || (c == '.' && next_digit) {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let s: String = chars[start..i].iter().collect();
            match s.parse::<f64>() {
                Ok(n) => out.push(Tok::Num(n)),
                Err(_) => return err(format!("Bad number \"{s}\"")),
            }
            continue;
        }
        if c == '"' || c == '\'' {
            let mut j = i + 1;
            let mut s = String::new();
            while j < chars.len() && chars[j] != c {
                if chars[j] == '\\' && j + 1 < chars.len() {
                    j += 1;
                }
                s.push(chars[j]);
                j += 1;
            }
            if j >= chars.len() {
                return err("Unterminated string");
            }
            out.push(Tok::Str(s));
            i = j + 1;
            continue;
        }
        if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            out.push(Tok::Id(chars[start..i].iter().collect()));
            continue;
        }
        let rest: String = chars[i..].iter().take(2).collect();
        match OPS.iter().find(|op| rest.starts_with(**op)) {
            Some(op) => {
                out.push(Tok::Op(op));
                i += op.chars().count();
            }
            None => return err(format!("Unexpected \"{c}\"")),
        }
    }
    out.push(Tok::Eof);
    Ok(out)
}

#[derive(Debug, Clone)]
pub enum Ast {
    Lit(Value),
    Var(String),
    Un(&'static str, Box<Ast>),
    Bin(&'static str, Box<Ast>, Box<Ast>),
}

fn prec(op: &str) -> Option<u8> {
    Some(match op {
        "||" => 1,
        "&&" => 2,
        "==" | "!=" => 3,
        "<" | "<=" | ">" | ">=" => 4,
        "+" | "-" => 5,
        "*" | "/" => 6,
        _ => return None,
    })
}

struct Parser {
    toks: Vec<Tok>,
    p: usize,
}

impl Parser {
    fn next(&mut self) -> Tok {
        let t = self.toks[self.p].clone();
        if self.p < self.toks.len() - 1 {
            self.p += 1;
        }
        t
    }
    fn peek(&self) -> &Tok {
        &self.toks[self.p]
    }
    fn primary(&mut self) -> Result<Ast, ExprError> {
        match self.next() {
            Tok::Num(n) => Ok(Ast::Lit(num_value(n))),
            Tok::Str(s) => Ok(Ast::Lit(Value::String(s))),
            Tok::Id(id) => Ok(match id.as_str() {
                "true" => Ast::Lit(Value::Bool(true)),
                "false" => Ast::Lit(Value::Bool(false)),
                "null" => Ast::Lit(Value::Null),
                _ => Ast::Var(id),
            }),
            Tok::Op("(") => {
                let e = self.expr(0)?;
                match self.next() {
                    Tok::Op(")") => Ok(e),
                    _ => err("Expected \")\""),
                }
            }
            Tok::Op(op @ ("!" | "-")) => Ok(Ast::Un(op, Box::new(self.primary()?))),
            Tok::Eof => err("Unexpected end of expression"),
            Tok::Op(op) => err(format!("Unexpected \"{op}\"")),
        }
    }
    fn expr(&mut self, min: u8) -> Result<Ast, ExprError> {
        let mut left = self.primary()?;
        while let Tok::Op(op) = *self.peek() {
            let Some(p) = prec(op) else { break };
            if p <= min {
                break;
            }
            self.next();
            let right = self.expr(p)?;
            left = Ast::Bin(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }
}

pub fn parse(src: &str) -> Result<Ast, ExprError> {
    if src.trim().is_empty() {
        return err("Empty expression");
    }
    let mut p = Parser {
        toks: tokenize(src)?,
        p: 0,
    };
    let ast = p.expr(0)?;
    if *p.peek() != Tok::Eof {
        return err("Unexpected trailing input");
    }
    Ok(ast)
}

/// Integers stay integers on the wire so `1850` doesn't become `1850.0`.
fn num_value(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() < 9.0e15 {
        Value::Number(Number::from(n as i64))
    } else {
        Number::from_f64(n)
            .map(Value::Number)
            .unwrap_or(Value::Null)
    }
}

pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

fn num(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(0.0),
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::String(s) => s.trim().parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

fn eq(a: &Value, b: &Value) -> bool {
    if a.is_number() || b.is_number() {
        if a.is_null() || b.is_null() {
            return a == b;
        }
        return num(a) == num(b);
    }
    a == b
}

fn as_text(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Number(n) => {
            let f = n.as_f64().unwrap_or(0.0);
            if f.fract() == 0.0 {
                format!("{}", f as i64)
            } else {
                f.to_string()
            }
        }
        other => other.to_string(),
    }
}

fn cmp(op: &str, l: &Value, r: &Value) -> bool {
    if let (Value::String(a), Value::String(b)) = (l, r) {
        return match op {
            "<" => a < b,
            "<=" => a <= b,
            ">" => a > b,
            _ => a >= b,
        };
    }
    let (a, b) = (num(l), num(r));
    match op {
        "<" => a < b,
        "<=" => a <= b,
        ">" => a > b,
        _ => a >= b,
    }
}

pub fn evaluate(ast: &Ast, vars: &Vars) -> Result<Value, ExprError> {
    Ok(match ast {
        Ast::Lit(v) => v.clone(),
        Ast::Var(name) => vars.get(name).cloned().unwrap_or(Value::Null),
        Ast::Un(op, e) => {
            let v = evaluate(e, vars)?;
            if *op == "!" {
                Value::Bool(!truthy(&v))
            } else {
                num_value(-num(&v))
            }
        }
        Ast::Bin("&&", l, r) => {
            let lv = evaluate(l, vars)?;
            if truthy(&lv) {
                evaluate(r, vars)?
            } else {
                lv
            }
        }
        Ast::Bin("||", l, r) => {
            let lv = evaluate(l, vars)?;
            if truthy(&lv) {
                lv
            } else {
                evaluate(r, vars)?
            }
        }
        Ast::Bin(op, l, r) => {
            let lv = evaluate(l, vars)?;
            let rv = evaluate(r, vars)?;
            match *op {
                "+" if lv.is_string() || rv.is_string() => {
                    Value::String(as_text(&lv) + &as_text(&rv))
                }
                "+" => num_value(num(&lv) + num(&rv)),
                "-" => num_value(num(&lv) - num(&rv)),
                "*" => num_value(num(&lv) * num(&rv)),
                "/" => {
                    if num(&rv) == 0.0 {
                        return err("Division by zero");
                    }
                    num_value(num(&lv) / num(&rv))
                }
                "==" => Value::Bool(eq(&lv, &rv)),
                "!=" => Value::Bool(!eq(&lv, &rv)),
                "<" | "<=" | ">" | ">=" => Value::Bool(cmp(op, &lv, &rv)),
                other => return err(format!("Unknown operator {other}")),
            }
        }
    })
}

pub fn eval(src: &str, vars: &Vars) -> Result<Value, ExprError> {
    evaluate(&parse(src)?, vars)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn vars(v: Value) -> Vars {
        v.as_object().cloned().unwrap()
    }

    #[test]
    fn arithmetic_and_precedence() {
        let v = Vars::new();
        assert_eq!(eval("1 + 2 * 3", &v).unwrap(), json!(7));
        assert_eq!(eval("(1 + 2) * 3", &v).unwrap(), json!(9));
        assert_eq!(eval("7 / 2", &v).unwrap(), json!(3.5));
        assert_eq!(eval("-4 + 1", &v).unwrap(), json!(-3));
    }

    #[test]
    fn comparisons_and_logic() {
        let v = vars(json!({"amount": 1850, "sso": false, "seats": 120}));
        assert_eq!(eval("amount > 1000", &v).unwrap(), json!(true));
        assert_eq!(eval("seats >= 100 || sso", &v).unwrap(), json!(true));
        assert_eq!(eval("!sso && amount != 0", &v).unwrap(), json!(true));
        assert_eq!(eval("missing == null", &v).unwrap(), json!(true));
    }

    #[test]
    fn strings() {
        let v = vars(json!({"name": "Ada", "n": 3}));
        assert_eq!(eval("\"Hi \" + name", &v).unwrap(), json!("Hi Ada"));
        assert_eq!(eval("'n=' + n", &v).unwrap(), json!("n=3"));
        assert_eq!(eval("name == 'Ada'", &v).unwrap(), json!(true));
    }

    #[test]
    fn errors() {
        assert!(parse("1 +").is_err());
        assert!(parse("(1").is_err());
        assert!(parse("a b").is_err());
        assert!(parse("").is_err());
        assert!(parse("x.y").is_err());
        assert_eq!(
            eval("1/0", &Vars::new()),
            Err(ExprError("Division by zero".into()))
        );
    }
}
