//! Elusion tests: freeze the null set, draw a seeded sample, record judgements, show the arithmetic.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::domain::elusion;
use crate::error::{AppError, AppResult, FieldErrors};
use crate::http::auth::CurrentUser;
use crate::http::common::{audit, matter};
use crate::http::{path_id, ApiJson, AppState};

#[derive(sqlx::FromRow)]
struct VRow {
    id: i64,
    status: String,
    model_run_id: i64,
    cutoff: f32,
    batch_id: Option<i64>,
    null_set_size: i32,
    sample_size: i32,
    reviewed_responsive: i32,
    created_at: chrono::DateTime<chrono::Utc>,
    completed_at: Option<chrono::DateTime<chrono::Utc>>,
    recorded: i64,
    hits: i64,
    is_demo: bool,
}

async fn load(
    db: impl sqlx::PgExecutor<'_>,
    matter_id: i64,
    id: Option<i64>,
) -> AppResult<Vec<VRow>> {
    Ok(sqlx::query_as(
        "SELECT v.id, v.status, v.model_run_id, v.cutoff, v.batch_id, v.null_set_size, v.sample_size, v.reviewed_responsive, v.created_at, v.completed_at, \
           (SELECT COUNT(*) FROM validation_items i WHERE i.validation_id = v.id AND i.responsive IS NOT NULL) AS recorded, \
           (SELECT COUNT(*) FROM validation_items i WHERE i.validation_id = v.id AND i.responsive) AS hits, m.is_demo \
         FROM validations v JOIN matters m ON m.id = v.matter_id WHERE v.matter_id = $1 AND ($2::int8 IS NULL OR v.id = $2) ORDER BY v.id DESC",
    )
    .bind(matter_id)
    .bind(id)
    .fetch_all(db)
    .await?)
}

async fn to_json(pool: &sqlx::PgPool, matter_id: i64, v: &VRow) -> AppResult<Value> {
    let complete = v.status == "complete" || v.recorded >= i64::from(v.sample_size);
    let result = complete.then(|| {
        elusion::result(
            v.null_set_size as u64,
            v.sample_size as u64,
            v.hits as u64,
            v.reviewed_responsive as u64,
        )
    });
    let actual = if v.is_demo && v.status == "complete" {
        let (found, all): (i64, i64) = sqlx::query_as(
            "SELECT COUNT(*) FILTER (WHERE c.responsive), COUNT(*) FROM corpus_truth t JOIN documents d ON d.id = t.document_id \
             LEFT JOIN codes c ON c.document_id = d.id WHERE t.matter_id = $1 AND t.responsive AND d.is_primary",
        )
        .bind(matter_id)
        .fetch_one(pool)
        .await?;
        (all > 0).then(|| json!({"value": found as f64 / all as f64, "label": "demo corpus only"}))
    } else {
        None
    };
    Ok(json!({
        "id": v.id, "status": v.status, "model_run_id": v.model_run_id, "cutoff": (f64::from(v.cutoff) * 1000.0).round() / 1000.0, "batch_id": v.batch_id,
        "null_set_size": v.null_set_size, "sample_size": v.sample_size, "recorded": v.recorded, "hits": v.hits,
        "produced_responsive": v.reviewed_responsive, "result": result, "actual_recall": actual,
        "created_at": v.created_at, "completed_at": v.completed_at,
    }))
}

async fn one(st: &AppState, matter_id: i64, id: i64) -> AppResult<Value> {
    let rows = load(&st.pool, matter_id, Some(id)).await?;
    let v = rows
        .first()
        .ok_or_else(|| AppError::NotFound(format!("Validation {id} does not exist.")))?;
    to_json(&st.pool, matter_id, v).await
}

pub async fn list(State(st): State<AppState>, _me: CurrentUser) -> AppResult<Json<Value>> {
    let ctx = matter(&st).await?;
    let mut out = Vec::new();
    for v in load(&st.pool, ctx.id, None).await? {
        out.push(to_json(&st.pool, ctx.id, &v).await?);
    }
    Ok(Json(Value::Array(out)))
}

pub async fn get(
    State(st): State<AppState>,
    _me: CurrentUser,
    Path(raw): Path<String>,
) -> AppResult<Json<Value>> {
    let id = path_id(&raw, "Validation")?;
    let ctx = matter(&st).await?;
    Ok(Json(one(&st, ctx.id, id).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Create {
    sample_size: i64,
    cutoff: Option<f64>,
}

pub async fn create(
    State(st): State<AppState>,
    me: CurrentUser,
    ApiJson(b): ApiJson<Create>,
) -> AppResult<Response> {
    let mut e = FieldErrors::new();
    if !(10..=5000).contains(&b.sample_size) {
        e.add("sample_size", "Must be from 10 to 5000.");
    }
    let cutoff = b.cutoff.unwrap_or(0.5);
    if !(0.0..=1.0).contains(&cutoff) {
        e.add("cutoff", "Must be from 0 to 1.");
    }
    e.check()?;
    let ctx = matter(&st).await?;
    let run = ctx.run.ok_or_else(|| {
        AppError::field(
            "model",
            "Train the relevance model before running an elusion test.",
        )
    })?;
    let mut tx = st.pool.begin().await?;
    let null_set: Vec<i64> = sqlx::query_scalar(
        "SELECT d.id FROM doc_scores s JOIN documents d ON d.id = s.document_id WHERE s.model_run_id = $1 AND d.matter_id = $2 AND d.is_primary AND s.score < $3 \
           AND NOT EXISTS (SELECT 1 FROM codes c WHERE c.document_id = d.id AND c.responsive IS NOT NULL) ORDER BY d.id",
    )
    .bind(run)
    .bind(ctx.id)
    .bind(cutoff as f32)
    .fetch_all(&mut *tx)
    .await?;
    if b.sample_size as usize > null_set.len() {
        return Err(AppError::field(
            "sample_size",
            format!("The null set has only {} documents.", null_set.len()),
        ));
    }
    let r: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM codes WHERE matter_id = $1 AND responsive")
            .bind(ctx.id)
            .fetch_one(&mut *tx)
            .await?;
    let nth: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM validations WHERE matter_id = $1")
        .bind(ctx.id)
        .fetch_one(&mut *tx)
        .await?;
    let seed = 42 + (nth as u64 + 1) * 1_000_003 + run as u64;
    let sample = elusion::sample(&null_set, b.sample_size as usize, seed);
    let name = format!("Elusion test {}", nth + 1);
    let bid = crate::http::searching::insert_batch(
        &mut tx,
        ctx.id,
        &name,
        "validation",
        None,
        &sample,
        Some(me.user.id),
    )
    .await?;
    let vid: i64 = sqlx::query_scalar(
        "INSERT INTO validations (matter_id, model_run_id, batch_id, cutoff, null_set_size, sample_size, seed, reviewed_responsive, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING id",
    )
    .bind(ctx.id)
    .bind(run)
    .bind(bid)
    .bind(cutoff as f32)
    .bind(null_set.len() as i32)
    .bind(b.sample_size as i32)
    .bind(seed as i64)
    .bind(r as i32)
    .bind(me.user.id)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO validation_items (validation_id, position, document_id) SELECT $1, (u.o - 1)::int4, u.id FROM UNNEST($2::int8[]) WITH ORDINALITY AS u(id, o)")
        .bind(vid)
        .bind(&sample)
        .execute(&mut *tx)
        .await?;
    audit(
        &mut *tx,
        ctx.id,
        Some(me.user.id),
        "user",
        "validation_create",
        Some("validation"),
        Some(vid),
        json!({"null_set": null_set.len(), "sample": b.sample_size, "seed": seed}),
    )
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(one(&st, ctx.id, vid).await?)).into_response())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    responsive: bool,
}

pub async fn record(
    State(st): State<AppState>,
    me: CurrentUser,
    Path((raw, raw_doc)): Path<(String, String)>,
    ApiJson(b): ApiJson<Record>,
) -> AppResult<Json<Value>> {
    let id = path_id(&raw, "Validation")?;
    let doc = path_id(&raw_doc, "Document")?;
    let ctx = matter(&st).await?;
    let mut tx = st.pool.begin().await?;
    let status: Option<String> = sqlx::query_scalar(
        "SELECT status FROM validations WHERE id = $1 AND matter_id = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(ctx.id)
    .fetch_optional(&mut *tx)
    .await?;
    let status =
        status.ok_or_else(|| AppError::NotFound(format!("Validation {id} does not exist.")))?;
    if status == "complete" {
        return Err(AppError::conflict(
            "validation-complete",
            "Already complete",
            "This elusion test is complete; its sample is frozen.",
        ));
    }
    let n = sqlx::query("UPDATE validation_items SET responsive = $3, recorded_by = $4, recorded_at = now() WHERE validation_id = $1 AND document_id = $2")
        .bind(id)
        .bind(doc)
        .bind(b.responsive)
        .bind(me.user.id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    if n == 0 {
        return Err(AppError::NotFound(format!(
            "Document {doc} is not in this sample."
        )));
    }
    audit(
        &mut *tx,
        ctx.id,
        Some(me.user.id),
        "user",
        "validation_record",
        Some("document"),
        Some(doc),
        json!({"validation_id": id, "responsive": b.responsive}),
    )
    .await?;
    crate::store::codes::maybe_complete_validation(&mut tx, ctx.id, id, Some(me.user.id)).await?;
    tx.commit().await?;
    Ok(Json(one(&st, ctx.id, id).await?))
}
