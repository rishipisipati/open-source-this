//! Relevance model training job: read primaries + codes, fit TF-IDF + logistic regression (CPU in
//! spawn_blocking), store the run, every primary's score and top-8 explanation (UNNEST), keep only
//! the current and previous run's scores.

use serde_json::{json, Value};
use sqlx::PgPool;
use std::collections::HashMap;

use crate::domain::model::{self, Model, Sparse, Vectorizer};
use crate::error::{AppError, AppResult};

pub struct Trained {
    pub run_id: i64,
    pub trained_on: usize,
}

fn wt(names: &HashMap<u32, String>, s: u32, w: f64) -> Value {
    json!({"term": names.get(&s).cloned().unwrap_or_else(|| format!("#{s}")), "weight": (w * 10_000.0).round() / 10_000.0})
}

/// Codes usable for training: (total, positives, negatives).
pub async fn label_counts(pool: &PgPool, matter_id: i64) -> AppResult<(i64, i64, i64)> {
    Ok(sqlx::query_as(
        "SELECT COUNT(*), COUNT(*) FILTER (WHERE responsive), COUNT(*) FILTER (WHERE NOT responsive) FROM codes WHERE matter_id = $1 AND responsive IS NOT NULL",
    )
    .bind(matter_id)
    .fetch_one(pool)
    .await?)
}

pub async fn train(
    pool: &PgPool,
    matter_id: i64,
    job_id: Option<i64>,
    user_id: Option<i64>,
) -> AppResult<Trained> {
    let t0 = std::time::Instant::now();
    let docs: Vec<(i64, String)> = sqlx::query_as(
        "SELECT id, subject || ' ' || COALESCE(filename, '') || ' ' || body_text FROM documents WHERE matter_id = $1 AND is_primary ORDER BY id",
    )
    .bind(matter_id)
    .fetch_all(pool)
    .await?;
    let labels: HashMap<i64, bool> = sqlx::query_as::<_, (i64, bool)>(
        "SELECT document_id, responsive FROM codes WHERE matter_id = $1 AND responsive IS NOT NULL",
    )
    .bind(matter_id)
    .fetch_all(pool)
    .await?
    .into_iter()
    .collect();
    let pos = labels.values().filter(|v| **v).count();
    let neg = labels.len() - pos;
    if (labels.len() as i64) < model::MIN_CODES || pos == 0 || neg == 0 {
        return Err(AppError::field("codes", format!("Training needs at least {} coded documents with both responsive and not responsive (have {}).", model::MIN_CODES, labels.len())));
    }
    if let Some(j) = job_id {
        crate::jobs::progress(pool, j, 1, 4).await;
    }
    let computed = tokio::task::spawn_blocking(move || {
        let texts: Vec<&str> = docs.iter().map(|d| d.1.as_str()).collect();
        let (vz, vecs) = Vectorizer::fit(&texts);
        let examples: Vec<(&Sparse, bool)> = docs
            .iter()
            .zip(&vecs)
            .filter_map(|(d, v)| labels.get(&d.0).map(|l| (v, *l)))
            .collect();
        let m = Model::train(&examples);
        let mut ids = Vec::with_capacity(docs.len());
        let mut scores = Vec::with_capacity(docs.len());
        let mut terms = Vec::with_capacity(docs.len());
        for (d, v) in docs.iter().zip(&vecs) {
            ids.push(d.0);
            scores.push(m.score(v));
            let ex: Vec<Value> = m
                .explain(v, 8)
                .into_iter()
                .map(|(s, w)| wt(&vz.names, s, w))
                .collect();
            terms.push(Value::Array(ex).to_string());
        }
        let (tp, tn) = m.top_terms(vz.names.keys().copied(), 20);
        let top_pos: Vec<Value> = tp.into_iter().map(|(s, w)| wt(&vz.names, s, w)).collect();
        let top_neg: Vec<Value> = tn.into_iter().map(|(s, w)| wt(&vz.names, s, w)).collect();
        let hist: Vec<Value> = model::histogram(&scores)
            .into_iter()
            .map(|(lo, hi, c)| json!({"lo": lo, "hi": hi, "count": c}))
            .collect();
        (
            ids,
            scores,
            terms,
            top_pos,
            top_neg,
            hist,
            examples.len(),
            pos,
            neg,
        )
    })
    .await
    .map_err(AppError::internal)?;
    let (ids, scores, terms, top_pos, top_neg, hist, trained_on, pos, neg) = computed;
    if let Some(j) = job_id {
        crate::jobs::progress(pool, j, 3, 4).await;
    }
    let mut tx = pool.begin().await?;
    let run_id: i64 = sqlx::query_scalar(
        "INSERT INTO model_runs (matter_id, job_id, trained_on, positives, negatives, feature_dims, epochs, seed, top_positive, top_negative, histogram) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) RETURNING id",
    )
    .bind(matter_id)
    .bind(job_id)
    .bind(trained_on as i32)
    .bind(pos as i32)
    .bind(neg as i32)
    .bind(model::DIMS as i32)
    .bind(model::EPOCHS as i32)
    .bind(model::SEED as i64)
    .bind(Value::Array(top_pos))
    .bind(Value::Array(top_neg))
    .bind(Value::Array(hist))
    .fetch_one(&mut *tx)
    .await?;
    let sc: Vec<f32> = scores.iter().map(|s| (*s as f32).clamp(0.0, 1.0)).collect();
    sqlx::query(
        "INSERT INTO doc_scores (model_run_id, document_id, score, top_terms) SELECT $1, u.d, u.s, u.t::jsonb FROM UNNEST($2::int8[], $3::float4[], $4::text[]) AS u(d, s, t)",
    )
    .bind(run_id)
    .bind(&ids)
    .bind(&sc)
    .bind(&terms)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE matters SET current_model_run_id = $2, codes_since_train = 0 WHERE id = $1",
    )
    .bind(matter_id)
    .bind(run_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "DELETE FROM doc_scores WHERE model_run_id IN (SELECT id FROM model_runs WHERE matter_id = $1 AND id NOT IN \
           (SELECT id FROM model_runs WHERE matter_id = $1 ORDER BY id DESC LIMIT 2))",
    )
    .bind(matter_id)
    .execute(&mut *tx)
    .await?;
    crate::http::common::audit(
        &mut *tx,
        matter_id,
        user_id,
        if user_id.is_some() { "user" } else { "system" },
        "train",
        Some("model_run"),
        Some(run_id),
        json!({"trained_on": trained_on, "positives": pos, "negatives": neg}),
    )
    .await?;
    tx.commit().await?;
    tracing::info!(
        matter_id,
        run_id,
        trained_on,
        ms = t0.elapsed().as_millis() as u64,
        "model trained"
    );
    Ok(Trained { run_id, trained_on })
}

/// Start a training job in the background; 409 when one is running.
pub async fn start(pool: &PgPool, matter_id: i64, user_id: Option<i64>) -> AppResult<i64> {
    let job = crate::jobs::create_pool(pool, matter_id, "train", user_id).await?;
    let p = pool.clone();
    crate::jobs::spawn(pool.clone(), job, async move {
        let t = train(&p, matter_id, Some(job), user_id).await?;
        Ok(format!(
            "run {} trained on {} codes",
            t.run_id, t.trained_on
        ))
    });
    Ok(job)
}
