//! Search, saved searches, batches and review queues.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{AppError, AppResult, FieldErrors};
use crate::http::auth::CurrentUser;
use crate::http::common::{self, audit, matter, Ctx, CODE_SUMMARY, FROM_ADDR};
use crate::http::{path_id, ApiJson, AppState, Params};
use crate::search::Live;

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Filters {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custodian_ids: Option<Vec<i64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date_from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date_to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_attachment: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coding_status: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub privileged: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hot: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SearchRequest {
    #[serde(default)]
    pub q: String,
    #[serde(default)]
    pub filters: Filters,
    pub collapse_duplicates: Option<bool>,
    pub inclusive_only: Option<bool>,
    pub sort: Option<String>,
    pub cursor: Option<String>,
    pub limit: Option<i64>,
}

fn parse_date(s: &str) -> Option<i64> {
    chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .ok()
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .map(|d| d.and_utc().timestamp())
}

fn validate_filters(f: &Filters, e: &mut FieldErrors, prefix: &str) {
    if f.custodian_ids
        .as_ref()
        .is_some_and(|v| v.len() > 100 || v.iter().any(|x| *x < 1))
    {
        e.add(
            format!("{prefix}custodian_ids"),
            "At most 100 positive ids.",
        );
    }
    for (k, v) in [("from", &f.from), ("to", &f.to)] {
        if v.as_ref().is_some_and(|s| s.len() > 254) {
            e.add(format!("{prefix}{k}"), "At most 254 characters.");
        }
    }
    for (k, v) in [("date_from", &f.date_from), ("date_to", &f.date_to)] {
        if v.as_ref().is_some_and(|s| parse_date(s).is_none()) {
            e.add(format!("{prefix}{k}"), "Use YYYY-MM-DD.");
        }
    }
    if f.kind
        .as_ref()
        .is_some_and(|k| k != "message" && k != "attachment")
    {
        e.add(format!("{prefix}kind"), "Must be message or attachment.");
    }
    if f.coding_status.as_ref().is_some_and(|v| {
        v.iter()
            .any(|s| !["uncoded", "responsive", "not_responsive"].contains(&s.as_str()))
    }) {
        e.add(format!("{prefix}coding_status"), "Unknown coding status.");
    }
    if f.privileged.as_ref().is_some_and(|v| {
        v.iter()
            .any(|s| !["attorney_client", "work_product", "suggested"].contains(&s.as_str()))
    }) {
        e.add(format!("{prefix}privileged"), "Unknown privilege value.");
    }
    if f.tags
        .as_ref()
        .is_some_and(|v| v.len() > 20 || v.iter().any(|t| t.len() > 40))
    {
        e.add(format!("{prefix}tags"), "At most 20 tags of 40 characters.");
    }
}

pub fn validate_request(r: &SearchRequest) -> AppResult<()> {
    let mut e = FieldErrors::new();
    if r.q.len() > 2000 {
        e.add("q", "At most 2000 characters.");
    }
    validate_filters(&r.filters, &mut e, "filters.");
    if r.sort
        .as_ref()
        .is_some_and(|s| !["relevance", "date_desc", "date_asc", "score"].contains(&s.as_str()))
    {
        e.add("sort", "Must be relevance, date_desc, date_asc or score.");
    }
    if r.limit.is_some_and(|l| !(1..=200).contains(&l)) {
        e.add("limit", "Must be from 1 to 200.");
    }
    if r.cursor.as_ref().is_some_and(|c| {
        c.len() > 200
            || c.strip_prefix('k')
                .and_then(|n| n.parse::<usize>().ok())
                .is_none()
    }) {
        e.add("cursor", "Invalid cursor.");
    }
    e.check()
}

struct CodeLite {
    responsive: Option<bool>,
    privileged: Option<String>,
    hot: bool,
    tags: Vec<String>,
}

pub struct Outcome {
    pub hits: Vec<(i64, f32)>,
    pub facets: Value,
    pub live: Arc<Live>,
    pub terms: HashSet<String>,
    pub scores: Option<Arc<HashMap<i64, f32>>>,
}

/// Current model scores (cached per run id).
pub async fn scores(st: &AppState, run: Option<i64>) -> AppResult<Option<Arc<HashMap<i64, f32>>>> {
    let Some(run) = run else { return Ok(None) };
    if let Some((r, m)) = st
        .scores
        .read()
        .map_err(|_| AppError::internal("lock"))?
        .as_ref()
    {
        if *r == run {
            return Ok(Some(m.clone()));
        }
    }
    let rows: Vec<(i64, f32)> =
        sqlx::query_as("SELECT document_id, score FROM doc_scores WHERE model_run_id = $1")
            .bind(run)
            .fetch_all(&st.pool)
            .await?;
    let m = Arc::new(rows.into_iter().collect::<HashMap<_, _>>());
    *st.scores.write().map_err(|_| AppError::internal("lock"))? = Some((run, m.clone()));
    Ok(Some(m))
}

fn status_of(c: Option<&CodeLite>) -> &'static str {
    match c.and_then(|c| c.responsive) {
        None => "uncoded",
        Some(true) => "responsive",
        Some(false) => "not_responsive",
    }
}

/// Run a search: Tantivy match + in-memory filters + coding filters + facets + sort.
pub async fn execute(st: &AppState, ctx: &Ctx, r: &SearchRequest) -> AppResult<Outcome> {
    let live = st.index.live()?;
    if live.matter_id != ctx.id {
        return Err(AppError::internal("index is for another matter"));
    }
    let query = live.parse(&r.q).map_err(|m| AppError::field("q", m))?;
    let empty = r.q.trim().is_empty();
    let matched = live.matches(&*query, empty)?;
    let terms = if empty {
        HashSet::new()
    } else {
        live.highlight_terms(&*query)
    };
    let f = &r.filters;
    let collapse = r.collapse_duplicates.unwrap_or(true);
    let inclusive_only = r.inclusive_only.unwrap_or(false);
    let (dfrom, dto) = (
        f.date_from.as_deref().and_then(parse_date),
        f.date_to
            .as_deref()
            .and_then(parse_date)
            .map(|t| t + 86_399),
    );
    let from = f
        .from
        .as_ref()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty());
    let to =
        f.to.as_ref()
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty());
    let cust: Option<HashSet<i64>> = f
        .custodian_ids
        .as_ref()
        .filter(|v| !v.is_empty())
        .map(|v| v.iter().copied().collect());
    let codes: HashMap<i64, CodeLite> =
        sqlx::query_as::<_, (i64, Option<bool>, Option<String>, bool, Vec<String>)>(
            "SELECT document_id, responsive, privileged, hot, tags FROM codes WHERE matter_id = $1",
        )
        .bind(ctx.id)
        .fetch_all(&st.pool)
        .await?
        .into_iter()
        .map(|(d, responsive, privileged, hot, tags)| {
            (
                d,
                CodeLite {
                    responsive,
                    privileged,
                    hot,
                    tags,
                },
            )
        })
        .collect();
    let mut hits: Vec<(i64, f32)> = Vec::with_capacity(matched.len());
    for (id, rel) in matched {
        let Some(m) = live.meta.get(&id) else {
            continue;
        };
        if collapse && !m.is_primary {
            continue;
        }
        if inclusive_only && !m.attachment && !m.inclusive {
            continue;
        }
        if let Some(k) = &f.kind {
            if (k == "attachment") != m.attachment {
                continue;
            }
        }
        if f.has_attachment.is_some_and(|h| h != m.has_att) {
            continue;
        }
        if let Some(c) = &cust {
            if !m.custodians.iter().any(|x| c.contains(x)) {
                continue;
            }
        }
        if dfrom.is_some_and(|d| m.sent_at.is_none_or(|t| t < d))
            || dto.is_some_and(|d| m.sent_at.is_none_or(|t| t > d))
        {
            continue;
        }
        if from.as_ref().is_some_and(|s| !m.from.contains(s.as_str()))
            || to
                .as_ref()
                .is_some_and(|s| !m.recipients.contains(s.as_str()))
        {
            continue;
        }
        let c = codes.get(&m.primary);
        if let Some(cs) = f.coding_status.as_ref().filter(|v| !v.is_empty()) {
            if !cs.iter().any(|s| s == status_of(c)) {
                continue;
            }
        }
        if let Some(pv) = f.privileged.as_ref().filter(|v| !v.is_empty()) {
            let ok = pv.iter().any(|p| match p.as_str() {
                "suggested" => m.priv_hit && c.is_none(),
                basis => c.and_then(|c| c.privileged.as_deref()) == Some(basis),
            });
            if !ok {
                continue;
            }
        }
        if f.hot.is_some_and(|h| h != c.is_some_and(|c| c.hot)) {
            continue;
        }
        if let Some(tags) = f.tags.as_ref().filter(|v| !v.is_empty()) {
            if !c.is_some_and(|c| tags.iter().all(|t| c.tags.contains(t))) {
                continue;
            }
        }
        hits.push((id, rel));
    }
    // Facets over the full filtered set.
    let mut fc: HashMap<i64, i64> = HashMap::new();
    let mut fm: HashMap<u32, i64> = HashMap::new();
    let (mut with_att, mut status_n, mut tag_n) = (
        0i64,
        HashMap::<&str, i64>::new(),
        HashMap::<String, i64>::new(),
    );
    for (id, _) in &hits {
        let m = &live.meta[id];
        for c in &m.custodians {
            *fc.entry(*c).or_default() += 1;
        }
        *fm.entry(m.month).or_default() += 1;
        if m.has_att {
            with_att += 1;
        }
        let c = codes.get(&m.primary);
        *status_n.entry(status_of(c)).or_default() += 1;
        if let Some(c) = c {
            for t in &c.tags {
                *tag_n.entry(t.clone()).or_default() += 1;
            }
        }
    }
    let mut cust_f: Vec<(i64, &String, i64)> = live
        .custodian_names
        .iter()
        .map(|(id, n)| (*id, n, *fc.get(id).unwrap_or(&0)))
        .collect();
    cust_f.sort_by(|a, b| b.2.cmp(&a.2).then(a.1.cmp(b.1)));
    const MON: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mut tags_f: Vec<(String, i64)> = tag_n.into_iter().collect();
    tags_f.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let months_f: Vec<Value> = live
        .months
        .iter()
        .map(|m| {
            let label = format!("{} {}", MON[(m % 100) as usize - 1], m / 100);
            json!({"value": format!("{}-{:02}", m / 100, m % 100), "label": label, "count": fm.get(m).unwrap_or(&0)})
        })
        .collect();
    let without = hits.len() as i64 - with_att;
    let att_f = vec![
        json!({"value": "true", "label": "Has attachment", "count": with_att}),
        json!({"value": "false", "label": "No attachment", "count": without}),
    ];
    let status_f: Vec<Value> = [
        ("uncoded", "Uncoded"),
        ("responsive", "Responsive"),
        ("not_responsive", "Not responsive"),
    ]
    .iter()
    .map(|(v, l)| json!({"value": v, "label": l, "count": status_n.get(v).unwrap_or(&0)}))
    .collect();
    let tags_v: Vec<Value> = tags_f
        .iter()
        .map(|(t, c)| json!({"value": t, "label": t, "count": c}))
        .collect();
    let facets = json!({
        "custodian": cust_f.iter().map(|(id, n, c)| json!({"value": id.to_string(), "label": n, "count": c})).collect::<Vec<_>>(),
        "month": months_f,
        "has_attachment": att_f,
        "coding_status": status_f,
        "tags": tags_v,
    });
    let sc = scores(st, ctx.run).await?;
    let date = |id: &i64| live.meta[id].sent_at.unwrap_or(i64::MIN);
    match r.sort.as_deref().unwrap_or("relevance") {
        "date_desc" => hits.sort_by(|a, b| date(&b.0).cmp(&date(&a.0)).then(a.0.cmp(&b.0))),
        "date_asc" => hits.sort_by(|a, b| date(&a.0).cmp(&date(&b.0)).then(a.0.cmp(&b.0))),
        "score" => {
            let s = |id: &i64| {
                sc.as_ref()
                    .and_then(|m| m.get(&live.meta[id].primary).copied())
                    .unwrap_or(-1.0)
            };
            hits.sort_by(|a, b| s(&b.0).total_cmp(&s(&a.0)).then(a.0.cmp(&b.0)));
        }
        _ => hits.sort_by(|a, b| {
            b.1.total_cmp(&a.1)
                .then(date(&b.0).cmp(&date(&a.0)))
                .then(a.0.cmp(&b.0))
        }),
    }
    Ok(Outcome {
        hits,
        facets,
        live,
        terms,
        scores: sc,
    })
}

/// Primary ids of a search's hits in result order (deduplicated): batch and production sources.
pub fn primaries(o: &Outcome) -> Vec<i64> {
    let mut seen = HashSet::new();
    o.hits
        .iter()
        .map(|(id, _)| o.live.meta[id].primary)
        .filter(|p| seen.insert(*p))
        .collect()
}

pub async fn search(
    State(st): State<AppState>,
    _me: CurrentUser,
    ApiJson(r): ApiJson<SearchRequest>,
) -> AppResult<Json<Value>> {
    let t0 = std::time::Instant::now();
    validate_request(&r)?;
    let ctx = matter(&st).await?;
    let o = execute(&st, &ctx, &r).await?;
    let limit = r.limit.unwrap_or(50) as usize;
    let offset: usize = r
        .cursor
        .as_deref()
        .and_then(|c| c.strip_prefix('k'))
        .and_then(|n| n.parse().ok())
        .unwrap_or(0);
    let page: Vec<(i64, f32)> = o.hits.iter().skip(offset).take(limit).copied().collect();
    let ids: Vec<i64> = page.iter().map(|p| p.0).collect();
    let sql = format!(
        "SELECT json_build_object('doc_id', d.id, 'kind', d.kind, 'subject', CASE WHEN d.kind = 'attachment' THEN COALESCE(d.filename, '') ELSE d.subject END, \
           'from', {FROM_ADDR}, 'to', {to}, 'date', d.sent_at, \
           'custodians', (SELECT COALESCE(json_agg(cx.name ORDER BY cx.name), '[]'::json) FROM doc_custodians dc JOIN custodians cx ON cx.id = dc.custodian_id WHERE dc.document_id = g.primary_document_id), \
           'family_count', (SELECT COUNT(*) FROM documents fm WHERE fm.family_id = d.family_id), 'thread_count', COALESCE(t.message_count, 0), \
           'dup_count', g.copy_count, 'is_inclusive', d.is_inclusive, 'codes', {CODE_SUMMARY}), d.body_text \
         FROM UNNEST($1::int8[]) WITH ORDINALITY AS u(id, o) JOIN documents d ON d.id = u.id JOIN dup_groups g ON g.id = d.dup_group_id \
         LEFT JOIN threads t ON t.id = d.thread_id LEFT JOIN codes c ON c.document_id = g.primary_document_id ORDER BY u.o",
        to = common::addr_list("d.to_addrs")
    );
    let rows: Vec<(Value, String)> = sqlx::query_as(&sql).bind(&ids).fetch_all(&st.pool).await?;
    let mut hits = Vec::with_capacity(rows.len());
    for ((mut h, body), (id, rel)) in rows.into_iter().zip(page) {
        let (text, hl) = o.live.snippet(&body, &o.terms);
        let prim = o.live.meta.get(&id).map_or(id, |m| m.primary);
        h["snippet"] = json!({"text": text, "highlights": hl.iter().map(|(s, e)| json!({"start": s, "end": e})).collect::<Vec<_>>()});
        h["score"] = o
            .scores
            .as_ref()
            .and_then(|m| m.get(&prim))
            .map_or(Value::Null, |s| json!(s));
        h["relevance"] = json!(rel);
        hits.push(h);
    }
    let next = if offset + limit < o.hits.len() {
        Value::String(format!("k{}", offset + limit))
    } else {
        Value::Null
    };
    Ok(Json(json!({
        "total": o.hits.len(),
        "took_ms": t0.elapsed().as_millis() as i64,
        "next_cursor": next,
        "hits": hits,
        "facets": o.facets,
    })))
}

// ------------------------------------------------------------------ saved searches

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedCreate {
    name: String,
    #[serde(default)]
    q: String,
    #[serde(default)]
    filters: Filters,
    collapse_duplicates: Option<bool>,
    inclusive_only: Option<bool>,
}

const SAVED_JSON: &str = "json_build_object('id', s.id, 'name', s.name, 'q', s.query, 'filters', s.filters, \
    'collapse_duplicates', COALESCE((s.options->>'collapse_duplicates')::bool, true), 'inclusive_only', COALESCE((s.options->>'inclusive_only')::bool, false), \
    'created_at', s.created_at, 'created_by', CASE WHEN u.id IS NULL THEN NULL ELSE json_build_object('id', u.id, 'name', u.name) END)";

pub async fn saved_list(State(st): State<AppState>, _me: CurrentUser) -> AppResult<Json<Value>> {
    let ctx = matter(&st).await?;
    let rows: Vec<Value> = sqlx::query_scalar(&format!(
        "SELECT {SAVED_JSON} FROM saved_searches s LEFT JOIN users u ON u.id = s.created_by WHERE s.matter_id = $1 ORDER BY s.name"
    ))
    .bind(ctx.id)
    .fetch_all(&st.pool)
    .await?;
    Ok(Json(Value::Array(rows)))
}

/// Load a saved search as a SearchRequest.
pub async fn saved_request(st: &AppState, matter_id: i64, id: i64) -> AppResult<SearchRequest> {
    let row: Option<(String, Value, Value)> = sqlx::query_as(
        "SELECT query, filters, options FROM saved_searches WHERE id = $1 AND matter_id = $2",
    )
    .bind(id)
    .bind(matter_id)
    .fetch_optional(&st.pool)
    .await?;
    let (q, filters, options) =
        row.ok_or_else(|| AppError::NotFound(format!("Saved search {id} does not exist.")))?;
    Ok(SearchRequest {
        q,
        filters: serde_json::from_value(filters).unwrap_or_default(),
        collapse_duplicates: options.get("collapse_duplicates").and_then(Value::as_bool),
        inclusive_only: options.get("inclusive_only").and_then(Value::as_bool),
        ..Default::default()
    })
}

pub async fn saved_create(
    State(st): State<AppState>,
    me: CurrentUser,
    ApiJson(b): ApiJson<SavedCreate>,
) -> AppResult<Response> {
    let mut e = FieldErrors::new();
    let name = b.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 120 {
        e.add("name", "Name is required (at most 120 characters).");
    }
    if b.q.len() > 2000 {
        e.add("q", "At most 2000 characters.");
    }
    validate_filters(&b.filters, &mut e, "filters.");
    e.check()?;
    let ctx = matter(&st).await?;
    let live = st.index.live()?;
    live.parse(&b.q).map_err(|m| AppError::field("q", m))?;
    let options = json!({"collapse_duplicates": b.collapse_duplicates.unwrap_or(true), "inclusive_only": b.inclusive_only.unwrap_or(false)});
    let mut tx = st.pool.begin().await?;
    let id: Option<i64> = sqlx::query_scalar(
        "INSERT INTO saved_searches (matter_id, name, query, filters, options, created_by) VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (matter_id, name) DO NOTHING RETURNING id",
    )
    .bind(ctx.id)
    .bind(&name)
    .bind(&b.q)
    .bind(serde_json::to_value(&b.filters).map_err(AppError::internal)?)
    .bind(options)
    .bind(me.user.id)
    .fetch_optional(&mut *tx)
    .await?;
    let id = id.ok_or_else(|| {
        AppError::conflict(
            "name-taken",
            "Name taken",
            "A saved search with that name exists.",
        )
    })?;
    audit(
        &mut *tx,
        ctx.id,
        Some(me.user.id),
        "user",
        "search_save",
        Some("saved_search"),
        Some(id),
        json!({}),
    )
    .await?;
    let v: Value = sqlx::query_scalar(&format!("SELECT {SAVED_JSON} FROM saved_searches s LEFT JOIN users u ON u.id = s.created_by WHERE s.id = $1"))
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(v)).into_response())
}

pub async fn saved_delete(
    State(st): State<AppState>,
    me: CurrentUser,
    Path(raw): Path<String>,
) -> AppResult<StatusCode> {
    let id = path_id(&raw, "Saved search")?;
    let ctx = matter(&st).await?;
    let mut tx = st.pool.begin().await?;
    let n = sqlx::query("DELETE FROM saved_searches WHERE id = $1 AND matter_id = $2")
        .bind(id)
        .bind(ctx.id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    if n == 0 {
        return Err(AppError::NotFound(format!(
            "Saved search {id} does not exist."
        )));
    }
    audit(
        &mut *tx,
        ctx.id,
        Some(me.user.id),
        "user",
        "search_delete",
        Some("saved_search"),
        Some(id),
        json!({}),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ------------------------------------------------------------------ batches

const BATCH_JSON: &str = "json_build_object('id', b.id, 'name', b.name, 'kind', b.kind, 'item_count', b.item_count, \
    'coded_count', (SELECT COUNT(*) FROM batch_items bi JOIN codes c ON c.document_id = bi.document_id WHERE bi.batch_id = b.id AND c.responsive IS NOT NULL), \
    'saved_search_id', b.saved_search_id, 'created_at', b.created_at, 'created_by', CASE WHEN u.id IS NULL THEN NULL ELSE json_build_object('id', u.id, 'name', u.name) END)";

pub async fn batches_list(State(st): State<AppState>, _me: CurrentUser) -> AppResult<Json<Value>> {
    let ctx = matter(&st).await?;
    let rows: Vec<Value> = sqlx::query_scalar(&format!("SELECT {BATCH_JSON} FROM batches b LEFT JOIN users u ON u.id = b.created_by WHERE b.matter_id = $1 ORDER BY b.id DESC"))
        .bind(ctx.id)
        .fetch_all(&st.pool)
        .await?;
    Ok(Json(Value::Array(rows)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatchCreate {
    name: String,
    saved_search_id: Option<i64>,
    search: Option<SearchRequest>,
    document_ids: Option<Vec<i64>>,
}

/// Insert a batch with its items (UNNEST, positions 0..). Returns the batch id.
pub async fn insert_batch(
    conn: &mut sqlx::PgConnection,
    matter_id: i64,
    name: &str,
    kind: &str,
    saved: Option<i64>,
    ids: &[i64],
    user: Option<i64>,
) -> AppResult<i64> {
    let bid: i64 = sqlx::query_scalar("INSERT INTO batches (matter_id, name, kind, saved_search_id, item_count, created_by) VALUES ($1, $2, $3, $4, $5, $6) RETURNING id")
        .bind(matter_id)
        .bind(name)
        .bind(kind)
        .bind(saved)
        .bind(ids.len() as i32)
        .bind(user)
        .fetch_one(&mut *conn)
        .await?;
    sqlx::query("INSERT INTO batch_items (batch_id, position, document_id) SELECT $1, (u.o - 1)::int4, u.id FROM UNNEST($2::int8[]) WITH ORDINALITY AS u(id, o)")
        .bind(bid)
        .bind(ids)
        .execute(&mut *conn)
        .await?;
    Ok(bid)
}

pub async fn batches_create(
    State(st): State<AppState>,
    me: CurrentUser,
    ApiJson(b): ApiJson<BatchCreate>,
) -> AppResult<Response> {
    let mut e = FieldErrors::new();
    let name = b.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 120 {
        e.add("name", "Name is required (at most 120 characters).");
    }
    let sources = usize::from(b.saved_search_id.is_some())
        + usize::from(b.search.is_some())
        + usize::from(b.document_ids.is_some());
    if sources != 1 {
        e.add(
            "source",
            "Give exactly one of saved_search_id, search or document_ids.",
        );
    }
    if b.document_ids
        .as_ref()
        .is_some_and(|v| v.is_empty() || v.len() > 20_000)
    {
        e.add("document_ids", "Between 1 and 20000 ids.");
    }
    if let Some(s) = &b.search {
        if let Err(AppError::Validation(m)) = validate_request(s) {
            for (k, v) in m {
                for msg in v {
                    e.add(format!("search.{k}"), msg);
                }
            }
        }
    }
    e.check()?;
    let ctx = matter(&st).await?;
    let (ids, kind) = if let Some(sid) = b.saved_search_id {
        let r = saved_request(&st, ctx.id, sid).await?;
        (primaries(&execute(&st, &ctx, &r).await?), "search")
    } else if let Some(s) = &b.search {
        (primaries(&execute(&st, &ctx, s).await?), "search")
    } else {
        let want = b.document_ids.clone().unwrap_or_default();
        let found: Vec<(i64, i64)> = sqlx::query_as(
            "SELECT d.id, g.primary_document_id FROM documents d JOIN dup_groups g ON g.id = d.dup_group_id WHERE d.id = ANY($1) AND d.matter_id = $2",
        )
        .bind(&want)
        .bind(ctx.id)
        .fetch_all(&st.pool)
        .await?;
        let map: HashMap<i64, i64> = found.into_iter().collect();
        if let Some(missing) = want.iter().find(|i| !map.contains_key(i)) {
            return Err(AppError::NotFound(format!(
                "Document {missing} does not exist."
            )));
        }
        let mut seen = HashSet::new();
        (
            want.iter()
                .map(|i| map[i])
                .filter(|p| seen.insert(*p))
                .collect(),
            "manual",
        )
    };
    let ids: Vec<i64> = ids.into_iter().take(20_000).collect();
    let mut tx = st.pool.begin().await?;
    let bid = insert_batch(
        &mut tx,
        ctx.id,
        &name,
        kind,
        b.saved_search_id,
        &ids,
        Some(me.user.id),
    )
    .await?;
    audit(
        &mut *tx,
        ctx.id,
        Some(me.user.id),
        "user",
        "batch_create",
        Some("batch"),
        Some(bid),
        json!({"items": ids.len()}),
    )
    .await?;
    let v: Value = sqlx::query_scalar(&format!("SELECT {BATCH_JSON} FROM batches b LEFT JOIN users u ON u.id = b.created_by WHERE b.id = $1"))
        .bind(bid)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(v)).into_response())
}

fn item_sql(position: &str) -> String {
    format!(
        "json_build_object('position', {position}, 'doc_id', d.id, 'kind', d.kind, 'subject', CASE WHEN d.kind = 'attachment' THEN COALESCE(d.filename, '') ELSE d.subject END, \
         'from', {FROM_ADDR}, 'date', d.sent_at, 'codes', {CODE_SUMMARY}, 'score', s.score)"
    )
}

pub async fn batch_queue(
    State(st): State<AppState>,
    _me: CurrentUser,
    Path(raw): Path<String>,
    Params(p): Params,
) -> AppResult<Json<Value>> {
    let id = path_id(&raw, "Batch")?;
    let (limit, cur) = (common::limit(&p)?, common::cursor(&p)?);
    let ctx = matter(&st).await?;
    let head: Option<(String, i64, i64)> = sqlx::query_as(
        "SELECT b.name, b.item_count::int8, (SELECT COUNT(*) FROM batch_items bi JOIN codes c ON c.document_id = bi.document_id WHERE bi.batch_id = b.id AND c.responsive IS NOT NULL) \
         FROM batches b WHERE b.id = $1 AND b.matter_id = $2",
    )
    .bind(id)
    .bind(ctx.id)
    .fetch_optional(&st.pool)
    .await?;
    let (name, total, coded) =
        head.ok_or_else(|| AppError::NotFound(format!("Batch {id} does not exist.")))?;
    let rows: Vec<(i32, Value)> = sqlx::query_as(&format!(
        "SELECT bi.position, {} FROM batch_items bi JOIN documents d ON d.id = bi.document_id LEFT JOIN codes c ON c.document_id = d.id \
         LEFT JOIN doc_scores s ON s.model_run_id = $3 AND s.document_id = d.id WHERE bi.batch_id = $1 AND bi.position > $2 ORDER BY bi.position LIMIT $4",
        item_sql("bi.position")
    ))
    .bind(id)
    .bind(cur.unwrap_or(-1) as i32)
    .bind(ctx.run)
    .bind(limit + 1)
    .fetch_all(&st.pool)
    .await?;
    let more = rows.len() as i64 > limit;
    let items: Vec<Value> = rows
        .iter()
        .take(limit as usize)
        .map(|r| r.1.clone())
        .collect();
    let last = rows
        .get((limit as usize).min(rows.len()).wrapping_sub(1))
        .map(|r| i64::from(r.0));
    Ok(Json(json!({
        "source": {"kind": "batch", "batch_id": id, "name": name},
        "coded": coded, "total": total, "items": items, "next_cursor": common::next_cursor(last, more),
    })))
}

/// ORDER BY / keyset for the prioritized queue (score desc, id) or date when untrained.
const UNCODED: &str = "d.matter_id = $1 AND d.is_primary AND NOT EXISTS (SELECT 1 FROM codes cc WHERE cc.document_id = d.id AND cc.responsive IS NOT NULL)";

/// QueueItem objects for `ids`, in order (position 0; callers set it).
async fn hydrate_items(st: &AppState, run: Option<i64>, ids: &[i64]) -> AppResult<Vec<Value>> {
    Ok(sqlx::query_scalar(&format!(
        "SELECT {} FROM UNNEST($1::int8[]) WITH ORDINALITY AS u(id, o) JOIN documents d ON d.id = u.id LEFT JOIN codes c ON c.document_id = d.id \
         LEFT JOIN doc_scores s ON s.model_run_id = $2 AND s.document_id = d.id ORDER BY u.o",
        item_sql("0")
    ))
    .bind(ids)
    .bind(run)
    .fetch_all(&st.pool)
    .await?)
}

async fn counts(st: &AppState, matter_id: i64) -> AppResult<(i64, i64)> {
    Ok(sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM documents WHERE matter_id = $1 AND is_primary), (SELECT COUNT(*) FROM codes WHERE matter_id = $1 AND responsive IS NOT NULL)",
    )
    .bind(matter_id)
    .fetch_one(&st.pool)
    .await?)
}

pub async fn prioritized(
    State(st): State<AppState>,
    _me: CurrentUser,
    Params(p): Params,
) -> AppResult<Json<Value>> {
    let (limit, cur) = (common::limit(&p)?, common::cursor(&p)?);
    let ctx = matter(&st).await?;
    let offset = cur.unwrap_or(0).max(0);
    // Phase 1: ids in queue order (doc_scores rank index when trained); phase 2: hydrate.
    let sql = if ctx.run.is_some() {
        format!(
            "SELECT s.document_id FROM doc_scores s JOIN documents d ON d.id = s.document_id WHERE s.model_run_id = $2 AND {UNCODED} \
             ORDER BY s.score DESC, s.document_id OFFSET $3 LIMIT $4"
        )
    } else {
        format!("SELECT d.id FROM documents d WHERE {UNCODED} AND $2::int8 IS NULL ORDER BY d.sent_at NULLS LAST, d.id OFFSET $3 LIMIT $4")
    };
    let ids: Vec<i64> = sqlx::query_scalar(&sql)
        .bind(ctx.id)
        .bind(ctx.run)
        .bind(offset)
        .bind(limit + 1)
        .fetch_all(&st.pool)
        .await?;
    let rows = hydrate_items(&st, ctx.run, &ids).await?;
    let more = rows.len() as i64 > limit;
    let items: Vec<Value> = rows
        .into_iter()
        .take(limit as usize)
        .enumerate()
        .map(|(i, mut v)| {
            v["position"] = json!(offset + i as i64);
            v
        })
        .collect();
    let (total, coded) = counts(&st, ctx.id).await?;
    Ok(Json(json!({
        "source": {"kind": "prioritized", "batch_id": null, "name": "Prioritized queue"},
        "coded": coded, "total": total, "items": items, "next_cursor": common::next_cursor(Some(offset + limit), more),
    })))
}

pub async fn next(
    State(st): State<AppState>,
    _me: CurrentUser,
    Params(p): Params,
) -> AppResult<Json<Value>> {
    let batch = common::id_param(&p, "batch_id")?;
    let after = common::id_param(&p, "after_doc_id")?;
    let uncoded_only = common::bool_param(&p, "uncoded_only")?.unwrap_or(false);
    let prev = match p.get("direction").map(String::as_str) {
        None | Some("next") => false,
        Some("prev") => true,
        Some(_) => return Err(AppError::field("direction", "Must be next or prev.")),
    };
    let q = p.get("q").cloned().unwrap_or_default();
    if q.len() > 2000 {
        return Err(AppError::field("q", "At most 2000 characters."));
    }
    let ctx = matter(&st).await?;
    let (item, coded, total): (Option<(i64, Value)>, i64, i64) = if let Some(bid) = batch {
        let head: Option<(i64, i64)> = sqlx::query_as(
            "SELECT b.item_count::int8, (SELECT COUNT(*) FROM batch_items bi JOIN codes c ON c.document_id = bi.document_id WHERE bi.batch_id = b.id AND c.responsive IS NOT NULL) \
             FROM batches b WHERE b.id = $1 AND b.matter_id = $2",
        )
        .bind(bid)
        .bind(ctx.id)
        .fetch_optional(&st.pool)
        .await?;
        let (total, coded) =
            head.ok_or_else(|| AppError::NotFound(format!("Batch {bid} does not exist.")))?;
        let pos: Option<i32> = match after {
            Some(a) => {
                let pr = common::doc_primary(&st.pool, ctx.id, a).await?;
                sqlx::query_scalar(
                    "SELECT position FROM batch_items WHERE batch_id = $1 AND document_id = $2",
                )
                .bind(bid)
                .bind(pr)
                .fetch_optional(&st.pool)
                .await?
            }
            None => None,
        };
        let (cmp, ord) = if prev { ("<", "DESC") } else { (">", "") };
        let start = pos.unwrap_or(if prev { i32::MAX } else { -1 });
        let unc = if uncoded_only {
            "AND NOT EXISTS (SELECT 1 FROM codes cc WHERE cc.document_id = d.id AND cc.responsive IS NOT NULL)"
        } else {
            ""
        };
        let row: Option<(i64, Value)> = sqlx::query_as(&format!(
            "SELECT d.id, {} FROM batch_items bi JOIN documents d ON d.id = bi.document_id LEFT JOIN codes c ON c.document_id = d.id \
             LEFT JOIN doc_scores s ON s.model_run_id = $3 AND s.document_id = d.id WHERE bi.batch_id = $1 AND bi.position {cmp} $2 {unc} \
             ORDER BY bi.position {ord} LIMIT 1",
            item_sql("bi.position")
        ))
        .bind(bid)
        .bind(start)
        .bind(ctx.run)
        .fetch_optional(&st.pool)
        .await?;
        (row, coded, total)
    } else {
        let (total, coded) = counts(&st, ctx.id).await?;
        // Keyset on (score desc, id asc) or (date asc, id asc) relative to after_doc_id.
        let (key_s, key_t, key_id): (Option<f32>, Option<chrono::DateTime<chrono::Utc>>, i64) =
            match after {
                Some(a) => {
                    let pr = common::doc_primary(&st.pool, ctx.id, a).await?;
                    sqlx::query_as("SELECT (SELECT score FROM doc_scores WHERE model_run_id = $2 AND document_id = d.id), d.sent_at, d.id FROM documents d WHERE d.id = $1")
                    .bind(pr)
                    .bind(ctx.run)
                    .fetch_one(&st.pool)
                    .await?
                }
                None => (None, None, 0),
            };
        let has_after = after.is_some();
        let (cond, order) = match (ctx.run.is_some(), prev) {
            (true, false) => ("($4 = false OR s.score < $5 OR (s.score = $5 AND s.document_id > $7))", "s.score DESC, s.document_id"),
            (true, true) => ("($4 = true AND (s.score > $5 OR (s.score = $5 AND s.document_id < $7)))", "s.score, s.document_id DESC"),
            (false, false) => ("($4 = false OR (COALESCE(d.sent_at, 'epoch'), d.id) > (COALESCE($6, 'epoch'::timestamptz), $7))", "COALESCE(d.sent_at, 'epoch'), d.id"),
            (false, true) => ("($4 = true AND (COALESCE(d.sent_at, 'epoch'), d.id) < (COALESCE($6, 'epoch'::timestamptz), $7))", "COALESCE(d.sent_at, 'epoch') DESC, d.id DESC"),
        };
        let from = if ctx.run.is_some() {
            "doc_scores s JOIN documents d ON d.id = s.document_id AND s.model_run_id = $2"
        } else {
            "documents d"
        };
        let next_id: Option<i64> = sqlx::query_scalar(&format!(
            "SELECT d.id FROM {from} WHERE {UNCODED} AND $3 AND ($2::int8 IS NULL OR $2 IS NOT NULL) AND {cond} ORDER BY {order} LIMIT 1"
        ))
        .bind(ctx.id)
        .bind(ctx.run)
        .bind(true)
        .bind(has_after)
        .bind(key_s.unwrap_or(-1.0))
        .bind(key_t)
        .bind(key_id)
        .fetch_optional(&st.pool)
        .await?;
        let row = match next_id {
            Some(nid) => hydrate_items(&st, ctx.run, &[nid])
                .await?
                .into_iter()
                .next()
                .map(|mut v| {
                    v["position"] = json!(coded);
                    (nid, v)
                }),
            None => None,
        };
        (row, coded, total)
    };
    let (item, document) = match item {
        Some((id, v)) => {
            let doc = crate::http::documents::document_json(
                &st,
                &ctx,
                id,
                Some(q.as_str()).filter(|s| !s.trim().is_empty()),
            )
            .await?;
            (v, doc)
        }
        None => (Value::Null, Value::Null),
    };
    Ok(Json(
        json!({"coded": coded, "total": total, "item": item, "document": document}),
    ))
}
