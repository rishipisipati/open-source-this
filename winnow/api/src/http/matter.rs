//! Matter, summary, reindex, jobs, audit, model card/training and the demo reviewer.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use rand_chacha::rand_core::{RngCore, SeedableRng};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::error::{AppError, AppResult, FieldErrors};
use crate::http::auth::CurrentUser;
use crate::http::common::{self, audit, matter};
use crate::http::{path_id, ApiJson, AppState, Params};
use crate::jobs;
use crate::search::INDEX_SCHEMA_VERSION;
use crate::store::codes::{CodeValues, Target};

pub async fn get_matter(State(st): State<AppState>, _me: CurrentUser) -> AppResult<Json<Value>> {
    let ctx = matter(&st).await?;
    let v: Value = sqlx::query_scalar(
        "SELECT json_build_object('id', id, 'name', name, 'corpus_kind', CASE WHEN is_demo THEN 'generated' ELSE 'imported' END, 'created_at', created_at) FROM matters WHERE id = $1",
    )
    .bind(ctx.id)
    .fetch_one(&st.pool)
    .await?;
    Ok(Json(v))
}

pub async fn summary(State(st): State<AppState>, _me: CurrentUser) -> AppResult<Json<Value>> {
    let ctx = matter(&st).await?;
    let mut v: Value = sqlx::query_scalar(
        "WITH d AS (SELECT kind, is_primary, is_inclusive, thread_id, near_dup_group_id FROM documents WHERE matter_id = $1) \
         SELECT json_build_object('matter_id', $1::int8, \
           'messages', (SELECT COUNT(*) FROM d WHERE kind = 'message'), 'attachments', (SELECT COUNT(*) FROM d WHERE kind = 'attachment'), \
           'families', (SELECT COUNT(*) FROM d WHERE kind = 'message'), 'threads', (SELECT COUNT(*) FROM threads WHERE matter_id = $1), \
           'inclusive_messages', (SELECT COUNT(*) FROM d WHERE kind = 'message' AND is_primary AND is_inclusive AND thread_id IS NOT NULL), \
           'total_copies', (SELECT COUNT(*) FROM d), 'unique_documents', (SELECT COUNT(*) FROM d WHERE is_primary), \
           'near_dup_groups', (SELECT COUNT(*) FROM near_dup_groups WHERE matter_id = $1), \
           'near_dup_members', (SELECT COUNT(*) FROM d WHERE near_dup_group_id IS NOT NULL), \
           'privilege_suggested', (SELECT COUNT(DISTINCT h.document_id) FROM privilege_hits h JOIN documents x ON x.id = h.document_id \
               WHERE x.matter_id = $1 AND NOT EXISTS (SELECT 1 FROM codes c WHERE c.document_id = h.document_id)), \
           'privilege_confirmed', (SELECT COUNT(*) FROM codes WHERE matter_id = $1 AND privileged IS NOT NULL), \
           'coded', (SELECT COUNT(*) FROM codes WHERE matter_id = $1 AND responsive IS NOT NULL), \
           'custodians', (SELECT COALESCE(json_agg(json_build_object('id', c.id, 'name', c.name, 'email', c.email, \
               'messages', (SELECT COUNT(*) FROM documents x WHERE x.custodian_id = c.id AND x.kind = 'message'), \
               'attachments', (SELECT COUNT(*) FROM documents x WHERE x.custodian_id = c.id AND x.kind = 'attachment'), \
               'unique_documents', (SELECT COUNT(*) FROM documents x WHERE x.custodian_id = c.id AND x.is_primary)) ORDER BY c.name), '[]'::json) \
             FROM custodians c WHERE c.matter_id = $1), \
           'index', (SELECT json_build_object('schema_version', index_schema_version, 'built_at', index_built_at, 'doc_count', index_doc_count, 'stale', false) FROM matters WHERE id = $1))",
    )
    .bind(ctx.id)
    .fetch_one(&st.pool)
    .await?;
    let total = v["total_copies"].as_i64().unwrap_or(0);
    let unique = v["unique_documents"].as_i64().unwrap_or(0);
    v["exact_dup_copies"] = json!(total - unique);
    v["exact_dup_savings_pct"] = json!(if total == 0 {
        0.0
    } else {
        ((total - unique) as f64 * 1000.0 / total as f64).round() / 10.0
    });
    let stale = v["index"]["schema_version"].as_i64() != Some(i64::from(INDEX_SCHEMA_VERSION))
        || v["index"]["doc_count"].as_i64() != Some(total)
        || !st.index.is_ready_for(ctx.id);
    v["index"]["stale"] = json!(stale);
    Ok(Json(v))
}

pub async fn reindex(State(st): State<AppState>, me: CurrentUser) -> AppResult<Response> {
    common::require_admin(&st, me.user.id).await?;
    let ctx = matter(&st).await?;
    let job = jobs::create_pool(&st.pool, ctx.id, "reindex", Some(me.user.id)).await?;
    audit(
        &st.pool,
        ctx.id,
        Some(me.user.id),
        "user",
        "reindex",
        Some("job"),
        Some(job),
        json!({}),
    )
    .await?;
    let (pool, index) = (st.pool.clone(), st.index.clone());
    jobs::spawn(st.pool.clone(), job, async move {
        let last = std::sync::Mutex::new(std::time::Instant::now());
        let (p2, tx) = (pool.clone(), tokio::runtime::Handle::current());
        let progress = move |done: i64, total: i64| {
            if let Ok(mut l) = last.lock() {
                if l.elapsed().as_millis() >= 500 || done == total {
                    *l = std::time::Instant::now();
                    let p = p2.clone();
                    tx.spawn(async move { jobs::progress(&p, job, done, total).await });
                }
            }
        };
        let n = index.rebuild(&pool, ctx.id, Some(&progress)).await?;
        jobs::progress(&pool, job, n, n).await;
        Ok(format!("{n} documents indexed"))
    });
    let v = jobs::get(&st.pool, ctx.id, job)
        .await?
        .ok_or_else(|| AppError::internal("job vanished"))?;
    Ok((StatusCode::ACCEPTED, Json(v)).into_response())
}

pub async fn job(
    State(st): State<AppState>,
    _me: CurrentUser,
    Path(raw): Path<String>,
) -> AppResult<Json<Value>> {
    let id = path_id(&raw, "Job")?;
    let ctx = matter(&st).await?;
    jobs::get(&st.pool, ctx.id, id)
        .await?
        .map(Json)
        .ok_or_else(|| AppError::NotFound(format!("Job {id} does not exist.")))
}

const ACTIONS: [&str; 17] = [
    "code",
    "code_family",
    "batch_create",
    "search_save",
    "search_delete",
    "train",
    "validation_create",
    "validation_record",
    "validation_complete",
    "production_create",
    "production_download",
    "privlog_create",
    "privlog_update",
    "privlog_delete",
    "reindex",
    "ingest",
    "auto_review",
];

pub async fn audit_list(
    State(st): State<AppState>,
    _me: CurrentUser,
    Params(p): Params,
) -> AppResult<Json<Value>> {
    let (limit, cur) = (common::limit(&p)?, common::cursor(&p)?);
    let user = common::id_param(&p, "user_id")?;
    let action = p.get("action").filter(|s| !s.is_empty()).cloned();
    if action
        .as_ref()
        .is_some_and(|a| !ACTIONS.contains(&a.as_str()))
    {
        return Err(AppError::field("action", "Unknown action."));
    }
    let since = match p.get("since").filter(|s| !s.is_empty()) {
        Some(s) => Some(
            chrono::DateTime::parse_from_rfc3339(s)
                .map_err(|_| AppError::field("since", "Use an RFC 3339 timestamp."))?
                .to_utc(),
        ),
        None => None,
    };
    let ctx = matter(&st).await?;
    let rows: Vec<(i64, Value)> = sqlx::query_as(
        "SELECT a.id, json_build_object('id', a.id, 'at', a.created_at, 'user', CASE WHEN u.id IS NULL THEN NULL ELSE json_build_object('id', u.id, 'name', u.name) END, \
           'actor', a.actor, 'action', a.action, 'target_kind', a.target_kind, 'target_id', a.target_id, 'detail', a.detail) \
         FROM audit_log a LEFT JOIN users u ON u.id = a.user_id WHERE a.matter_id = $1 AND ($2::int8 IS NULL OR a.user_id = $2) AND ($3::text IS NULL OR a.action = $3) \
           AND ($4::timestamptz IS NULL OR a.created_at >= $4) AND ($5::int8 IS NULL OR a.id < $5) ORDER BY a.id DESC LIMIT $6",
    )
    .bind(ctx.id)
    .bind(user)
    .bind(action)
    .bind(since)
    .bind(cur)
    .bind(limit + 1)
    .fetch_all(&st.pool)
    .await?;
    let more = rows.len() as i64 > limit;
    let page: Vec<&(i64, Value)> = rows.iter().take(limit as usize).collect();
    Ok(Json(
        json!({"items": page.iter().map(|r| r.1.clone()).collect::<Vec<_>>(), "next_cursor": common::next_cursor(page.last().map(|r| r.0), more)}),
    ))
}

pub async fn model_card(State(st): State<AppState>, _me: CurrentUser) -> AppResult<Json<Value>> {
    let ctx = matter(&st).await?;
    let running: Option<i64> = sqlx::query_scalar("SELECT id FROM jobs WHERE matter_id = $1 AND kind = 'train' AND status IN ('queued', 'running') ORDER BY id DESC LIMIT 1")
        .bind(ctx.id)
        .fetch_optional(&st.pool)
        .await?;
    let run: Option<Value> = match ctx.run {
        Some(r) => sqlx::query_scalar(
            "SELECT json_build_object('id', id, 'trained_on', trained_on, 'positives', positives, 'negatives', negatives, 'created_at', created_at, \
               'feature_dims', feature_dims, '_hist', histogram, '_pos', top_positive, '_neg', top_negative) FROM model_runs WHERE id = $1",
        )
        .bind(r)
        .fetch_optional(&st.pool)
        .await?,
        None => None,
    };
    let (codes_total, since): (i64, i32) = sqlx::query_as("SELECT (SELECT COUNT(*) FROM codes WHERE matter_id = $1 AND responsive IS NOT NULL), codes_since_train FROM matters WHERE id = $1")
        .bind(ctx.id)
        .fetch_one(&st.pool)
        .await?;
    let job = match running {
        Some(j) => jobs::get(&st.pool, ctx.id, j).await?.unwrap_or(Value::Null),
        None => Value::Null,
    };
    let status = if running.is_some() {
        "training"
    } else if run.is_some() {
        "ready"
    } else {
        "untrained"
    };
    let (hist, pos, neg, run) = match run {
        Some(mut r) => {
            let (h, p, n) = match r.as_object_mut() {
                Some(o) => (
                    o.remove("_hist").unwrap_or_default(),
                    o.remove("_pos").unwrap_or_default(),
                    o.remove("_neg").unwrap_or_default(),
                ),
                None => Default::default(),
            };
            (h, p, n, r)
        }
        None => (json!([]), json!([]), json!([]), Value::Null),
    };
    Ok(Json(json!({
        "status": status, "min_codes": crate::domain::model::MIN_CODES, "codes_total": codes_total, "codes_since_train": since,
        "run": run, "histogram": hist, "top_positive": pos, "top_negative": neg, "job": job,
    })))
}

pub async fn train(State(st): State<AppState>, me: CurrentUser) -> AppResult<Response> {
    let ctx = matter(&st).await?;
    let (n, pos, neg) = crate::train::label_counts(&st.pool, ctx.id).await?;
    if n < crate::domain::model::MIN_CODES || pos == 0 || neg == 0 {
        return Err(AppError::field(
            "codes",
            format!("Training needs at least {} coded documents including both responsive and not responsive (have {n}).", crate::domain::model::MIN_CODES),
        ));
    }
    let job = crate::train::start(&st.pool, ctx.id, Some(me.user.id)).await?;
    let v = jobs::get(&st.pool, ctx.id, job)
        .await?
        .ok_or_else(|| AppError::internal("job vanished"))?;
    Ok((StatusCode::ACCEPTED, Json(v)).into_response())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AutoReview {
    count: i64,
    error_rate: Option<f64>,
    batch_id: Option<i64>,
}

/// Next `count` uncoded queue documents (batch order, or prioritized order).
pub async fn queue_ids(
    conn: &mut sqlx::PgConnection,
    matter_id: i64,
    run: Option<i64>,
    batch: Option<i64>,
    count: i64,
) -> AppResult<Vec<i64>> {
    let unc = "NOT EXISTS (SELECT 1 FROM codes c WHERE c.document_id = d.id AND c.responsive IS NOT NULL)";
    Ok(match batch {
        Some(b) => sqlx::query_scalar(&format!(
            "SELECT d.id FROM batch_items bi JOIN documents d ON d.id = bi.document_id WHERE bi.batch_id = $1 AND {unc} ORDER BY bi.position LIMIT $2"
        ))
        .bind(b)
        .bind(count)
        .fetch_all(&mut *conn)
        .await?,
        None => sqlx::query_scalar(&format!(
            "SELECT d.id FROM documents d LEFT JOIN doc_scores s ON s.model_run_id = $2 AND s.document_id = d.id WHERE d.matter_id = $1 AND d.is_primary AND {unc} \
             ORDER BY CASE WHEN $2::int8 IS NULL THEN 0 ELSE -COALESCE(s.score, -1) END, d.sent_at NULLS LAST, d.id LIMIT $3"
        ))
        .bind(matter_id)
        .bind(run)
        .bind(count)
        .fetch_all(&mut *conn)
        .await?,
    })
}

/// Code `ids` from corpus_truth, flipping each label with probability `error_rate` (ChaCha seeded).
/// Same store path as PUT codes, actor `demo-reviewer`. Returns the number coded.
pub async fn demo_code(
    conn: &mut sqlx::PgConnection,
    matter_id: i64,
    user_id: Option<i64>,
    ids: &[i64],
    error_rate: f64,
    seed: u64,
    batch: Option<i64>,
) -> AppResult<usize> {
    let truth: Vec<(i64, bool, bool, bool)> = sqlx::query_as("SELECT document_id, responsive, privileged, hot FROM corpus_truth WHERE document_id = ANY($1)")
        .bind(ids)
        .fetch_all(&mut *conn)
        .await?;
    let truth: std::collections::HashMap<i64, (bool, bool, bool)> = truth
        .into_iter()
        .map(|(d, r, p, h)| (d, (r, p, h)))
        .collect();
    let mut rng = rand_chacha::ChaCha8Rng::seed_from_u64(seed);
    let mut groups: std::collections::BTreeMap<(bool, bool, bool), Vec<i64>> =
        std::collections::BTreeMap::new();
    for id in ids {
        let Some(&(r, p, h)) = truth.get(id) else {
            continue;
        };
        let flip = (rng.next_u64() as f64 / u64::MAX as f64) < error_rate;
        groups.entry((r != flip, p, h && r)).or_default().push(*id);
    }
    let mut n = 0;
    for ((r, p, h), docs) in groups {
        let targets: Vec<Target> = docs
            .iter()
            .map(|&d| Target {
                doc_id: d,
                via_family_of: None,
            })
            .collect();
        let v = CodeValues {
            responsive: Some(r),
            privileged: p.then(|| "attorney_client".to_string()),
            hot: h,
            note: String::new(),
            tags: vec![],
        };
        crate::store::codes::write(conn, matter_id, user_id, true, &targets, &v, batch).await?;
        sqlx::query(
            "INSERT INTO audit_log (matter_id, user_id, actor, action, target_kind, target_id, detail) \
             SELECT $1, $2, 'demo-reviewer', 'code', 'document', u.id, $4 FROM UNNEST($3::int8[]) AS u(id)",
        )
        .bind(matter_id)
        .bind(user_id)
        .bind(&docs)
        .bind(json!({"responsive": r, "privileged": p.then_some("attorney_client"), "hot": h}))
        .execute(&mut *conn)
        .await?;
        n += docs.len();
    }
    Ok(n)
}

pub async fn auto_review(
    State(st): State<AppState>,
    me: CurrentUser,
    ApiJson(b): ApiJson<AutoReview>,
) -> AppResult<Response> {
    let mut e = FieldErrors::new();
    if !(1..=5000).contains(&b.count) {
        e.add("count", "Must be from 1 to 5000.");
    }
    let rate = b.error_rate.unwrap_or(0.05);
    if !(0.0..=0.5).contains(&rate) {
        e.add("error_rate", "Must be from 0 to 0.5.");
    }
    e.check()?;
    let ctx = matter(&st).await?;
    if !ctx.is_demo {
        return Err(AppError::conflict(
            "not-demo",
            "Demo corpus only",
            "The demo reviewer needs the generated corpus (ground truth).",
        ));
    }
    if let Some(bid) = b.batch_id {
        let ok: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM batches WHERE id = $1 AND matter_id = $2)",
        )
        .bind(bid)
        .bind(ctx.id)
        .fetch_one(&st.pool)
        .await?;
        if !ok {
            return Err(AppError::field("batch_id", "No such batch."));
        }
    }
    let job = jobs::create_pool(&st.pool, ctx.id, "auto_review", Some(me.user.id)).await?;
    let (pool, uid) = (st.pool.clone(), me.user.id);
    jobs::spawn(st.pool.clone(), job, async move {
        let mut done = 0usize;
        jobs::progress(&pool, job, 0, b.count).await;
        while (done as i64) < b.count {
            let mut tx = pool.begin().await?;
            let ids = queue_ids(
                &mut tx,
                ctx.id,
                ctx.run,
                b.batch_id,
                (b.count - done as i64).min(200),
            )
            .await?;
            if ids.is_empty() {
                break;
            }
            done += demo_code(
                &mut tx,
                ctx.id,
                Some(uid),
                &ids,
                rate,
                job as u64 * 7919 + done as u64,
                b.batch_id,
            )
            .await?;
            tx.commit().await?;
            jobs::progress(&pool, job, done as i64, b.count).await;
        }
        audit(
            &pool,
            ctx.id,
            Some(uid),
            "demo-reviewer",
            "auto_review",
            Some("job"),
            Some(job),
            json!({"coded": done, "error_rate": rate}),
        )
        .await?;
        let since: i32 = sqlx::query_scalar("SELECT codes_since_train FROM matters WHERE id = $1")
            .bind(ctx.id)
            .fetch_one(&pool)
            .await?;
        if i64::from(since) >= crate::domain::model::MIN_CODES {
            let _ = crate::train::start(&pool, ctx.id, None).await;
        }
        Ok(format!("{done} documents coded by the demo reviewer"))
    });
    let v = jobs::get(&st.pool, ctx.id, job)
        .await?
        .ok_or_else(|| AppError::internal("job vanished"))?;
    Ok((StatusCode::ACCEPTED, Json(v)).into_response())
}
