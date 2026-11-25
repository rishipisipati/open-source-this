//! Small parsing/validation helpers shared by the domain handlers.

use std::collections::HashMap;

use axum::http::Uri;

use crate::domain::windowing::WindowError;
use crate::error::{AppError, AppResult, FieldErrors};

/// Integer query parameter within [min, max]; absent -> None; anything else -> 422 naming the field.
pub fn int(p: &HashMap<String, String>, name: &str, min: i64, max: i64) -> AppResult<Option<i64>> {
    match p.get(name) {
        None => Ok(None),
        Some(v) => v
            .parse::<i64>()
            .ok()
            .filter(|n| (min..=max).contains(n))
            .map(Some)
            .ok_or_else(|| AppError::field(name, format!("Must be an integer from {min} to {max}."))),
    }
}

/// All query pairs, keeping repeats (`?button_id=1&button_id=2`).
pub fn pairs(uri: &Uri) -> AppResult<Vec<(String, String)>> {
    let q = uri.query().unwrap_or("");
    let u: Uri = format!("/?{q}").parse().map_err(|_| AppError::BadRequest("Malformed query string.".into()))?;
    axum::extract::Query::<Vec<(String, String)>>::try_from_uri(&u)
        .map(|axum::extract::Query(v)| v)
        .map_err(|_| AppError::BadRequest("Malformed query string.".into()))
}

/// (field, message) pairs -> 422 (or Ok when empty).
pub fn check(errs: Vec<(String, String)>) -> AppResult<()> {
    let mut f = FieldErrors::new();
    for (k, v) in errs {
        f.add(k, v);
    }
    f.check()
}

/// Trimmed text with a character-length range.
pub fn text(errs: &mut Vec<(String, String)>, field: &str, v: &str, min: usize, max: usize) {
    let n = v.trim().chars().count();
    if n < min || n > max {
        let msg = if min == 0 { format!("At most {max} characters.") } else { format!("Must be {min}-{max} characters.") };
        errs.push((field.into(), msg));
    }
}

pub fn ms(errs: &mut Vec<(String, String)>, field: &str, v: Option<i64>) {
    if v.is_some_and(|v| v < 0) {
        errs.push((field.into(), "Must be 0 or more milliseconds.".into()));
    }
}

pub fn window_err(e: WindowError) -> AppError {
    match e {
        WindowError::Conflict(d) => AppError::conflict("no-room", "No room for this instance", d),
        WindowError::Invalid(f, m) => AppError::field(f, m),
    }
}
