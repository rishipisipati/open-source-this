//! Document pane, coding, thread / near-dup / diff / why.

use axum::extract::{Path, State};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::domain::{diff, neardup};
use crate::error::{AppError, AppResult, FieldErrors};
use crate::http::auth::CurrentUser;
use crate::http::common::{
    self, addr_list, audit, matter, Ctx, CODES_FULL, CODE_SUMMARY, FROM_ADDR,
};
use crate::http::{path_id, ApiJson, AppState, Params};
use crate::store::codes::{self as codes_store, CodeValues, Target};

/// Full Document object (+ highlight offsets for `q`).
pub async fn document_json(st: &AppState, ctx: &Ctx, id: i64, q: Option<&str>) -> AppResult<Value> {
    let sql = format!(
        "SELECT json_build_object('id', d.id, 'kind', d.kind, \
           'headers', json_build_object('from', {FROM_ADDR}, 'to', {to}, 'cc', {cc}, 'bcc', {bcc}, 'date', d.sent_at, 'subject', d.subject, \
              'message_id', d.message_id, 'in_reply_to', d.in_reply_to), \
           'custodian', json_build_object('id', c0.id, 'name', c0.name, 'email', c0.email), \
           'also_held_by', (SELECT COALESCE(json_agg(json_build_object('custodian_id', x.id, 'name', x.name, 'email', x.email, 'document_id', dc.source_document_id) ORDER BY x.name), '[]'::json) \
              FROM doc_custodians dc JOIN custodians x ON x.id = dc.custodian_id WHERE dc.document_id = g.primary_document_id AND dc.custodian_id <> d.custodian_id), \
           'sha256', encode(d.sha256, 'hex'), 'body_text', d.body_text, 'highlights', '[]'::json, 'extraction_note', d.extraction_note, 'filename', d.filename, \
           'family', json_build_object('family_id', d.family_id, 'parent_id', d.parent_id, 'members', (SELECT json_agg(json_build_object('doc_id', f.id, 'kind', f.kind, \
              'filename', f.filename, 'extraction_note', f.extraction_note, 'size_bytes', f.size_bytes) ORDER BY f.attachment_index NULLS FIRST, f.id) FROM documents f WHERE f.family_id = d.family_id)), \
           'thread_id', d.thread_id, 'is_inclusive', d.is_inclusive, 'near_dup_group_id', pd.near_dup_group_id, 'dup_copy_count', g.copy_count, \
           'privilege_hit_count', (SELECT COUNT(*) FROM privilege_hits h WHERE h.document_id = g.primary_document_id), \
           'score', (SELECT s.score FROM doc_scores s WHERE s.model_run_id = $2 AND s.document_id = g.primary_document_id), \
           'codes', {CODES_FULL}, \
           'produced_in', (SELECT COALESCE(json_agg(json_build_object('production_id', px.production_id, 'bates', px.bates) ORDER BY px.production_id), '[]'::json) \
              FROM production_docs px WHERE px.document_id = d.id)) \
         FROM documents d JOIN dup_groups g ON g.id = d.dup_group_id JOIN documents pd ON pd.id = g.primary_document_id JOIN custodians c0 ON c0.id = d.custodian_id \
         LEFT JOIN codes c ON c.document_id = g.primary_document_id LEFT JOIN users cu ON cu.id = c.coded_by WHERE d.id = $1 AND d.matter_id = $3",
        to = addr_list("d.to_addrs"),
        cc = addr_list("d.cc_addrs"),
        bcc = addr_list("d.bcc_addrs"),
    );
    let mut v: Value = sqlx::query_scalar(&sql)
        .bind(id)
        .bind(ctx.run)
        .bind(ctx.id)
        .fetch_optional(&st.pool)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Document {id} does not exist.")))?;
    if let Some(q) = q.filter(|q| !q.trim().is_empty()) {
        if let Ok(live) = st.index.live() {
            if let Ok(query) = live.parse(q) {
                let terms = live.highlight_terms(&*query);
                let body = v["body_text"].as_str().unwrap_or_default().to_string();
                v["highlights"] = live
                    .highlight(&body, &terms)
                    .into_iter()
                    .map(|(s, e)| json!({"start": s, "end": e}))
                    .collect();
            }
        }
    }
    Ok(v)
}

pub async fn get(
    State(st): State<AppState>,
    _me: CurrentUser,
    Path(raw): Path<String>,
    Params(p): Params,
) -> AppResult<Json<Value>> {
    let id = path_id(&raw, "Document")?;
    let ctx = matter(&st).await?;
    Ok(Json(
        document_json(&st, &ctx, id, p.get("q").map(String::as_str)).await?,
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CodeWrite {
    responsive: Option<bool>,
    privileged: Option<String>,
    hot: bool,
    #[serde(default)]
    note: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    apply_to_family: bool,
    version: i64,
    batch_id: Option<i64>,
}

fn tag_ok(t: &str) -> bool {
    let b = t.as_bytes();
    !b.is_empty()
        && b.len() <= 40
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

pub async fn codes_full(db: impl sqlx::PgExecutor<'_>, primary: i64) -> AppResult<Value> {
    Ok(sqlx::query_scalar(&format!(
        "SELECT {CODES_FULL} FROM (SELECT $1::int8 AS id) x LEFT JOIN codes c ON c.document_id = x.id LEFT JOIN users cu ON cu.id = c.coded_by"
    ))
    .bind(primary)
    .fetch_one(db)
    .await?)
}

pub async fn put_codes(
    State(st): State<AppState>,
    me: CurrentUser,
    Path(raw): Path<String>,
    ApiJson(b): ApiJson<CodeWrite>,
) -> AppResult<Json<Value>> {
    let id = path_id(&raw, "Document")?;
    let mut e = FieldErrors::new();
    if b.privileged
        .as_ref()
        .is_some_and(|p| p != "attorney_client" && p != "work_product")
    {
        e.add(
            "privileged",
            "Must be attorney_client, work_product or null.",
        );
    }
    if b.note.chars().count() > 1000 {
        e.add("note", "At most 1000 characters.");
    }
    if b.tags.len() > 20 || b.tags.iter().any(|t| !tag_ok(t)) {
        e.add(
            "tags",
            "Up to 20 tags: lowercase letters, digits and dashes (max 40).",
        );
    }
    if b.version < 0 {
        e.add("version", "Must be >= 0.");
    }
    e.check()?;
    let ctx = matter(&st).await?;
    let primary = common::doc_primary(&st.pool, ctx.id, id).await?;
    let mut tx = st.pool.begin().await?;
    let current: i64 =
        sqlx::query_scalar::<_, i32>("SELECT version FROM codes WHERE document_id = $1 FOR UPDATE")
            .bind(primary)
            .fetch_optional(&mut *tx)
            .await?
            .map_or(0, i64::from);
    if current != b.version {
        return Err(AppError::conflict(
            "stale-version",
            "Coded by someone else",
            format!("This document was recoded (version {current}); reload it and try again."),
        ));
    }
    let family: Vec<i64> = if b.apply_to_family {
        sqlx::query_scalar(
            "SELECT DISTINCT g.primary_document_id FROM documents d JOIN dup_groups g ON g.id = d.dup_group_id \
             WHERE d.family_id = (SELECT family_id FROM documents WHERE id = $1) AND g.primary_document_id <> $2 ORDER BY 1",
        )
        .bind(id)
        .bind(primary)
        .fetch_all(&mut *tx)
        .await?
    } else {
        Vec::new()
    };
    let mut targets = vec![Target {
        doc_id: primary,
        via_family_of: None,
    }];
    targets.extend(family.iter().map(|&f| Target {
        doc_id: f,
        via_family_of: Some(primary),
    }));
    let vals = CodeValues {
        responsive: b.responsive,
        privileged: b.privileged.clone(),
        hot: b.hot,
        note: b.note.clone(),
        tags: b.tags.clone(),
    };
    let since = codes_store::write(
        &mut tx,
        ctx.id,
        Some(me.user.id),
        false,
        &targets,
        &vals,
        b.batch_id,
    )
    .await?;
    audit(
        &mut *tx,
        ctx.id,
        Some(me.user.id),
        "user",
        if family.is_empty() { "code" } else { "code_family" },
        Some("document"),
        Some(primary),
        json!({"responsive": b.responsive, "privileged": b.privileged, "hot": b.hot, "tags": b.tags, "family": family}),
    )
    .await?;
    let codes = codes_full(&mut *tx, primary).await?;
    tx.commit().await?;
    let mut retrain = None;
    if i64::from(since) >= crate::domain::model::MIN_CODES {
        let (n, pos, neg) = crate::train::label_counts(&st.pool, ctx.id).await?;
        if n >= crate::domain::model::MIN_CODES && pos > 0 && neg > 0 {
            if let Ok(j) = crate::train::start(&st.pool, ctx.id, None).await {
                retrain = Some(j);
            }
        }
    }
    Ok(Json(
        json!({"document_id": primary, "codes": codes, "family_applied": family, "retrain_job_id": retrain}),
    ))
}

/// The thread anchor of a document: its primary message (attachments use their parent's).
async fn anchor(st: &AppState, ctx: &Ctx, id: i64) -> AppResult<i64> {
    let p = common::doc_primary(&st.pool, ctx.id, id).await?;
    let parent: Option<i64> = sqlx::query_scalar("SELECT parent_id FROM documents WHERE id = $1")
        .bind(p)
        .fetch_one(&st.pool)
        .await?;
    match parent {
        Some(par) => common::doc_primary(&st.pool, ctx.id, par).await,
        None => Ok(p),
    }
}

fn node_sql() -> String {
    format!(
        "json_build_object('doc_id', d.id, 'parent_id', d.thread_parent_id, 'depth', COALESCE(d.thread_depth, 0), 'date', d.sent_at, 'from', {FROM_ADDR}, \
         'subject', d.subject, 'reason', COALESCE(d.thread_reason, 'root'), 'inclusive', d.is_inclusive, 'inclusive_reason', d.inclusive_reason, 'codes', {CODE_SUMMARY})"
    )
}

pub async fn thread(
    State(st): State<AppState>,
    _me: CurrentUser,
    Path(raw): Path<String>,
) -> AppResult<Json<Value>> {
    let id = path_id(&raw, "Document")?;
    let ctx = matter(&st).await?;
    let a = anchor(&st, &ctx, id).await?;
    let head: (Option<i64>, Option<String>, Option<i32>, Option<i32>) = sqlx::query_as(
        "SELECT d.thread_id, t.method, t.message_count, t.inclusive_count FROM documents d LEFT JOIN threads t ON t.id = d.thread_id WHERE d.id = $1",
    )
    .bind(a)
    .fetch_one(&st.pool)
    .await?;
    let nodes: Vec<Value> = match head.0 {
        Some(tid) => sqlx::query_scalar(&format!(
            "SELECT {} FROM documents d LEFT JOIN codes c ON c.document_id = d.id WHERE d.thread_id = $1 AND d.is_primary ORDER BY d.thread_position, d.id",
            node_sql()
        ))
        .bind(tid)
        .fetch_all(&st.pool)
        .await?,
        None => sqlx::query_scalar(&format!("SELECT {} FROM documents d LEFT JOIN codes c ON c.document_id = d.id WHERE d.id = $1", node_sql()))
            .bind(a)
            .fetch_all(&st.pool)
            .await?,
    };
    Ok(Json(json!({
        "thread_id": head.0,
        "linked_by": head.1.unwrap_or_else(|| "headers".into()),
        "message_count": head.2.unwrap_or(1),
        "inclusive_count": head.3.unwrap_or(1),
        "nodes": nodes,
    })))
}

pub async fn near_dups(
    State(st): State<AppState>,
    _me: CurrentUser,
    Path(raw): Path<String>,
) -> AppResult<Json<Value>> {
    let id = path_id(&raw, "Document")?;
    let ctx = matter(&st).await?;
    let p = common::doc_primary(&st.pool, ctx.id, id).await?;
    let g: Option<(i64, Option<i64>, f32)> = sqlx::query_as(
        "SELECT n.id, n.pivot_document_id, n.threshold FROM documents d JOIN near_dup_groups n ON n.id = d.near_dup_group_id WHERE d.id = $1",
    )
    .bind(p)
    .fetch_optional(&st.pool)
    .await?;
    let Some((gid, pivot, th)) = g else {
        return Ok(Json(
            json!({"group_id": null, "pivot_id": null, "threshold": neardup::THRESHOLD, "members": []}),
        ));
    };
    let members: Vec<Value> = sqlx::query_scalar(&format!(
        "SELECT json_build_object('doc_id', d.id, 'is_pivot', d.id = $2, 'jaccard', LEAST(1.0, GREATEST(0.0, COALESCE(d.near_dup_score, 0)))::float8, \
           'subject', CASE WHEN d.kind = 'attachment' THEN COALESCE(d.filename, '') ELSE d.subject END, 'date', d.sent_at, 'codes', {CODE_SUMMARY}) \
         FROM documents d LEFT JOIN codes c ON c.document_id = d.id WHERE d.near_dup_group_id = $1 ORDER BY d.near_dup_score DESC, d.id"
    ))
    .bind(gid)
    .bind(pivot)
    .fetch_all(&st.pool)
    .await?;
    Ok(Json(
        json!({"group_id": gid, "pivot_id": pivot, "threshold": (f64::from(th) * 100.0).round() / 100.0, "members": members}),
    ))
}

pub async fn diff(
    State(st): State<AppState>,
    _me: CurrentUser,
    Path(raw): Path<String>,
    Params(p): Params,
) -> AppResult<Json<Value>> {
    let id = path_id(&raw, "Document")?;
    let against = common::id_param(&p, "against")?;
    let ctx = matter(&st).await?;
    let me_body: Option<(String, Option<i64>)> = sqlx::query_as(
        "SELECT d.body_text, n.pivot_document_id FROM documents d JOIN dup_groups g ON g.id = d.dup_group_id JOIN documents pd ON pd.id = g.primary_document_id \
         LEFT JOIN near_dup_groups n ON n.id = pd.near_dup_group_id WHERE d.id = $1 AND d.matter_id = $2",
    )
    .bind(id)
    .bind(ctx.id)
    .fetch_optional(&st.pool)
    .await?;
    let (body, pivot) =
        me_body.ok_or_else(|| AppError::NotFound(format!("Document {id} does not exist.")))?;
    let other = against.or(pivot).ok_or_else(|| {
        AppError::field(
            "against",
            "This document is not in a near-duplicate group; pass ?against=<id>.",
        )
    })?;
    let other_body: String =
        sqlx::query_scalar("SELECT body_text FROM documents WHERE id = $1 AND matter_id = $2")
            .bind(other)
            .bind(ctx.id)
            .fetch_optional(&st.pool)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("Document {other} does not exist.")))?;
    let (a, b) = (neardup::shingles(&body), neardup::shingles(&other_body));
    let (shared, union) = neardup::overlap(&a, &b);
    let jac = if union == 0 {
        0.0
    } else {
        shared as f64 / union as f64
    };
    let ops = diff::word_diff(&other_body, &body);
    Ok(Json(
        json!({"doc_id": id, "against_id": other, "jaccard": jac, "shingles_shared": shared, "shingles_total": union, "ops": ops}),
    ))
}

/// 1-based line of a UTF-16 offset in `text`.
fn line_of(text: &str, utf16: i32) -> i32 {
    let mut units = 0;
    let mut line = 1;
    for ch in text.chars() {
        if units >= utf16 as usize {
            break;
        }
        if ch == '\n' {
            line += 1;
        }
        units += ch.len_utf16();
    }
    line
}

#[derive(sqlx::FromRow)]
struct WhyRow {
    thread_id: Option<i64>,
    method: Option<String>,
    thread_reason: Option<String>,
    thread_parent_id: Option<i64>,
    in_reply_to: Option<String>,
    subject_norm: Option<String>,
    is_inclusive: bool,
    inclusive_reason: Option<String>,
    copy_count: i32,
    sha: String,
    custodians: Vec<String>,
    nd_group: Option<i64>,
    nd_pivot: Option<i64>,
    nd_score: Option<f32>,
    nd_shared: Option<i32>,
    nd_union: Option<i32>,
    nd_threshold: Option<f32>,
    body_text: String,
}

pub async fn why(
    State(st): State<AppState>,
    _me: CurrentUser,
    Path(raw): Path<String>,
) -> AppResult<Json<Value>> {
    let id = path_id(&raw, "Document")?;
    let ctx = matter(&st).await?;
    let p = common::doc_primary(&st.pool, ctx.id, id).await?;
    let r: WhyRow = sqlx::query_as(
        "SELECT pd.thread_id, t.method, pd.thread_reason, pd.thread_parent_id, pd.in_reply_to, t.subject_norm, pd.is_inclusive, pd.inclusive_reason, \
           g.copy_count, encode(g.sha256, 'hex') AS sha, \
           ARRAY(SELECT x.name FROM doc_custodians dc JOIN custodians x ON x.id = dc.custodian_id WHERE dc.document_id = pd.id ORDER BY x.name) AS custodians, \
           n.id AS nd_group, n.pivot_document_id AS nd_pivot, pd.near_dup_score AS nd_score, pd.near_dup_shared_shingles AS nd_shared, \
           pd.near_dup_union_shingles AS nd_union, n.threshold AS nd_threshold, pd.body_text \
         FROM documents pd JOIN dup_groups g ON g.id = pd.dup_group_id LEFT JOIN threads t ON t.id = pd.thread_id \
         LEFT JOIN near_dup_groups n ON n.id = pd.near_dup_group_id WHERE pd.id = $1",
    )
    .bind(p)
    .fetch_one(&st.pool)
    .await?;
    let reason = r.thread_reason.clone().unwrap_or_else(|| "root".into());
    let parent = r.thread_parent_id;
    let explanation = match (r.thread_id, reason.as_str(), parent) {
        (None, _, _) => "Not part of a thread: no reply headers resolve and no earlier message shares its subject and a participant within 30 days.".to_string(),
        (_, "in_reply_to", Some(pa)) => format!("In-Reply-To {} matches the Message-ID of document {pa}.", r.in_reply_to.clone().unwrap_or_default()),
        (_, "references", Some(pa)) => format!("Its References header lists the Message-ID of document {pa}."),
        (_, "subject_fallback", Some(pa)) => format!(
            "No usable reply headers: subject \"{}\" matches document {pa}, sent within 30 days with a shared participant.",
            r.subject_norm.clone().unwrap_or_default()
        ),
        _ => "First message of its thread (no earlier message it replies to).".to_string(),
    };
    let hits: Vec<(String, String, String, String, Option<i32>, Option<i32>)> = sqlx::query_as(
        "SELECT rule, rule_detail, field, evidence, start_offset, end_offset FROM privilege_hits WHERE document_id = $1 ORDER BY id",
    )
    .bind(p)
    .fetch_all(&st.pool)
    .await?;
    let hits: Vec<Value> = hits
        .into_iter()
        .map(|(rule, detail, field, ev, s, e)| {
            let line = if field == "body" { s.map(|s| line_of(&r.body_text, s)) } else { None };
            json!({"rule": rule, "rule_detail": detail, "field": field, "matched": ev, "line": line, "start": s, "end": e})
        })
        .collect();
    let ranking: Option<(f32, i64, chrono::DateTime<chrono::Utc>, Value)> = match ctx.run {
        Some(run) => sqlx::query_as(
            "SELECT s.score, r.id, r.created_at, s.top_terms FROM doc_scores s JOIN model_runs r ON r.id = s.model_run_id WHERE s.model_run_id = $1 AND s.document_id = $2",
        )
        .bind(run)
        .bind(p)
        .fetch_optional(&st.pool)
        .await?,
        None => None,
    };
    let near = match (r.nd_group, r.nd_pivot) {
        (Some(g), Some(pv)) => json!({
            "group_id": g, "pivot_id": pv, "jaccard": f64::from(r.nd_score.unwrap_or(0.0)).clamp(0.0, 1.0),
            "shingles_shared": r.nd_shared.unwrap_or(0), "shingles_total": r.nd_union.unwrap_or(0),
            "threshold": (f64::from(r.nd_threshold.unwrap_or(0.8)) * 100.0).round() / 100.0,
        }),
        _ => Value::Null,
    };
    Ok(Json(json!({
        "doc_id": id,
        "thread": {"thread_id": r.thread_id, "linked_by": r.method.unwrap_or_else(|| "headers".into()), "reason": reason, "parent_id": parent,
                   "explanation": explanation, "inclusive": r.is_inclusive, "inclusive_reason": r.inclusive_reason},
        "duplicates": {"copy_count": r.copy_count, "sha256": r.sha, "custodians": r.custodians},
        "near_dup": near,
        "privilege_hits": hits,
        "ranking": ranking.map_or(Value::Null, |(s, run, at, terms)| json!({"score": s, "model_run_id": run, "trained_at": at, "terms": terms})),
    })))
}
