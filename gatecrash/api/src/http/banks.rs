//! Banks: garage list, import (validate + commit), sample CSV, detail, delete, items table,
//! recalibration, progress.

use axum::body::Bytes;
use axum::extract::{FromRequest, Path, Request, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use std::collections::{BTreeMap, HashMap};

use super::auth::CurrentUser;
use super::records::fluency_dto;
use super::rides::ride_dto;
use super::{path_id, AppState, Params};
use crate::domain::calibrate::{self, ItemIn, Response as CalResponse};
use crate::domain::import::{self, Format, Validation, MAX_LISTED_ERRORS, PREVIEW_ROWS};
use crate::domain::fluency::Level;
use crate::domain::ride::difficulty_label;
use crate::domain::scale;
use crate::error::{AppError, AppResult};
use crate::model::{
    Bank, BankList, BankProgress, ImportRow, ImportValidation, Item, ItemPage, Recalibration, RowError, TopicCount,
};
use crate::store::banks::{self as store, BankRow};
use crate::store::records;
use crate::store::rides;

pub const SAMPLE_CSV: &str = include_str!("../../seed/sample.csv");

// ------------------------------------------------------------------ helpers

fn bank_dto(r: &BankRow, topics: &HashMap<i64, Vec<TopicCount>>, fl: &HashMap<i64, [i64; 3]>) -> Bank {
    Bank {
        id: r.id,
        name: r.name.clone(),
        item_count: r.item_count,
        topics: topics.get(&r.id).cloned().unwrap_or_default(),
        calibrated_count: r.calibrated_count,
        calibrated_pct: if r.item_count > 0 {
            ((r.calibrated_count as f64 * 100.0) / r.item_count as f64).round() as i64
        } else {
            0
        },
        response_count: r.response_count,
        ride_count: r.ride_count,
        rating: r.last_theta.map(scale::rating),
        rating_pm: r.last_se.map(scale::rating_pm),
        best_rating: r.best_theta.map(scale::rating),
        best_score: r.best_score,
        last_ride_at: r.last_ride_at,
        last_calibrated_at: r.last_calibrated_at,
        created_at: r.created_at,
        fluency: fluency_dto(r.item_count, fl.get(&r.id)),
    }
}

async fn banks_for(st: &AppState, user_id: i64, bank_id: Option<i64>) -> AppResult<Vec<Bank>> {
    let rows = store::rows(&st.pool, user_id, bank_id).await?;
    let ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
    let mut grouped: HashMap<i64, Vec<(String, i64)>> = HashMap::new();
    for (bank, topic, count) in store::topic_counts(&st.pool, &ids).await? {
        grouped.entry(bank).or_default().push((topic, count));
    }
    let topics: HashMap<i64, Vec<TopicCount>> = grouped
        .into_iter()
        .map(|(k, mut v)| {
            v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            (k, v.into_iter().map(|(topic, count)| TopicCount { topic, count }).collect())
        })
        .collect();
    let fl = records::fluency_counts(&st.pool, user_id, &ids).await?;
    Ok(rows.iter().map(|r| bank_dto(r, &topics, &fl)).collect())
}

async fn one_bank(st: &AppState, user_id: i64, bank_id: i64) -> AppResult<Bank> {
    banks_for(st, user_id, Some(bank_id))
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| AppError::NotFound(format!("Bank {bank_id} does not exist.")))
}

/// Raw bank file: Content-Type picks the parser (text/csv | application/json, else 415); the body
/// is capped by `DefaultBodyLimit` on the route (413 as problem+json).
pub struct BankFile {
    pub format: Format,
    pub body: Bytes,
}

impl<S: Send + Sync> FromRequest<S> for BankFile {
    type Rejection = AppError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let ctype = req
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(|v| v.split(';').next().unwrap_or("").trim().to_ascii_lowercase())
            .unwrap_or_default();
        let format = match ctype.as_str() {
            "text/csv" => Format::Csv,
            "application/json" => Format::Json,
            _ => return Err(AppError::UnsupportedFileType),
        };
        match Bytes::from_request(req, state).await {
            Ok(body) if body.len() > import::MAX_BYTES => Err(AppError::PayloadTooLarge),
            Ok(body) => Ok(BankFile { format, body }),
            Err(e) if e.status() == StatusCode::PAYLOAD_TOO_LARGE => Err(AppError::PayloadTooLarge),
            Err(e) => Err(AppError::BadRequest(e.body_text())),
        }
    }
}

fn import_row(v: &import::ValidRow) -> ImportRow {
    ImportRow {
        row: v.row,
        stem: v.stem.clone(),
        options: v.options.clone(),
        correct: import::letter(v.correct),
        topic: v.topic.clone(),
        difficulty: v.difficulty,
        explanation: v.explanation.clone(),
    }
}

fn topics_of(v: &Validation) -> Vec<TopicCount> {
    v.topics().into_iter().map(|(topic, count)| TopicCount { topic, count }).collect()
}

// ------------------------------------------------------------------ handlers

/// GET /api/banks: garage summary.
pub async fn list(State(st): State<AppState>, me: CurrentUser) -> AppResult<Json<BankList>> {
    let items = banks_for(&st, me.user.id, None).await?;
    let last_ride = rides::last_for_user(&st.pool, me.user.id).await?.as_ref().map(ride_dto);
    Ok(Json(BankList { items, last_ride }))
}

/// POST /api/banks/validate: dry run.
pub async fn validate(_me: CurrentUser, file: BankFile) -> AppResult<Json<ImportValidation>> {
    let v = import::validate(file.format, &file.body).map_err(|e| AppError::field("file", e.0))?;
    let errors: Vec<RowError> = v
        .errors
        .iter()
        .take(MAX_LISTED_ERRORS)
        .map(|e| RowError { row: e.row, field: e.field, message: e.message.clone() })
        .collect();
    Ok(Json(ImportValidation {
        format: v.format.as_str(),
        ok: v.ok(),
        total_rows: v.total_rows,
        valid_rows: v.valid.len(),
        error_rows: v.error_rows,
        topics: topics_of(&v),
        preview: v.valid.iter().take(PREVIEW_ROWS).map(import_row).collect(),
        errors_more: v.errors.len().saturating_sub(MAX_LISTED_ERRORS),
        errors,
    }))
}

/// POST /api/banks?name=: commit, all or nothing.
pub async fn import(
    State(st): State<AppState>,
    me: CurrentUser,
    Params(q): Params,
    file: BankFile,
) -> AppResult<(StatusCode, Json<Bank>)> {
    let name = q.get("name").map(|n| n.trim().to_string()).unwrap_or_default();
    let len = name.chars().count();
    if !(1..=80).contains(&len) {
        return Err(AppError::field("name", "Name the bank (1 to 80 characters)."));
    }
    let v = import::validate(file.format, &file.body).map_err(|e| AppError::ImportRejected { detail: e.0, errors: None })?;
    if !v.ok() {
        let mut errors: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for e in v.errors.iter().take(MAX_LISTED_ERRORS) {
            errors.entry(format!("rows.{}.{}", e.row, e.field)).or_default().push(e.message.clone());
        }
        let n = v.error_rows;
        return Err(AppError::ImportRejected {
            detail: format!("{n} row{} need{} fixes. Imports are all or nothing.", if n == 1 { "" } else { "s" }, if n == 1 { "s" } else { "" }),
            errors: Some(errors),
        });
    }
    let mut tx = st.pool.begin().await?;
    let bank_id = store::insert(&mut tx, me.user.id, &name).await?;
    store::insert_items(&mut tx, bank_id, &v.valid).await?;
    tx.commit().await?;
    tracing::info!(bank_id, rows = v.valid.len(), "imported bank");
    Ok((StatusCode::CREATED, Json(one_bank(&st, me.user.id, bank_id).await?)))
}

/// GET /api/banks/sample.csv
pub async fn sample(_me: CurrentUser) -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (header::CONTENT_DISPOSITION, "attachment; filename=\"gatecrash-sample.csv\""),
        ],
        SAMPLE_CSV,
    )
        .into_response()
}

/// GET /api/banks/{bank_id}
pub async fn get(State(st): State<AppState>, me: CurrentUser, Path(raw): Path<String>) -> AppResult<Json<Bank>> {
    let id = path_id(&raw, "Bank")?;
    Ok(Json(one_bank(&st, me.user.id, id).await?))
}

/// DELETE /api/banks/{bank_id}: cascades to items, rides and presentations.
pub async fn delete(State(st): State<AppState>, me: CurrentUser, Path(raw): Path<String>) -> AppResult<StatusCode> {
    let id = path_id(&raw, "Bank")?;
    if store::delete(&st.pool, me.user.id, id).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(AppError::NotFound(format!("Bank {id} does not exist.")))
    }
}

fn int_param(q: &HashMap<String, String>, key: &str, default: i64, min: i64, max: i64) -> AppResult<i64> {
    match q.get(key) {
        None => Ok(default),
        Some(v) => v
            .parse::<i64>()
            .ok()
            .filter(|n| (min..=max).contains(n))
            .ok_or_else(|| AppError::BadRequest(format!("{key} must be an integer from {min} to {max}."))),
    }
}

/// GET /api/banks/{bank_id}/items (never options or the correct answer).
pub async fn items(
    State(st): State<AppState>,
    me: CurrentUser,
    Path(raw): Path<String>,
    Params(q): Params,
) -> AppResult<Json<ItemPage>> {
    let id = path_id(&raw, "Bank")?;
    let limit = int_param(&q, "limit", 50, 1, 200)?;
    let offset = int_param(&q, "offset", 0, 0, i64::from(i32::MAX))?;
    let sort = q.get("sort").map(String::as_str).unwrap_or("seq");
    if !["seq", "topic", "difficulty", "responses", "p_correct", "fluency"].contains(&sort) {
        return Err(AppError::BadRequest("sort must be seq, topic, difficulty, responses, p_correct or fluency.".into()));
    }
    let desc = match q.get("order").map(String::as_str).unwrap_or("asc") {
        "asc" => false,
        "desc" => true,
        _ => return Err(AppError::BadRequest("order must be asc or desc.".into())),
    };
    let topic = q.get("topic").map(|t| t.trim()).filter(|t| !t.is_empty());
    if topic.is_some_and(|t| t.chars().count() > 60) {
        return Err(AppError::BadRequest("topic is at most 60 characters.".into()));
    }
    if store::owned_name(&st.pool, me.user.id, id).await?.is_none() {
        return Err(AppError::NotFound(format!("Bank {id} does not exist.")));
    }
    let levels = records::item_levels(&st.pool, me.user.id, id).await?;
    let level = |item: i64| levels.get(&item).copied().unwrap_or(Level::New);
    let mut rows: Vec<Item> = store::items(&st.pool, id)
        .await?
        .into_iter()
        .filter(|r| topic.is_none() || r.topic.as_deref() == topic)
        .map(|r| Item {
            id: r.id,
            seq: r.seq,
            topic: r.topic,
            stem: r.stem,
            difficulty: r.b,
            difficulty_label: difficulty_label(r.b),
            prior_difficulty: r.prior_b,
            calibrated: r.calibrated,
            responses: r.n_responses,
            p_correct: (r.n_responses > 0).then(|| f64::from(r.n_correct) / f64::from(r.n_responses)),
            fluency: level(r.id).as_str(),
        })
        .collect();
    rows.sort_by(|a, b| {
        let ord = match sort {
            "topic" => a.topic.is_none().cmp(&b.topic.is_none()).then_with(|| a.topic.cmp(&b.topic)),
            "difficulty" => a.difficulty.total_cmp(&b.difficulty),
            "responses" => a.responses.cmp(&b.responses),
            "fluency" => level(a.id).cmp(&level(b.id)),
            "p_correct" => match (a.p_correct, b.p_correct) {
                (Some(x), Some(y)) => x.total_cmp(&y),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            },
            _ => std::cmp::Ordering::Equal,
        };
        let ord = if desc { ord.reverse() } else { ord };
        ord.then(a.seq.cmp(&b.seq))
    });
    let total = rows.len() as i64;
    let items = rows.into_iter().skip(offset as usize).take(limit as usize).collect();
    Ok(Json(ItemPage { items, total, limit, offset }))
}

/// POST /api/banks/{bank_id}/recalibrate (synchronous, bank row locked).
pub async fn recalibrate(
    State(st): State<AppState>,
    me: CurrentUser,
    Path(raw): Path<String>,
) -> AppResult<Json<Recalibration>> {
    let id = path_id(&raw, "Bank")?;
    let mut tx = st.pool.begin().await?;
    if !store::lock_owned(&mut tx, me.user.id, id).await? {
        return Err(AppError::NotFound(format!("Bank {id} does not exist.")));
    }
    let items = store::calibration_items(&mut tx, id).await?;
    let index: HashMap<i64, usize> = items.iter().enumerate().map(|(i, it)| (it.id, i)).collect();
    let mut persons: HashMap<i64, usize> = HashMap::new();
    let mut responses = Vec::new();
    for (ride, item, correct) in store::calibration_responses(&mut tx, id).await? {
        let Some(&i) = index.get(&item) else { continue };
        let next = persons.len();
        let p = *persons.entry(ride).or_insert(next);
        responses.push(CalResponse { person: p, item: i, correct });
    }
    let input: Vec<ItemIn> = items.iter().map(|it| ItemIn { prior_b: it.prior_b, b: it.b }).collect();
    let rep = calibrate::recalibrate(&input, persons.len(), &responses);
    let ids: Vec<i64> = items.iter().map(|it| it.id).collect();
    let bs: Vec<f64> = rep.items.iter().map(|o| o.b).collect();
    let cal: Vec<bool> = rep.items.iter().map(|o| o.calibrated).collect();
    let at = store::save_calibration(&mut tx, id, &ids, &bs, &cal).await?;
    tx.commit().await?;
    Ok(Json(Recalibration {
        items_moved: rep.items_moved as i64,
        largest_shift: rep.largest_shift,
        mean_abs_shift: rep.mean_abs_shift,
        calibrated_count: rep.calibrated_count as i64,
        responses_used: rep.responses_used as i64,
        iterations: i64::from(rep.iterations),
        calibrated_at: at,
    }))
}

/// GET /api/banks/{bank_id}/progress
pub async fn progress(
    State(st): State<AppState>,
    me: CurrentUser,
    Path(raw): Path<String>,
) -> AppResult<Json<BankProgress>> {
    let id = path_id(&raw, "Bank")?;
    let bank = one_bank(&st, me.user.id, id).await?;
    let rides = rides::finished_for_bank(&st.pool, me.user.id, id).await?;
    Ok(Json(BankProgress {
        bank_id: bank.id,
        bank_name: bank.name,
        current_rating: bank.rating,
        current_rating_pm: bank.rating_pm,
        best_score: bank.best_score,
        ride_count: bank.ride_count,
        rides: rides.iter().map(ride_dto).collect(),
    }))
}
