//! Message templates: text with `{{ var }}` and `{{ var | default: "x" }}` (also `upcase`,
//! `downcase`, `capitalize`). Parse errors and render errors carry 1-based line/column.

use serde::Serialize;

use super::Profile;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TplError {
    pub line: i64,
    pub column: i64,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq)]
enum Filter {
    Default(String),
    Upcase,
    Downcase,
    Capitalize,
}

#[derive(Debug, Clone, PartialEq)]
enum Part {
    Text(String),
    Var { name: String, filters: Vec<Filter>, line: i64, column: i64 },
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Parsed {
    parts: Vec<Part>,
}

/// Variables every profile can supply (hot columns); other names are looked up in attributes.
pub const KNOWN_VARS: [&str; 8] = ["first_name", "last_name", "name", "email", "phone", "external_id", "timezone", "signed_up_at"];

fn pos(src: &str, byte: usize) -> (i64, i64) {
    let before = &src[..byte.min(src.len())];
    let line = before.matches('\n').count() + 1;
    let col = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
    (i64::try_from(line).unwrap_or(i64::MAX), i64::try_from(col).unwrap_or(i64::MAX))
}

fn err(src: &str, byte: usize, msg: impl Into<String>) -> TplError {
    let (line, column) = pos(src, byte);
    TplError { line, column, message: msg.into() }
}

fn valid_var(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty() && b.len() <= 64 && (b[0].is_ascii_alphabetic() || b[0] == b'_') && b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_')
}

/// Parse a template. All syntax errors are reported (not just the first).
pub fn parse(src: &str) -> Result<Parsed, Vec<TplError>> {
    let mut parts = Vec::new();
    let mut errors = Vec::new();
    let mut rest = 0usize;
    while rest < src.len() {
        let Some(open_rel) = src[rest..].find("{{") else {
            if let Some(stray) = src[rest..].find("}}") {
                errors.push(err(src, rest + stray, "unexpected '}}' without an opening '{{'"));
            }
            parts.push(Part::Text(src[rest..].to_string()));
            break;
        };
        let open = rest + open_rel;
        if let Some(stray) = src[rest..open].find("}}") {
            errors.push(err(src, rest + stray, "unexpected '}}' without an opening '{{'"));
        }
        if open > rest {
            parts.push(Part::Text(src[rest..open].to_string()));
        }
        let inner_start = open + 2;
        let Some(close_rel) = src[inner_start..].find("}}") else {
            errors.push(err(src, open, "unclosed '{{': add '}}'"));
            break;
        };
        let close = inner_start + close_rel;
        let inner = &src[inner_start..close];
        if let Some(nested) = inner.find("{{") {
            errors.push(err(src, inner_start + nested, "'{{' inside a tag; close the previous one first"));
        }
        match parse_tag(src, inner_start, inner) {
            Ok(p) => parts.push(p),
            Err(e) => errors.push(e),
        }
        rest = close + 2;
    }
    if errors.is_empty() {
        Ok(Parsed { parts })
    } else {
        Err(errors)
    }
}

fn parse_tag(src: &str, start: usize, inner: &str) -> Result<Part, TplError> {
    let mut segs = inner.split('|');
    let head = segs.next().unwrap_or("");
    let name = head.trim();
    let name_off = start + (head.len() - head.trim_start().len());
    let (line, column) = pos(src, name_off);
    if name.is_empty() {
        return Err(err(src, start, "empty tag: write a variable name, e.g. {{ first_name }}"));
    }
    if !valid_var(name) {
        return Err(err(src, name_off, format!("'{name}' is not a valid variable name")));
    }
    let mut filters = Vec::new();
    let mut off = start + head.len() + 1;
    for seg in segs {
        let f = seg.trim();
        let f_off = off + (seg.len() - seg.trim_start().len());
        let (fname, arg) = match f.split_once(':') {
            Some((n, a)) => (n.trim(), Some(a.trim())),
            None => (f, None),
        };
        let filter = match (fname, arg) {
            ("default", Some(a)) => {
                let lit = a
                    .strip_prefix('"')
                    .and_then(|x| x.strip_suffix('"'))
                    .or_else(|| a.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')))
                    .filter(|x| !x.contains('"'));
                match lit {
                    Some(l) => Filter::Default(l.to_string()),
                    None => return Err(err(src, f_off, "default needs a quoted value, e.g. default: \"there\"")),
                }
            }
            ("default", None) => return Err(err(src, f_off, "default needs a value, e.g. default: \"there\"")),
            ("upcase", None) => Filter::Upcase,
            ("downcase", None) => Filter::Downcase,
            ("capitalize", None) => Filter::Capitalize,
            ("", _) => return Err(err(src, f_off, "empty filter after '|'")),
            (other, _) => return Err(err(src, f_off, format!("unknown filter '{other}'"))),
        };
        filters.push(filter);
        off += seg.len() + 1;
    }
    Ok(Part::Var { name: name.to_string(), filters, line, column })
}

fn value_text(p: &Profile, name: &str) -> Option<String> {
    p.lookup(name).map(|v| match v {
        serde_json::Value::String(s) => s,
        other => other.to_string(),
    })
}

/// Render against a profile. A variable with no value and no `default` is an error.
pub fn render(t: &Parsed, p: &Profile) -> Result<String, Vec<TplError>> {
    let mut out = String::new();
    let mut errors = Vec::new();
    for part in &t.parts {
        match part {
            Part::Text(s) => out.push_str(s),
            Part::Var { name, filters, line, column } => {
                let mut v = value_text(p, name).filter(|s| !s.is_empty());
                for f in filters {
                    v = match (f, v) {
                        (Filter::Default(d), None) => Some(d.clone()),
                        (Filter::Default(_), some) => some,
                        (Filter::Upcase, Some(s)) => Some(s.to_uppercase()),
                        (Filter::Downcase, Some(s)) => Some(s.to_lowercase()),
                        (Filter::Capitalize, Some(s)) => {
                            let mut c = s.chars();
                            Some(c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default())
                        }
                        (_, None) => None,
                    };
                }
                match v {
                    Some(s) => out.push_str(&s),
                    None => {
                        let known = KNOWN_VARS.contains(&name.as_str()) || p.attributes.contains_key(name.as_str());
                        let message = if known {
                            format!("'{name}' is empty for this profile; add | default: \"...\"")
                        } else {
                            format!("unknown variable '{name}'")
                        };
                        errors.push(TplError { line: *line, column: *column, message });
                    }
                }
            }
        }
    }
    if errors.is_empty() {
        Ok(out)
    } else {
        Err(errors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ada() -> Profile {
        let mut p = Profile { id: 1, external_id: "u1".into(), first_name: Some("ada".into()), ..Default::default() };
        p.attributes.insert("plan".into(), serde_json::json!("pro"));
        p
    }

    #[test]
    fn renders_vars_defaults_and_filters() {
        let t = parse("Hi {{ first_name | capitalize }}, plan {{plan|upcase}}! {{ last_name | default: \"friend\" }}").unwrap_or_default();
        assert_eq!(render(&t, &ada()), Ok("Hi Ada, plan PRO! friend".into()));
        let anon = Profile { external_id: "x".into(), ..Default::default() };
        let t = parse("Hello {{ first_name | default: 'there' }}").unwrap_or_default();
        assert_eq!(render(&t, &anon), Ok("Hello there".into()));
    }

    #[test]
    fn parse_errors_have_positions() {
        let e = parse("Hi\n  {{ first_name | shout }}").err().unwrap_or_default();
        assert_eq!((e[0].line, e[0].column), (2, 19));
        assert!(e[0].message.contains("unknown filter 'shout'"));
        let e = parse("ok {{ name").err().unwrap_or_default();
        assert_eq!((e[0].line, e[0].column, e[0].message.contains("unclosed")), (1, 4, true));
        let e = parse("{{ }} and {{ 9x }} and {{ a | default }}").err().unwrap_or_default();
        assert_eq!(e.len(), 3);
        assert!(parse("plain }} text").is_err());
    }

    #[test]
    fn render_errors_name_the_variable() {
        let t = parse("Hi {{ frist_name }}").unwrap_or_default();
        let e = render(&t, &ada()).err().unwrap_or_default();
        assert_eq!((e[0].line, e[0].column), (1, 7));
        assert_eq!(e[0].message, "unknown variable 'frist_name'");
        let t = parse("{{ last_name }}").unwrap_or_default();
        assert!(render(&t, &ada()).err().unwrap_or_default()[0].message.contains("empty for this profile"));
    }
}
