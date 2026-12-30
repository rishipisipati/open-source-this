//! Typed access to query parameters; any malformed value is a 400 naming the parameter.

use axum::http::request::Parts;
use chrono::NaiveDate;
use std::collections::HashMap;

use super::Params;
use crate::error::{AppError, AppResult};

pub struct Query(pub HashMap<String, String>);

impl<S: Send + Sync> axum::extract::FromRequestParts<S> for Query {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let Params(m) = Params::from_request_parts(parts, state).await?;
        Ok(Query(m))
    }
}

impl Query {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(String::as_str)
    }

    pub fn bad(&self, name: &str) -> AppError {
        AppError::BadRequest(format!("Invalid value for query parameter `{name}`."))
    }

    pub fn one_of(&self, name: &str, allowed: &[&str], default: &str) -> AppResult<String> {
        match self.get(name) {
            None => Ok(default.to_string()),
            Some(v) if allowed.contains(&v) => Ok(v.to_string()),
            Some(_) => Err(self.bad(name)),
        }
    }

    pub fn int(&self, name: &str, min: i64, max: i64) -> AppResult<Option<i64>> {
        match self.get(name) {
            None => Ok(None),
            Some(v) => v.parse::<i64>().ok().filter(|n| (min..=max).contains(n)).map(Some).ok_or_else(|| self.bad(name)),
        }
    }

    pub fn flag(&self, name: &str) -> AppResult<bool> {
        match self.get(name) {
            None | Some("false") | Some("0") => Ok(false),
            Some("true") | Some("1") => Ok(true),
            Some(_) => Err(self.bad(name)),
        }
    }

    pub fn date(&self, name: &str) -> AppResult<Option<NaiveDate>> {
        match self.get(name) {
            None => Ok(None),
            Some(v) => NaiveDate::parse_from_str(v, "%Y-%m-%d").map(Some).map_err(|_| self.bad(name)),
        }
    }
}
