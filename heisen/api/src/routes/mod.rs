//! HTTP handlers, one module per tag of the contract.

pub mod auth;
pub mod health;
pub mod overview;
pub mod policy;
pub mod projects;
pub mod quarantines;
pub mod runs;
pub mod test_cases;

use serde::Serialize;
use sqlx::PgExecutor;

use crate::error::{ApiError, ApiResult};

/// Resolve a project slug to its id (404 when unknown).
pub async fn project_id<'e>(db: impl PgExecutor<'e>, slug: &str) -> ApiResult<i32> {
    sqlx::query_scalar!("SELECT id FROM projects WHERE slug = $1", slug)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| ApiError::not_found(format!("No project with slug \"{slug}\".")))
}

#[derive(Debug, Serialize, Clone)]
pub struct UserRef {
    pub id: i64,
    pub display_name: String,
}

impl UserRef {
    pub fn from_parts(id: Option<i64>, display_name: Option<String>) -> Option<Self> {
        Some(Self {
            id: id?,
            display_name: display_name?,
        })
    }
}

/// `next_offset` for paged lists.
pub fn next_offset(offset: i64, returned: usize, matched: i64) -> Option<i64> {
    let end = offset + i64::try_from(returned).unwrap_or(0);
    (returned > 0 && end < matched).then_some(end)
}
