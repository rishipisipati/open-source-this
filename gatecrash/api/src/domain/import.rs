//! Bank file parsing and per-row validation (CSV RFC 4180 with header, or JSON {items:[...]}). Pure.
//! File-level problems (unparseable, no header, 0 or > 2,000 rows) are `FileError`; row problems
//! are collected per row so the preview can show them and the commit can refuse all-or-nothing.

use serde_json::Value;
use std::collections::BTreeMap;

pub const MAX_BYTES: usize = 1_048_576;
pub const MAX_ROWS: usize = 2_000;
pub const MAX_STEM: usize = 240;
pub const MAX_OPTION: usize = 80;
pub const MAX_TOPIC: usize = 60;
pub const MAX_EXPLANATION: usize = 400;
pub const PREVIEW_ROWS: usize = 8;
pub const MAX_LISTED_ERRORS: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Csv,
    Json,
}

impl Format {
    pub fn as_str(self) -> &'static str {
        match self {
            Format::Csv => "csv",
            Format::Json => "json",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileError(pub String);

/// A raw row before validation. `difficulty` keeps its source form.
#[derive(Debug, Clone, Default)]
struct RawRow {
    stem: Option<Value>,
    options: Option<Value>,
    correct: Option<Value>,
    topic: Option<Value>,
    difficulty: Option<Value>,
    explanation: Option<Value>,
    /// Structural problem (wrong column count, not an object).
    shape: Option<String>,
}

/// A valid, normalised row.
#[derive(Debug, Clone, PartialEq)]
pub struct ValidRow {
    pub row: usize,
    pub stem: String,
    pub options: [String; 4],
    /// 0..3 (A..D) in import order.
    pub correct: i16,
    pub topic: Option<String>,
    pub difficulty: f64,
    pub explanation: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowError {
    pub row: usize,
    pub field: &'static str,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct Validation {
    pub format: Format,
    pub total_rows: usize,
    pub valid: Vec<ValidRow>,
    /// Rows with at least one error.
    pub error_rows: usize,
    pub errors: Vec<RowError>,
}

impl Validation {
    pub fn ok(&self) -> bool {
        self.error_rows == 0
    }

    /// Distinct topics among valid rows, most items first (ties by name).
    pub fn topics(&self) -> Vec<(String, i64)> {
        topic_counts(self.valid.iter().filter_map(|r| r.topic.as_deref()))
    }
}

pub fn topic_counts<'a>(topics: impl Iterator<Item = &'a str>) -> Vec<(String, i64)> {
    let mut m: BTreeMap<&str, i64> = BTreeMap::new();
    for t in topics {
        *m.entry(t).or_default() += 1;
    }
    let mut v: Vec<(String, i64)> = m.into_iter().map(|(k, c)| (k.to_string(), c)).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    v
}

pub fn letter(i: i16) -> &'static str {
    ["A", "B", "C", "D"].get(i as usize).copied().unwrap_or("A")
}

/// Parse and validate a whole file.
pub fn validate(format: Format, body: &[u8]) -> Result<Validation, FileError> {
    let text = std::str::from_utf8(body).map_err(|_| FileError("The file is not valid UTF-8 text.".into()))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let raw = match format {
        Format::Csv => csv_rows(text)?,
        Format::Json => json_rows(text)?,
    };
    if raw.is_empty() {
        return Err(FileError("The file has no question rows.".into()));
    }
    if raw.len() > MAX_ROWS {
        return Err(FileError(format!("The file has {} rows; the limit is {MAX_ROWS}.", raw.len())));
    }
    let mut valid = Vec::new();
    let mut errors = Vec::new();
    let mut error_rows = 0;
    for (i, r) in raw.iter().enumerate() {
        match validate_row(i + 1, r) {
            Ok(v) => valid.push(v),
            Err(mut e) => {
                error_rows += 1;
                errors.append(&mut e);
            }
        }
    }
    Ok(Validation { format, total_rows: raw.len(), valid, error_rows, errors })
}

// ------------------------------------------------------------------ CSV

/// RFC 4180 records: quoted fields with "" escapes, CRLF or LF line ends. Blank lines are skipped.
pub fn parse_csv(text: &str) -> Result<Vec<Vec<String>>, FileError> {
    let mut records = Vec::new();
    let mut rec: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut chars = text.chars().peekable();
    let mut in_quotes = false;
    let mut quoted_field = false;
    let mut line = 1usize;
    while let Some(c) = chars.next() {
        if in_quotes {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    field.push('"');
                }
                '"' => in_quotes = false,
                '\n' => {
                    line += 1;
                    field.push(c);
                }
                _ => field.push(c),
            }
            continue;
        }
        match c {
            '"' if field.is_empty() && !quoted_field => {
                in_quotes = true;
                quoted_field = true;
            }
            '"' => return Err(FileError(format!("Line {line}: stray quote inside an unquoted field."))),
            ',' => {
                rec.push(std::mem::take(&mut field));
                quoted_field = false;
            }
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' | '\r' => {
                rec.push(std::mem::take(&mut field));
                quoted_field = false;
                if !(rec.len() == 1 && rec[0].trim().is_empty()) {
                    records.push(std::mem::take(&mut rec));
                }
                rec.clear();
                line += 1;
            }
            _ if quoted_field => {
                if !c.is_whitespace() {
                    return Err(FileError(format!("Line {line}: text after a closing quote.")));
                }
            }
            _ => field.push(c),
        }
    }
    if in_quotes {
        return Err(FileError("The file ends inside a quoted field.".into()));
    }
    if !field.is_empty() || quoted_field || !rec.is_empty() {
        rec.push(field);
        if !(rec.len() == 1 && rec[0].trim().is_empty()) {
            records.push(rec);
        }
    }
    Ok(records)
}

fn csv_rows(text: &str) -> Result<Vec<RawRow>, FileError> {
    let records = parse_csv(text)?;
    let Some((header, rows)) = records.split_first() else {
        return Err(FileError("The file is empty; a header row is required.".into()));
    };
    let names: Vec<String> = header.iter().map(|h| h.trim().to_ascii_lowercase()).collect();
    let col = |n: &str| names.iter().position(|h| h == n);
    let required = ["stem", "option_a", "option_b", "option_c", "option_d", "correct"];
    let missing: Vec<&str> = required.iter().copied().filter(|n| col(n).is_none()).collect();
    if !missing.is_empty() {
        return Err(FileError(format!(
            "Header row is missing column(s): {}. Expected stem, option_a..option_d, correct, topic, difficulty, explanation.",
            missing.join(", ")
        )));
    }
    let opt_cols: Vec<usize> = ["option_a", "option_b", "option_c", "option_d"].iter().filter_map(|n| col(n)).collect();
    let get = |r: &[String], n: &str| col(n).and_then(|i| r.get(i)).map(|s| Value::String(s.clone()));
    Ok(rows
        .iter()
        .map(|r| {
            if r.len() != names.len() {
                return RawRow {
                    shape: Some(format!("expected {} fields, found {}", names.len(), r.len())),
                    ..RawRow::default()
                };
            }
            // Blank option cells are dropped, so "need exactly 4, found 3" names the real problem.
            let opts: Vec<Value> = opt_cols
                .iter()
                .filter_map(|&i| r.get(i))
                .filter(|s| !s.trim().is_empty())
                .map(|s| Value::String(s.clone()))
                .collect();
            RawRow {
                stem: get(r, "stem"),
                options: Some(Value::Array(opts)),
                correct: get(r, "correct"),
                topic: get(r, "topic"),
                difficulty: get(r, "difficulty"),
                explanation: get(r, "explanation"),
                shape: None,
            }
        })
        .collect())
}

// ------------------------------------------------------------------ JSON

fn json_rows(text: &str) -> Result<Vec<RawRow>, FileError> {
    let v: Value = serde_json::from_str(text).map_err(|e| FileError(format!("The file is not valid JSON: {e}.")))?;
    let Some(items) = v.get("items").and_then(Value::as_array) else {
        return Err(FileError("Expected a JSON object with an \"items\" array.".into()));
    };
    Ok(items
        .iter()
        .map(|it| match it.as_object() {
            Some(o) => RawRow {
                stem: o.get("stem").cloned(),
                options: o.get("options").cloned(),
                correct: o.get("correct").cloned(),
                topic: o.get("topic").cloned(),
                difficulty: o.get("difficulty").cloned(),
                explanation: o.get("explanation").cloned(),
                shape: None,
            },
            None => RawRow { shape: Some("each item must be an object".into()), ..RawRow::default() },
        })
        .collect())
}

// ------------------------------------------------------------------ rows

/// Optional text: missing / null / blank -> None; non-string -> error.
fn opt_text(v: &Option<Value>) -> Result<Option<String>, String> {
    match v {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.trim().is_empty() => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.trim().to_string())),
        Some(_) => Err("must be text".into()),
    }
}

fn chars(s: &str) -> usize {
    s.chars().count()
}

fn validate_row(row: usize, r: &RawRow) -> Result<ValidRow, Vec<RowError>> {
    let mut errs = Vec::new();
    let mut err = |field: &'static str, message: String| errs.push(RowError { row, field, message });
    if let Some(m) = &r.shape {
        err("row", m.clone());
        return Err(errs);
    }
    let stem = match opt_text(&r.stem) {
        Ok(Some(s)) if chars(&s) > MAX_STEM => {
            err("stem", format!("at most {MAX_STEM} characters, found {}", chars(&s)));
            None
        }
        Ok(Some(s)) => Some(s),
        Ok(None) => {
            err("stem", "required".into());
            None
        }
        Err(m) => {
            err("stem", m);
            None
        }
    };
    let options = match &r.options {
        Some(Value::Array(a)) => {
            let texts: Vec<Option<String>> = a
                .iter()
                .map(|o| match o {
                    Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
                    Value::Number(n) => Some(n.to_string()),
                    _ => None,
                })
                .collect();
            if texts.iter().any(Option::is_none) {
                err("options", "every option must be non-empty text".into());
                None
            } else {
                let texts: Vec<String> = texts.into_iter().flatten().collect();
                if texts.len() != 4 {
                    err("options", format!("need exactly 4, found {}", texts.len()));
                    None
                } else if let Some(long) = texts.iter().position(|t| chars(t) > MAX_OPTION) {
                    err("options", format!("option {} is longer than {MAX_OPTION} characters", letter(long as i16)));
                    None
                } else if (0..4).any(|i| (i + 1..4).any(|j| texts[i].eq_ignore_ascii_case(&texts[j]))) {
                    err("options", "options must all be different".into());
                    None
                } else {
                    Some([texts[0].clone(), texts[1].clone(), texts[2].clone(), texts[3].clone()])
                }
            }
        }
        None | Some(Value::Null) => {
            err("options", "need exactly 4, found 0".into());
            None
        }
        Some(_) => {
            err("options", "must be a list of 4 texts".into());
            None
        }
    };
    let correct = match opt_text(&r.correct) {
        Ok(Some(s)) => match s.to_ascii_uppercase().as_str() {
            "A" => Some(0),
            "B" => Some(1),
            "C" => Some(2),
            "D" => Some(3),
            _ => {
                err("correct", format!("must be A, B, C or D, found \"{s}\""));
                None
            }
        },
        Ok(None) => {
            err("correct", "required (A, B, C or D)".into());
            None
        }
        Err(_) => {
            err("correct", "must be A, B, C or D".into());
            None
        }
    };
    let topic = match opt_text(&r.topic) {
        Ok(Some(t)) if chars(&t) > MAX_TOPIC => {
            err("topic", format!("at most {MAX_TOPIC} characters"));
            None
        }
        Ok(t) => t,
        Err(m) => {
            err("topic", m);
            None
        }
    };
    let difficulty = match &r.difficulty {
        None | Some(Value::Null) => Some(0.0),
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) => match s.trim().to_ascii_lowercase().as_str() {
            "" | "medium" => Some(0.0),
            "easy" => Some(-1.0),
            "hard" => Some(1.0),
            other => other.parse::<f64>().ok(),
        },
        Some(_) => None,
    };
    let difficulty = match difficulty {
        Some(d) if d.is_finite() && (-3.0..=3.0).contains(&d) => Some(d),
        Some(d) if d.is_finite() => {
            err("difficulty", format!("must be between -3 and 3, found {d}"));
            None
        }
        _ => {
            err("difficulty", "must be a number from -3 to 3, or easy, medium or hard".into());
            None
        }
    };
    let explanation = match opt_text(&r.explanation) {
        Ok(Some(t)) if chars(&t) > MAX_EXPLANATION => {
            err("explanation", format!("at most {MAX_EXPLANATION} characters"));
            None
        }
        Ok(t) => t,
        Err(m) => {
            err("explanation", m);
            None
        }
    };
    match (stem, options, correct, difficulty) {
        (Some(stem), Some(options), Some(correct), Some(difficulty)) if errs.is_empty() => {
            Ok(ValidRow { row, stem, options, correct, topic, difficulty, explanation })
        }
        _ => Err(errs),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "stem,option_a,option_b,option_c,option_d,correct,topic,difficulty,explanation\n";

    #[test]
    fn csv_rfc4180_quotes_newlines_and_crlf() {
        let recs = parse_csv("a,\"b,\"\"c\"\"\",d\r\n\"multi\nline\",x,\r\n\n").expect("parse");
        assert_eq!(recs, vec![vec!["a", "b,\"c\"", "d"], vec!["multi\nline", "x", ""]]);
        assert!(parse_csv("a,\"open").is_err());
        assert!(parse_csv("a,b\"c\n").is_err());
        assert_eq!(parse_csv("x,y").expect("no trailing newline"), vec![vec!["x", "y"]]);
    }

    #[test]
    fn csv_valid_rows_and_normalisation() {
        let body = format!(
            "{HEADER}Which HTTP status means Not Found?,404,401,500,302,a,HTTP,easy,404 means Not Found.\n\
             \"Pick, carefully\",1,2,3,4,D,,1.5,\nQ3,w,x,y,z,B,Misc,,\n"
        );
        let v = validate(Format::Csv, body.as_bytes()).expect("file ok");
        assert!(v.ok(), "{:?}", v.errors);
        assert_eq!(v.total_rows, 3);
        assert_eq!(v.valid[0].correct, 0);
        assert_eq!(v.valid[0].difficulty, -1.0);
        assert_eq!(v.valid[1].stem, "Pick, carefully");
        assert_eq!(v.valid[1].topic, None);
        assert_eq!(v.valid[1].difficulty, 1.5);
        assert_eq!(v.valid[2].difficulty, 0.0);
        assert_eq!(v.topics(), vec![("HTTP".to_string(), 1), ("Misc".to_string(), 1)]);
    }

    #[test]
    fn csv_header_columns_are_case_insensitive_and_order_free() {
        let body = "Correct,STEM,option_d,option_c,option_b,option_a\nC,Q?,d,c,b,a\n";
        let v = validate(Format::Csv, body.as_bytes()).expect("ok");
        assert!(v.ok());
        assert_eq!(v.valid[0].options[0], "a");
        assert_eq!(v.valid[0].correct, 2);
    }

    #[test]
    fn row_errors_are_reported_per_field() {
        let long = "x".repeat(241);
        let body = format!(
            "{HEADER}{long},a,b,c,d,A,,,\nQ,a,b,,d,A,,,\nQ,a,b,c,d,E,,9,\nQ,a,b,c\nQ,a,a,c,d,A,,weird,\n"
        );
        let v = validate(Format::Csv, body.as_bytes()).expect("file ok");
        assert_eq!((v.total_rows, v.error_rows, v.valid.len()), (5, 5, 0));
        let f: Vec<(usize, &str)> = v.errors.iter().map(|e| (e.row, e.field)).collect();
        assert_eq!(
            f,
            vec![(1, "stem"), (2, "options"), (3, "correct"), (3, "difficulty"), (4, "row"), (5, "options"), (5, "difficulty")]
        );
        assert_eq!(v.errors[1].message, "need exactly 4, found 3");
    }

    #[test]
    fn file_level_errors() {
        assert!(validate(Format::Csv, b"").is_err());
        assert!(validate(Format::Csv, b"stem,option_a\nx,y\n").is_err());
        assert!(validate(Format::Csv, HEADER.as_bytes()).is_err());
        assert!(validate(Format::Csv, &[0xff, 0xfe]).is_err());
        let many = format!("{HEADER}{}", "Q,a,b,c,d,A,,,\n".repeat(MAX_ROWS + 1));
        assert!(validate(Format::Csv, many.as_bytes()).is_err());
        assert!(validate(Format::Json, b"{nope").is_err());
        assert!(validate(Format::Json, b"{\"items\": []}").is_err());
        assert!(validate(Format::Json, b"[1,2]").is_err());
    }

    #[test]
    fn json_rows() {
        let body = br#"{"items":[
            {"stem":"Q1","options":["a","b","c","d"],"correct":"B","difficulty":"hard","topic":"T"},
            {"stem":"Q2","options":["a","b","c"],"correct":"A","difficulty":2.5},
            {"stem":5,"options":["a","b","c","d"],"correct":"A","difficulty":-4},
            "nope"
        ]}"#;
        let v = validate(Format::Json, body).expect("file ok");
        assert_eq!((v.total_rows, v.valid.len(), v.error_rows), (4, 1, 3));
        assert_eq!(v.valid[0].difficulty, 1.0);
        assert_eq!(v.valid[0].correct, 1);
        let f: Vec<(usize, &str)> = v.errors.iter().map(|e| (e.row, e.field)).collect();
        assert_eq!(f, vec![(2, "options"), (3, "stem"), (3, "difficulty"), (4, "row")]);
    }
}
