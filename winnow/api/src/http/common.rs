//! Shared handler helpers: active matter, roles, paging params, audit, and SQL JSON fragments
//! (response objects are assembled in SQL with json_build_object; tests validate them against
//! openapi.yaml).

use serde_json::Value;
use sqlx::PgExecutor;

use crate::error::{AppError, AppResult};
use crate::http::AppState;

/// CodeSummary for codes alias `c` (LEFT JOINed on the primary document).
pub const CODE_SUMMARY: &str = "json_build_object('status', CASE WHEN c.responsive IS NULL THEN 'uncoded' WHEN c.responsive THEN 'responsive' ELSE 'not_responsive' END, \
    'responsive', c.responsive, 'privileged', c.privileged, 'hot', COALESCE(c.hot, false), 'tags', COALESCE(c.tags, '{}'::text[]))";

/// Full Codes object for codes alias `c` and coder alias `cu` (users).
pub const CODES_FULL: &str = "json_build_object('status', CASE WHEN c.responsive IS NULL THEN 'uncoded' WHEN c.responsive THEN 'responsive' ELSE 'not_responsive' END, \
    'responsive', c.responsive, 'privileged', c.privileged, 'hot', COALESCE(c.hot, false), 'tags', COALESCE(c.tags, '{}'::text[]), \
    'note', COALESCE(c.note, ''), 'coded_by', CASE WHEN cu.id IS NULL THEN NULL ELSE json_build_object('id', cu.id, 'name', cu.name) END, \
    'coded_by_demo', COALESCE(c.coded_by_demo, false), 'coded_at', c.coded_at, 'version', COALESCE(c.version, 0))";

/// Address-or-null of the sender of documents alias `d`.
pub const FROM_ADDR: &str = "CASE WHEN d.from_addr IS NULL THEN NULL ELSE json_build_object('name', d.from_name, 'addr', d.from_addr) END";

/// Address list for an address array expression; names resolved from the matter's custodians.
pub fn addr_list(col: &str) -> String {
    format!(
        "(SELECT COALESCE(json_agg(json_build_object('name', (SELECT cx.name FROM custodians cx WHERE cx.matter_id = d.matter_id AND cx.email = a.e), 'addr', a.e) ORDER BY a.o), '[]'::json) \
          FROM unnest({col}) WITH ORDINALITY AS a(e, o))"
    )
}

#[derive(Debug, Clone, Copy)]
pub struct Ctx {
    pub id: i64,
    pub is_demo: bool,
    pub run: Option<i64>,
}

/// The active matter (WINNOW_ACTIVE_MATTER or lowest id).
pub async fn matter(st: &AppState) -> AppResult<Ctx> {
    let row: Option<(i64, bool, Option<i64>)> = sqlx::query_as(
        "SELECT id, is_demo, current_model_run_id FROM matters WHERE ($1::int8 IS NULL OR id = $1) ORDER BY id LIMIT 1",
    )
    .bind(st.cfg.active_matter)
    .fetch_optional(&st.pool)
    .await?;
    let (id, is_demo, run) =
        row.ok_or_else(|| AppError::NotFound("No matter has been ingested yet.".into()))?;
    Ok(Ctx { id, is_demo, run })
}

pub async fn require_admin(st: &AppState, user_id: i64) -> AppResult<()> {
    let role: Option<String> = sqlx::query_scalar("SELECT role FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_optional(&st.pool)
        .await?;
    if role.as_deref() == Some("admin") {
        Ok(())
    } else {
        Err(AppError::Forbidden("Only an admin can do this.".into()))
    }
}

pub fn limit(p: &std::collections::HashMap<String, String>) -> AppResult<i64> {
    match p.get("limit") {
        None => Ok(50),
        Some(v) => v
            .parse::<i64>()
            .ok()
            .filter(|n| (1..=200).contains(n))
            .ok_or_else(|| AppError::field("limit", "Must be an integer from 1 to 200.")),
    }
}

/// Keyset cursor: an opaque "k<number>" token.
pub fn cursor(p: &std::collections::HashMap<String, String>) -> AppResult<Option<i64>> {
    match p.get("cursor").filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(c) => c
            .strip_prefix('k')
            .and_then(|n| n.parse::<i64>().ok())
            .map(Some)
            .ok_or_else(|| AppError::field("cursor", "Invalid cursor.")),
    }
}

pub fn next_cursor(last: Option<i64>, more: bool) -> Value {
    match (last, more) {
        (Some(l), true) => Value::String(format!("k{l}")),
        _ => Value::Null,
    }
}

pub fn id_param(
    p: &std::collections::HashMap<String, String>,
    name: &str,
) -> AppResult<Option<i64>> {
    match p.get(name).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(v) => v
            .parse::<i64>()
            .ok()
            .filter(|n| *n >= 1)
            .map(Some)
            .ok_or_else(|| AppError::field(name, "Must be a positive integer id.")),
    }
}

pub fn bool_param(
    p: &std::collections::HashMap<String, String>,
    name: &str,
) -> AppResult<Option<bool>> {
    match p.get(name).map(String::as_str) {
        None | Some("") => Ok(None),
        Some("true" | "1") => Ok(Some(true)),
        Some("false" | "0") => Ok(Some(false)),
        Some(_) => Err(AppError::field(name, "Must be true or false.")),
    }
}

#[allow(clippy::too_many_arguments)]
pub async fn audit(
    db: impl PgExecutor<'_>,
    matter_id: i64,
    user_id: Option<i64>,
    actor: &str,
    action: &str,
    target_kind: Option<&str>,
    target_id: Option<i64>,
    detail: Value,
) -> AppResult<()> {
    sqlx::query("INSERT INTO audit_log (matter_id, user_id, actor, action, target_kind, target_id, detail) VALUES ($1, $2, $3, $4, $5, $6, $7)")
        .bind(matter_id)
        .bind(user_id)
        .bind(actor)
        .bind(action)
        .bind(target_kind)
        .bind(target_id)
        .bind(detail)
        .execute(db)
        .await?;
    Ok(())
}

/// Resolve a document of the active matter to (id, primary id); 404 otherwise.
pub async fn doc_primary(db: impl PgExecutor<'_>, matter_id: i64, doc_id: i64) -> AppResult<i64> {
    let p: Option<i64> = sqlx::query_scalar(
        "SELECT g.primary_document_id FROM documents d JOIN dup_groups g ON g.id = d.dup_group_id WHERE d.id = $1 AND d.matter_id = $2",
    )
    .bind(doc_id)
    .bind(matter_id)
    .fetch_optional(db)
    .await?;
    p.ok_or_else(|| AppError::NotFound(format!("Document {doc_id} does not exist.")))
}
