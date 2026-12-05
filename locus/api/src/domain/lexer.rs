//! Tokens with UTF-16 spans. Greedy for builtins/constants/`theta`, otherwise one letter
//! (+ optional subscript) per identifier, so `xy` = x·y.

use super::ast::{Constant, Func, Span, FUNC_NAMES};
use super::EngineError;

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Num(f64),
    Ident(String),
    Func(Func),
    Const(Constant),
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    LParen,
    RParen,
    LBrace,
    RBrace,
    Comma,
    Eq,
    Lt,
    Gt,
    Le,
    Ge,
    Tilde,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub tok: Tok,
    pub span: Span,
}

pub fn utf16_len(s: &str) -> u32 {
    s.encode_utf16().count() as u32
}

pub fn lex(text: &str) -> Result<Vec<Token>, EngineError> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    // UTF-16 offset of each char index (and of the end).
    let mut off = Vec::with_capacity(chars.len() + 1);
    let mut acc = 0u32;
    for (_, c) in &chars {
        off.push(acc);
        acc += c.len_utf16() as u32;
    }
    off.push(acc);
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let (byte, c) = chars[i];
        let start = off[i];
        let single = |t: Tok| Token { tok: t, span: Span::new(start, off[i + 1]) };
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c.is_ascii_digit() || (c == '.' && chars.get(i + 1).is_some_and(|(_, d)| d.is_ascii_digit())) {
            let mut j = i;
            let mut seen_dot = false;
            while j < chars.len() {
                let d = chars[j].1;
                if d.is_ascii_digit() {
                    j += 1;
                } else if d == '.' && !seen_dot {
                    seen_dot = true;
                    j += 1;
                } else {
                    break;
                }
            }
            let end_byte = chars.get(j).map_or(text.len(), |(b, _)| *b);
            let s = &text[byte..end_byte];
            let v: f64 = s.trim_end_matches('.').parse().map_err(|_| {
                EngineError::syntax(Span::new(start, off[j]), "This number is not valid.", None, None)
            })?;
            out.push(Token { tok: Tok::Num(v), span: Span::new(start, off[j]) });
            i = j;
            continue;
        }
        if c.is_ascii_alphabetic() {
            let rest = &text[byte..];
            if let Some((name, f)) = FUNC_NAMES.iter().find(|(n, _)| rest.starts_with(n)) {
                let n = name.len();
                out.push(Token { tok: Tok::Func(*f), span: Span::new(start, off[i + n]) });
                i += n;
                continue;
            }
            if rest.starts_with("theta") {
                out.push(Token { tok: Tok::Ident("θ".into()), span: Span::new(start, off[i + 5]) });
                i += 5;
                continue;
            }
            if rest.starts_with("pi") {
                out.push(Token { tok: Tok::Const(Constant::Pi), span: Span::new(start, off[i + 2]) });
                i += 2;
                continue;
            }
            if c == 'e' {
                out.push(single(Tok::Const(Constant::E)));
                i += 1;
                continue;
            }
            // letter [ [_] digit [digit] ]
            let mut j = i + 1;
            let mut name = c.to_string();
            let underscore = chars.get(j).is_some_and(|(_, d)| *d == '_');
            if underscore {
                j += 1;
            }
            let digits_start = j;
            while j < chars.len() && j - digits_start < 2 && chars[j].1.is_ascii_digit() {
                name.push(chars[j].1);
                j += 1;
            }
            if underscore && j == digits_start {
                return Err(EngineError::syntax(
                    Span::new(start, off[j]),
                    "A subscript needs a digit after \"_\".",
                    Some("Write a subscript like x_1, or remove the underscore."),
                    Some((Span::new(off[i + 1], off[j]), String::new())),
                ));
            }
            out.push(Token { tok: Tok::Ident(name), span: Span::new(start, off[j]) });
            i = j;
            continue;
        }
        let two = chars.get(i + 1).map(|(_, d)| *d);
        let tok = match c {
            '+' => Tok::Plus,
            '-' | '−' => Tok::Minus,
            '*' | '·' | '×' => Tok::Star,
            '/' | '÷' => Tok::Slash,
            '^' => Tok::Caret,
            '(' => Tok::LParen,
            ')' => Tok::RParen,
            '{' => Tok::LBrace,
            '}' => Tok::RBrace,
            ',' => Tok::Comma,
            '~' => Tok::Tilde,
            '≤' => Tok::Le,
            '≥' => Tok::Ge,
            'π' => Tok::Const(Constant::Pi),
            'θ' => Tok::Ident("θ".into()),
            '=' if two == Some('=') => {
                return Err(EngineError::syntax(
                    Span::new(start, off[i + 2]),
                    "Use a single \"=\".",
                    Some("Equations use one \"=\"."),
                    Some((Span::new(start, off[i + 2]), "=".into())),
                ))
            }
            '=' => Tok::Eq,
            '<' | '>' => {
                let le = two == Some('=');
                let t = match (c, le) {
                    ('<', true) => Tok::Le,
                    ('<', false) => Tok::Lt,
                    (_, true) => Tok::Ge,
                    _ => Tok::Gt,
                };
                if le {
                    out.push(Token { tok: t, span: Span::new(start, off[i + 2]) });
                    i += 2;
                    continue;
                }
                t
            }
            '|' => {
                return Err(EngineError::syntax(
                    Span::new(start, off[i + 1]),
                    "Absolute value bars are not supported.",
                    Some("Use abs(…) for absolute value."),
                    None,
                ))
            }
            '[' | ']' => {
                return Err(EngineError::syntax(
                    Span::new(start, off[i + 1]),
                    "Square brackets are not supported.",
                    Some("Use round brackets ( ) for grouping."),
                    Some((Span::new(start, off[i + 1]), if c == '[' { "(".into() } else { ")".into() })),
                ))
            }
            _ => {
                return Err(EngineError::syntax(
                    Span::new(start, off[i + 1]),
                    &format!("\"{c}\" is not part of the math language."),
                    Some("Remove it, or press Tab to apply the fix."),
                    Some((Span::new(start, off[i + 1]), String::new())),
                ))
            }
        };
        out.push(single(tok));
        i += 1;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toks(s: &str) -> Vec<Tok> {
        lex(s).unwrap().into_iter().map(|t| t.tok).collect()
    }

    #[test]
    fn greedy_builtins_and_single_letters() {
        assert_eq!(toks("xy"), vec![Tok::Ident("x".into()), Tok::Ident("y".into())]);
        assert_eq!(toks("sinx"), vec![Tok::Func(Func::Sin), Tok::Ident("x".into())]);
        assert_eq!(toks("sinh"), vec![Tok::Func(Func::Sinh)]);
        assert_eq!(toks("y_2 x12"), vec![Tok::Ident("y2".into()), Tok::Ident("x12".into())]);
        assert_eq!(toks("2pi"), vec![Tok::Num(2.0), Tok::Const(Constant::Pi)]);
        assert_eq!(toks("θ theta"), vec![Tok::Ident("θ".into()), Tok::Ident("θ".into())]);
        assert_eq!(toks(".5<=3"), vec![Tok::Num(0.5), Tok::Le, Tok::Num(3.0)]);
    }

    #[test]
    fn utf16_spans() {
        let t = lex("π+θ·𝑥").err().unwrap();
        // 𝑥 (U+1D465) is outside the BMP: two UTF-16 units starting at offset 4.
        assert_eq!((t.span.start, t.span.end), (4, 6));
        let ok = lex("π + x").unwrap();
        assert_eq!(ok[2].span, Span::new(4, 5));
    }
}
