//! Privilege queue and privilege log (JSON + CSV export).

use axum::extract::{Path, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::domain::bates::csv_row;
use crate::error::{AppError, AppResult, FieldErrors};
use crate::http::auth::CurrentUser;
use crate::http::common::{self, audit, matter, CODE_SUMMARY, FROM_ADDR};
use crate::http::{path_id, ApiJson, AppState, Params};

pub async fn documents(
    State(st): State<AppState>,
    _me: CurrentUser,
    Params(p): Params,
) -> AppResult<Json<Value>> {
    let (limit, cur) = (common::limit(&p)?, common::cursor(&p)?);
    let confirmed = match p.get("status").map(String::as_str) {
        None | Some("") | Some("suggested") => false,
        Some("confirmed") => true,
        Some(_) => return Err(AppError::field("status", "Must be suggested or confirmed.")),
    };
    let ctx = matter(&st).await?;
    let cond = if confirmed {
        "c.privileged IS NOT NULL"
    } else {
        "c.document_id IS NULL AND EXISTS (SELECT 1 FROM privilege_hits h WHERE h.document_id = d.id)"
    };
    let total: i64 = sqlx::query_scalar(&format!(
        "SELECT COUNT(*) FROM documents d LEFT JOIN codes c ON c.document_id = d.id WHERE d.matter_id = $1 AND d.is_primary AND {cond}"
    ))
    .bind(ctx.id)
    .fetch_one(&st.pool)
    .await?;
    let rows: Vec<(i64, Value)> = sqlx::query_as(&format!(
        "SELECT d.id, json_build_object('doc_id', d.id, 'date', d.sent_at, 'from', {FROM_ADDR}, \
           'subject', CASE WHEN d.kind = 'attachment' THEN COALESCE(d.filename, '') ELSE d.subject END, \
           'rules', ARRAY(SELECT DISTINCT h.rule FROM privilege_hits h WHERE h.document_id = d.id ORDER BY 1), 'codes', {CODE_SUMMARY}) \
         FROM documents d LEFT JOIN codes c ON c.document_id = d.id WHERE d.matter_id = $1 AND d.is_primary AND {cond} AND d.id > $2 ORDER BY d.id LIMIT $3"
    ))
    .bind(ctx.id)
    .bind(cur.unwrap_or(0))
    .bind(limit + 1)
    .fetch_all(&st.pool)
    .await?;
    let more = rows.len() as i64 > limit;
    let page: Vec<&(i64, Value)> = rows.iter().take(limit as usize).collect();
    Ok(Json(json!({
        "total": total,
        "items": page.iter().map(|r| r.1.clone()).collect::<Vec<_>>(),
        "next_cursor": common::next_cursor(page.last().map(|r| r.0), more),
    })))
}

const LINE_JSON: &str = "json_build_object('document_id', l.document_id, 'date', d.sent_at, \
    'author', CASE WHEN d.from_addr IS NULL THEN '' WHEN COALESCE(d.from_name, '') = '' THEN d.from_addr ELSE d.from_name || ' <' || d.from_addr || '>' END, \
    'recipients', to_json(d.to_addrs || d.cc_addrs || d.bcc_addrs), 'subject', CASE WHEN d.kind = 'attachment' THEN COALESCE(d.filename, '') ELSE d.subject END, \
    'basis', l.basis, 'description', l.description, 'version', l.version, 'updated_at', l.updated_at)";

/// All log lines of a matter (JSON objects) by date.
pub async fn lines(
    db: impl sqlx::PgExecutor<'_>,
    matter_id: i64,
    only: Option<&[i64]>,
) -> AppResult<Vec<Value>> {
    Ok(sqlx::query_scalar(&format!(
        "SELECT {LINE_JSON} FROM privilege_log l JOIN documents d ON d.id = l.document_id WHERE l.matter_id = $1 AND ($2::int8[] IS NULL OR l.document_id = ANY($2)) \
         ORDER BY d.sent_at NULLS LAST, l.document_id"
    ))
    .bind(matter_id)
    .bind(only)
    .fetch_all(db)
    .await?)
}

/// privilege_log.csv: date, author, recipients, basis, description, doc_id.
pub fn csv(lines: &[Value]) -> String {
    let mut out = csv_row(&[
        "date",
        "author",
        "recipients",
        "basis",
        "description",
        "doc_id",
    ]);
    for l in lines {
        let rec: Vec<&str> = l["recipients"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let date = l["date"]
            .as_str()
            .map(|d| d.get(..10).unwrap_or(d))
            .unwrap_or("");
        out.push_str(&csv_row(&[
            date,
            l["author"].as_str().unwrap_or(""),
            &rec.join("; "),
            l["basis"].as_str().unwrap_or(""),
            l["description"].as_str().unwrap_or(""),
            &l["document_id"].to_string(),
        ]));
    }
    out
}

pub async fn log(
    State(st): State<AppState>,
    _me: CurrentUser,
    Params(p): Params,
) -> AppResult<Response> {
    let as_csv = match p.get("format").map(String::as_str) {
        None | Some("") | Some("json") => false,
        Some("csv") => true,
        Some(_) => return Err(AppError::field("format", "Must be json or csv.")),
    };
    let ctx = matter(&st).await?;
    let l = lines(&st.pool, ctx.id, None).await?;
    if !as_csv {
        return Ok(Json(Value::Array(l)).into_response());
    }
    let mut res = csv(&l).into_response();
    res.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    res.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"privilege_log.csv\""),
    );
    Ok(res)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LineCreate {
    document_id: i64,
    basis: String,
    description: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LineUpdate {
    basis: Option<String>,
    description: Option<String>,
    version: i64,
}

fn check(basis: Option<&str>, desc: Option<&str>) -> AppResult<()> {
    let mut e = FieldErrors::new();
    if basis.is_some_and(|b| b != "attorney_client" && b != "work_product") {
        e.add("basis", "Must be attorney_client or work_product.");
    }
    if desc.is_some_and(|d| d.trim().is_empty() || d.chars().count() > 300) {
        e.add("description", "1 to 300 characters.");
    }
    e.check()
}

async fn one(st: &AppState, matter_id: i64, doc: i64) -> AppResult<Value> {
    sqlx::query_scalar(&format!("SELECT {LINE_JSON} FROM privilege_log l JOIN documents d ON d.id = l.document_id WHERE l.matter_id = $1 AND l.document_id = $2"))
        .bind(matter_id)
        .bind(doc)
        .fetch_optional(&st.pool)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("No privilege log line for document {doc}.")))
}

pub async fn create(
    State(st): State<AppState>,
    me: CurrentUser,
    ApiJson(b): ApiJson<LineCreate>,
) -> AppResult<Response> {
    check(Some(&b.basis), Some(&b.description))?;
    let ctx = matter(&st).await?;
    let doc = common::doc_primary(&st.pool, ctx.id, b.document_id).await?;
    let id: Option<i64> = sqlx::query_scalar(
        "INSERT INTO privilege_log (matter_id, document_id, basis, description, created_by) VALUES ($1, $2, $3, $4, $5) ON CONFLICT (matter_id, document_id) DO NOTHING RETURNING id",
    )
    .bind(ctx.id)
    .bind(doc)
    .bind(&b.basis)
    .bind(b.description.trim())
    .bind(me.user.id)
    .fetch_optional(&st.pool)
    .await?;
    if id.is_none() {
        return Err(AppError::conflict(
            "line-exists",
            "Already logged",
            format!("Document {doc} already has a privilege log line."),
        ));
    }
    audit(
        &st.pool,
        ctx.id,
        Some(me.user.id),
        "user",
        "privlog_create",
        Some("document"),
        Some(doc),
        json!({"basis": b.basis}),
    )
    .await?;
    Ok((StatusCode::CREATED, Json(one(&st, ctx.id, doc).await?)).into_response())
}

pub async fn update(
    State(st): State<AppState>,
    me: CurrentUser,
    Path(raw): Path<String>,
    ApiJson(b): ApiJson<LineUpdate>,
) -> AppResult<Json<Value>> {
    let doc = path_id(&raw, "Document")?;
    check(b.basis.as_deref(), b.description.as_deref())?;
    if b.version < 1 {
        return Err(AppError::field("version", "Must be >= 1."));
    }
    let ctx = matter(&st).await?;
    let cur: Option<i32> = sqlx::query_scalar(
        "SELECT version FROM privilege_log WHERE matter_id = $1 AND document_id = $2",
    )
    .bind(ctx.id)
    .bind(doc)
    .fetch_optional(&st.pool)
    .await?;
    let cur = cur
        .ok_or_else(|| AppError::NotFound(format!("No privilege log line for document {doc}.")))?;
    let n = sqlx::query(
        "UPDATE privilege_log SET basis = COALESCE($3, basis), description = COALESCE($4, description), version = version + 1, updated_at = now() \
         WHERE matter_id = $1 AND document_id = $2 AND version = $5",
    )
    .bind(ctx.id)
    .bind(doc)
    .bind(&b.basis)
    .bind(b.description.as_deref().map(str::trim))
    .bind(b.version as i32)
    .execute(&st.pool)
    .await?
    .rows_affected();
    if n == 0 {
        return Err(AppError::conflict(
            "stale-version",
            "Edited by someone else",
            format!("This line was edited (version {cur}); reload and try again."),
        ));
    }
    audit(
        &st.pool,
        ctx.id,
        Some(me.user.id),
        "user",
        "privlog_update",
        Some("document"),
        Some(doc),
        json!({"basis": b.basis}),
    )
    .await?;
    Ok(Json(one(&st, ctx.id, doc).await?))
}

pub async fn delete(
    State(st): State<AppState>,
    me: CurrentUser,
    Path(raw): Path<String>,
) -> AppResult<StatusCode> {
    let doc = path_id(&raw, "Document")?;
    let ctx = matter(&st).await?;
    let n = sqlx::query("DELETE FROM privilege_log WHERE matter_id = $1 AND document_id = $2")
        .bind(ctx.id)
        .bind(doc)
        .execute(&st.pool)
        .await?
        .rows_affected();
    if n == 0 {
        return Err(AppError::NotFound(format!(
            "No privilege log line for document {doc}."
        )));
    }
    audit(
        &st.pool,
        ctx.id,
        Some(me.user.id),
        "user",
        "privlog_delete",
        Some("document"),
        Some(doc),
        json!({}),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
