//! Form drafts, live evaluation, auto-fill and publishing.

use std::collections::{HashMap, HashSet};

use axum::extract::State;
use axum::Extension;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use utoipa::{IntoParams, ToSchema};

use super::items::{summaries_by_ids, CognitiveLevel, ItemSummary};
use super::{id, Api, ApiJson, ApiPath, ApiQuery, AppState, Created, Staff};
use crate::engine::assemble::{assemble, AssembleResult};
use crate::engine::evaluate::{evaluate, EvalInput, Evaluation, Severity};
use crate::error::{is_unique_violation, AppError, ApiResult, FieldError};
use crate::openapi::{R400, R401, R403, R404, R409, R422};
use crate::store;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum FormStatus {
    Draft,
    Published,
}

impl FormStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            FormStatus::Draft => "draft",
            FormStatus::Published => "published",
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct FormSummary {
    pub id: i64,
    pub name: String,
    pub status: FormStatus,
    pub length: i32,
    pub cut_score: i32,
    pub item_count: i64,
    /// Submitted attempts (drives the Results empty state).
    pub attempt_count: i64,
    pub version: i32,
    #[schema(required = true)]
    pub published_at: Option<DateTime<Utc>>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Serialize, ToSchema)]
pub struct FormItem {
    pub position: i32,
    pub item: ItemSummary,
}

#[derive(Serialize, ToSchema)]
pub struct Form {
    #[serde(flatten)]
    pub summary: FormSummary,
    pub items: Vec<FormItem>,
}

async fn form_summaries(conn: &mut PgConnection, status: Option<&str>, form_id: Option<i64>) -> ApiResult<Vec<FormSummary>> {
    let rows = sqlx::query!(
        r#"SELECT f.id, f.name, f.status, f.length, f.cut_score, f.version, f.published_at, f.updated_at,
                  (SELECT count(*) FROM form_items fi WHERE fi.form_id = f.id) AS "item_count!",
                  (SELECT count(*) FROM attempts a WHERE a.form_id = f.id AND a.submitted_at IS NOT NULL) AS "attempt_count!"
           FROM forms f
           WHERE ($1::text IS NULL OR f.status = $1) AND ($2::bigint IS NULL OR f.id = $2)
           ORDER BY f.updated_at DESC, f.id DESC"#,
        status,
        form_id
    )
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| FormSummary {
            id: r.id,
            name: r.name,
            status: if r.status == "published" { FormStatus::Published } else { FormStatus::Draft },
            length: r.length,
            cut_score: r.cut_score,
            item_count: r.item_count,
            attempt_count: r.attempt_count,
            version: r.version,
            published_at: r.published_at,
            updated_at: r.updated_at,
        })
        .collect())
}

pub async fn load_form(conn: &mut PgConnection, form_id: i64) -> ApiResult<Form> {
    let summary = form_summaries(&mut *conn, None, Some(form_id))
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| AppError::not_found(format!("Form {form_id} does not exist.")))?;
    let rows = sqlx::query!("SELECT position, item_id, snapshot FROM form_items WHERE form_id = $1 ORDER BY position", form_id)
        .fetch_all(&mut *conn)
        .await?;
    let ids: Vec<i64> = rows.iter().map(|r| r.item_id).collect();
    let mut by_id: HashMap<i64, ItemSummary> = summaries_by_ids(&mut *conn, &ids).await?.into_iter().map(|s| (s.id, s)).collect();
    let mut items = Vec::with_capacity(rows.len());
    for r in rows {
        let Some(mut item) = by_id.remove(&r.item_id) else { continue };
        if let Some(snap) = r.snapshot {
            // Published forms show their frozen items.
            if let Ok(s) = serde_json::from_value::<store::Snapshot>(snap) {
                item.stem_preview = s.stem.chars().take(140).collect();
                item.domain_id = s.domain_id;
                item.level = CognitiveLevel::parse(&s.level);
            }
        }
        items.push(FormItem { position: r.position, item });
    }
    Ok(Form { summary, items })
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct FormsQuery {
    #[param(inline)]
    pub status: Option<FormStatus>,
}

#[utoipa::path(get, path = "/api/forms", tag = "forms", operation_id = "listForms", params(FormsQuery),
    responses((status = 200, description = "All forms, most recently updated first.", body = Vec<FormSummary>), R400, R401))]
pub async fn list_forms(State(st): State<AppState>, ApiQuery(q): ApiQuery<FormsQuery>) -> ApiResult<Api<Vec<FormSummary>>> {
    let mut conn = st.pool.acquire().await?;
    Ok(Api(form_summaries(&mut conn, q.status.map(FormStatus::as_str), None).await?))
}

#[utoipa::path(get, path = "/api/forms/{formId}", tag = "forms", operation_id = "getForm", params(("formId" = i64, Path, minimum = 1)),
    responses((status = 200, description = "The form with its ordered items.", body = Form), R401, R404))]
pub async fn get_form(State(st): State<AppState>, ApiPath(form_id): ApiPath<i64>) -> ApiResult<Api<Form>> {
    let form_id = id(form_id, "formId")?;
    Ok(Api(load_form(&mut *st.pool.acquire().await?, form_id).await?))
}

#[derive(Deserialize, ToSchema)]
pub struct FormCreate {
    #[schema(min_length = 1, max_length = 80)]
    pub name: String,
    #[schema(minimum = 1, maximum = 300)]
    pub length: Option<i32>,
    #[schema(minimum = 0)]
    pub cut_score: Option<i32>,
}

fn check_name(name: &str, errs: &mut Vec<FieldError>) -> String {
    let n = name.trim().to_string();
    if n.is_empty() || n.chars().count() > 80 {
        errs.push(FieldError::new("name", "The name must be 1-80 characters."));
    }
    n
}

fn name_taken(name: &str) -> AppError {
    AppError::invalid("name", format!("A form named \"{name}\" already exists. Choose another name."))
}

#[utoipa::path(post, path = "/api/forms", tag = "forms", operation_id = "createForm", request_body = FormCreate,
    responses((status = 201, description = "The new empty draft.", body = Form), R400, R401, R403, R409, R422))]
pub async fn create_form(State(st): State<AppState>, ApiJson(b): ApiJson<FormCreate>) -> ApiResult<Created<Form>> {
    let mut conn = st.pool.acquire().await?;
    let prog = store::program(&mut conn).await?;
    let mut errs = Vec::new();
    let name = check_name(&b.name, &mut errs);
    let length = b.length.unwrap_or(prog.form_length);
    if !(1..=300).contains(&length) {
        errs.push(FieldError::new("length", "Length must be 1-300 items."));
    }
    let cut = b.cut_score.unwrap_or_else(|| prog.default_cut_score.min(length));
    if cut < 0 || cut > length {
        errs.push(FieldError::new("cut_score", format!("The cut score must be between 0 and {length}.")));
    }
    if !errs.is_empty() {
        return Err(AppError::Validation(errs));
    }
    let res = sqlx::query_scalar!("INSERT INTO forms (name, length, cut_score) VALUES ($1, $2, $3) RETURNING id", name, length, cut)
        .fetch_one(&mut *conn)
        .await;
    let new_id = match res {
        Ok(v) => v,
        Err(e) if is_unique_violation(&e, "forms_name_lower_uq") => return Err(name_taken(&name)),
        Err(e) => return Err(e.into()),
    };
    Ok(Created(load_form(&mut conn, new_id).await?))
}

#[derive(Deserialize, ToSchema)]
pub struct FormUpdate {
    #[schema(minimum = 1)]
    pub version: i32,
    #[schema(min_length = 1, max_length = 80)]
    pub name: Option<String>,
    #[schema(minimum = 0)]
    pub cut_score: Option<i32>,
    #[schema(max_items = 300)]
    pub item_ids: Option<Vec<i64>>,
}

async fn lock_draft(conn: &mut PgConnection, form_id: i64, version: i32) -> ApiResult<(i32, i32)> {
    let f = sqlx::query!("SELECT status, version, length, cut_score FROM forms WHERE id = $1 FOR UPDATE", form_id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| AppError::not_found(format!("Form {form_id} does not exist.")))?;
    if f.status == "published" {
        return Err(AppError::conflict("form-published", "This form is published and can no longer change."));
    }
    if f.version != version {
        return Err(AppError::conflict(
            "version-conflict",
            format!("This form was saved elsewhere (version {}). Reload to see the latest draft.", f.version),
        ));
    }
    Ok((f.length, f.cut_score))
}

#[utoipa::path(patch, path = "/api/forms/{formId}", tag = "forms", operation_id = "updateForm", params(("formId" = i64, Path, minimum = 1)),
    request_body = FormUpdate,
    responses((status = 200, description = "The saved draft.", body = Form), R400, R401, R403, R404, R409, R422))]
pub async fn update_form(State(st): State<AppState>, ApiPath(form_id): ApiPath<i64>, ApiJson(b): ApiJson<FormUpdate>) -> ApiResult<Api<Form>> {
    let form_id = id(form_id, "formId")?;
    let mut tx = st.pool.begin().await?;
    let (length, _) = lock_draft(&mut tx, form_id, b.version).await?;
    let mut errs = Vec::new();
    let name = b.name.as_deref().map(|n| check_name(n, &mut errs));
    if let Some(c) = b.cut_score {
        if c < 0 || c > length {
            errs.push(FieldError::new("cut_score", format!("The cut score must be between 0 and {length}.")));
        }
    }
    if let Some(ids) = &b.item_ids {
        if ids.len() > 300 {
            errs.push(FieldError::new("item_ids", "At most 300 items."));
        }
        let uniq: HashSet<i64> = ids.iter().copied().collect();
        if uniq.len() != ids.len() {
            errs.push(FieldError::new("item_ids", "An item can appear only once on a form."));
        }
        let found = sqlx::query_scalar!("SELECT count(*) AS \"n!\" FROM items WHERE id = ANY($1)", ids).fetch_one(&mut *tx).await?;
        if found != uniq.len() as i64 {
            errs.push(FieldError::new("item_ids", "One or more items do not exist."));
        }
    }
    if !errs.is_empty() {
        return Err(AppError::Validation(errs));
    }
    if let Some(ids) = &b.item_ids {
        sqlx::query!("DELETE FROM form_items WHERE form_id = $1", form_id).execute(&mut *tx).await?;
        sqlx::query!(
            "INSERT INTO form_items (form_id, position, item_id)
             SELECT $1, u.ord::int, u.item_id FROM UNNEST($2::bigint[]) WITH ORDINALITY AS u(item_id, ord)",
            form_id,
            ids
        )
        .execute(&mut *tx)
        .await?;
    }
    let res = sqlx::query!(
        "UPDATE forms SET name = COALESCE($2, name), cut_score = COALESCE($3, cut_score), version = version + 1, updated_at = now() WHERE id = $1",
        form_id,
        name,
        b.cut_score
    )
    .execute(&mut *tx)
    .await;
    match res {
        Ok(_) => {}
        Err(e) if is_unique_violation(&e, "forms_name_lower_uq") => return Err(name_taken(name.as_deref().unwrap_or_default())),
        Err(e) => return Err(e.into()),
    }
    let form = load_form(&mut tx, form_id).await?;
    tx.commit().await?;
    Ok(Api(form))
}

#[derive(Deserialize, ToSchema)]
pub struct AssembleRequest {
    #[schema(minimum = 1, maximum = 300)]
    pub length: i32,
    /// Ordered form items as the builder currently holds them.
    #[schema(max_items = 300)]
    pub item_ids: Vec<i64>,
}

#[derive(Deserialize, ToSchema)]
pub struct EvaluateRequest {
    #[schema(minimum = 1, maximum = 300)]
    pub length: i32,
    #[schema(max_items = 300)]
    pub item_ids: Vec<i64>,
    #[schema(minimum = 0)]
    pub cut_score: i32,
}

fn check_draft_shape(length: i32, cut: Option<i32>, ids: &[i64]) -> ApiResult<()> {
    let mut errs = Vec::new();
    if !(1..=300).contains(&length) {
        errs.push(FieldError::new("length", "Length must be 1-300 items."));
    }
    if cut.is_some_and(|c| c < 0) {
        errs.push(FieldError::new("cut_score", "The cut score cannot be negative."));
    }
    if ids.len() > 300 {
        errs.push(FieldError::new("item_ids", "At most 300 items."));
    }
    if errs.is_empty() {
        Ok(())
    } else {
        Err(AppError::Validation(errs))
    }
}

#[utoipa::path(post, path = "/api/forms/evaluate", tag = "forms", operation_id = "evaluateDraft", request_body = EvaluateRequest,
    responses((status = 200, description = "Evaluation of the posted draft.", body = Evaluation), R400, R401, R403, R422))]
pub async fn evaluate_draft(State(st): State<AppState>, ApiJson(b): ApiJson<EvaluateRequest>) -> ApiResult<Api<Evaluation>> {
    check_draft_shape(b.length, Some(b.cut_score), &b.item_ids)?;
    let mut conn = st.pool.acquire().await?;
    let (_, bp) = store::blueprint_spec(&mut conn).await?;
    let bank = store::bank_items(&mut conn, Some(&b.item_ids)).await?;
    let enemies = store::enemies(&mut conn, Some(&b.item_ids)).await?;
    Ok(Api(evaluate(&EvalInput { bp: &bp, length: b.length, cut: b.cut_score, item_ids: &b.item_ids, bank: &bank, enemies: &enemies })))
}

#[utoipa::path(post, path = "/api/forms/assemble", tag = "forms", operation_id = "assembleDraft", request_body = AssembleRequest,
    responses((status = 200, description = "Full ordered item list (kept then picked) and why each pick was made.", body = AssembleResult), R400, R401, R403, R422))]
pub async fn assemble_draft(State(st): State<AppState>, ApiJson(b): ApiJson<AssembleRequest>) -> ApiResult<Api<AssembleResult>> {
    check_draft_shape(b.length, None, &b.item_ids)?;
    let mut conn = st.pool.acquire().await?;
    let (_, bp) = store::blueprint_spec(&mut conn).await?;
    let bank = store::bank_items(&mut conn, None).await?;
    let enemies = store::enemies(&mut conn, None).await?;
    Ok(Api(assemble(&bp, b.length, &b.item_ids, &bank, &enemies)))
}

#[derive(Deserialize, ToSchema)]
pub struct VersionOnly {
    #[schema(minimum = 1)]
    pub version: i32,
}

#[utoipa::path(post, path = "/api/forms/{formId}/publish", tag = "forms", operation_id = "publishForm", params(("formId" = i64, Path, minimum = 1)),
    request_body = VersionOnly,
    responses((status = 200, description = "The published (now immutable) form.", body = Form), R400, R401, R403, R404, R409,
        (status = 422, description = "Blocking violations prevent publishing; `violations` lists them.", body = crate::error::Problem, content_type = "application/problem+json")))]
pub async fn publish_form(
    State(st): State<AppState>,
    Extension(staff): Extension<Staff>,
    ApiPath(form_id): ApiPath<i64>,
    ApiJson(b): ApiJson<VersionOnly>,
) -> ApiResult<Api<Form>> {
    let form_id = id(form_id, "formId")?;
    let mut tx = st.pool.begin().await?;
    let (length, cut) = lock_draft(&mut tx, form_id, b.version).await?;
    let ids: Vec<i64> =
        sqlx::query_scalar!("SELECT item_id FROM form_items WHERE form_id = $1 ORDER BY position", form_id).fetch_all(&mut *tx).await?;
    // Freeze the items' workflow state for the duration of the publish.
    sqlx::query!("SELECT id FROM items WHERE id = ANY($1) FOR SHARE", &ids).fetch_all(&mut *tx).await?;
    let (_, bp) = store::blueprint_spec(&mut tx).await?;
    let bank = store::bank_items(&mut tx, Some(&ids)).await?;
    let enemies = store::enemies(&mut tx, Some(&ids)).await?;
    let eval = evaluate(&EvalInput { bp: &bp, length, cut, item_ids: &ids, bank: &bank, enemies: &enemies });
    let blocking: Vec<_> = eval.violations.into_iter().filter(|v| v.severity == Severity::Blocking).collect();
    if !blocking.is_empty() {
        return Err(AppError::PublishBlocked(blocking));
    }
    sqlx::query!(
        r#"UPDATE form_items fi SET snapshot = jsonb_build_object(
               'stem', i.stem,
               'options', jsonb_build_array(
                   jsonb_build_object('label', 'A', 'text', i.option_a),
                   jsonb_build_object('label', 'B', 'text', i.option_b),
                   jsonb_build_object('label', 'C', 'text', i.option_c),
                   jsonb_build_object('label', 'D', 'text', i.option_d)),
               'key', i.answer_key, 'domain_id', i.domain_id, 'level', i.level)
           FROM items i WHERE fi.item_id = i.id AND fi.form_id = $1"#,
        form_id
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "UPDATE forms SET status = 'published', published_at = now(), published_by = $2, version = version + 1, updated_at = now() WHERE id = $1",
        form_id,
        staff.user_id
    )
    .execute(&mut *tx)
    .await?;
    let form = load_form(&mut tx, form_id).await?;
    tx.commit().await?;
    Ok(Api(form))
}
