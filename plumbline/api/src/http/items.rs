//! Blueprint and item bank: list/search, editor, workflow transitions, pooled stats.

use std::collections::HashSet;

use axum::extract::State;
use axum::Extension;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use utoipa::{IntoParams, ToSchema};

use super::{id, Api, ApiJson, ApiPath, ApiQuery, AppState, Created, Staff};
use crate::engine::types::{fmt, pct};
use crate::engine::{ExplainTrace, ItemStatus, OptionLabel, Stat};
use crate::error::{AppError, ApiResult, FieldError};
use crate::openapi::{R400, R401, R403, R404, R409, R422};
use crate::store;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CognitiveLevel {
    Recall,
    Application,
    Analysis,
}

impl CognitiveLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            CognitiveLevel::Recall => "recall",
            CognitiveLevel::Application => "application",
            CognitiveLevel::Analysis => "analysis",
        }
    }
    pub fn parse(s: &str) -> CognitiveLevel {
        match s {
            "recall" => CognitiveLevel::Recall,
            "analysis" => CognitiveLevel::Analysis,
            _ => CognitiveLevel::Application,
        }
    }
}

// ----------------------------------------------------------------------------------- blueprint

#[derive(Serialize, ToSchema)]
pub struct Domain {
    pub id: i64,
    pub code: String,
    pub name: String,
    /// Blueprint share 0..1; weights sum to 1.
    pub weight: f64,
    /// Display order, also the chart colour index (chart-<position>).
    pub position: i32,
    pub prior_p: f64,
    pub prior_r_pb: f64,
}

#[derive(Serialize, ToSchema)]
pub struct Blueprint {
    pub program_name: String,
    pub form_length: i32,
    pub default_cut_score: i32,
    pub target_p_min: f64,
    pub target_p_max: f64,
    pub kr20_target: f64,
    pub max_exposure: i32,
    pub min_n_for_stats: i32,
    pub levels: Vec<CognitiveLevel>,
    pub domains: Vec<Domain>,
}

#[utoipa::path(get, path = "/api/blueprint", tag = "program", operation_id = "getBlueprint",
    responses((status = 200, description = "The single program's blueprint.", body = Blueprint), R401))]
pub async fn blueprint(State(st): State<AppState>) -> ApiResult<Api<Blueprint>> {
    let mut conn = st.pool.acquire().await?;
    let p = store::program(&mut conn).await?;
    let d = store::domains(&mut conn).await?;
    Ok(Api(Blueprint {
        program_name: p.name,
        form_length: p.form_length,
        default_cut_score: p.default_cut_score,
        target_p_min: p.target_p_min,
        target_p_max: p.target_p_max,
        kr20_target: p.kr20_target,
        max_exposure: p.max_exposure,
        min_n_for_stats: p.min_n_for_stats,
        levels: vec![CognitiveLevel::Recall, CognitiveLevel::Application, CognitiveLevel::Analysis],
        domains: d
            .into_iter()
            .map(|d| Domain {
                id: d.id,
                code: d.code,
                name: d.name,
                weight: f64::from(d.weight_bp) / 10000.0,
                position: i32::from(d.position),
                prior_p: d.prior_p,
                prior_r_pb: d.prior_r_pb,
            })
            .collect(),
    }))
}

// ----------------------------------------------------------------------------------- summaries

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ItemSummary {
    pub id: i64,
    /// Human id, PL- plus at least 4 digits.
    pub code: String,
    pub domain_id: i64,
    pub level: CognitiveLevel,
    pub status: ItemStatus,
    /// First 140 characters of the stem.
    pub stem_preview: String,
    /// Pooled bank p, or the domain prior when stats_estimated.
    pub p: f64,
    pub r_pb: f64,
    /// Submitted attempts that included this item.
    pub exposure: i32,
    pub stats_estimated: bool,
    pub over_exposed: bool,
    pub enemy_ids: Vec<i64>,
}

#[derive(Serialize, ToSchema)]
pub struct ItemPage {
    pub items: Vec<ItemSummary>,
    pub total: i64,
}

#[derive(Default)]
pub struct SummaryFilter {
    pub q: Option<String>,
    pub domain_id: Option<i64>,
    pub level: Option<String>,
    pub status: Option<String>,
    pub ids: Option<Vec<i64>>,
    pub hide_over_exposed: bool,
    pub sort: String,
    pub limit: i64,
    pub offset: i64,
}

fn like_pattern(q: &str) -> String {
    let mut s = String::from("%");
    for c in q.chars() {
        if matches!(c, '%' | '_' | '\\') {
            s.push('\\');
        }
        s.push(c);
    }
    s.push('%');
    s
}

pub async fn summaries(conn: &mut PgConnection, f: &SummaryFilter) -> ApiResult<(Vec<ItemSummary>, i64)> {
    let pattern = f.q.as_deref().map(like_pattern);
    let rows = sqlx::query!(
        r#"WITH base AS (
             SELECT i.id, i.code, i.domain_id, i.level, i.status, left(i.stem, 140) AS stem_preview,
                    COALESCE(s.n, 0) AS exposure,
                    (COALESCE(s.n, 0) < p.min_n_for_stats OR s.p IS NULL) AS estimated,
                    CASE WHEN COALESCE(s.n, 0) >= p.min_n_for_stats AND s.p IS NOT NULL THEN s.p ELSE d.prior_p END AS p,
                    CASE WHEN COALESCE(s.n, 0) >= p.min_n_for_stats AND s.r_pb IS NOT NULL THEN s.r_pb ELSE d.prior_r_pb END AS r_pb,
                    COALESCE(s.n, 0) > p.max_exposure AS over_exposed
             FROM items i
             JOIN domains d ON d.id = i.domain_id
             CROSS JOIN program p
             LEFT JOIN item_bank_stats s ON s.item_id = i.id
             WHERE ($1::text IS NULL OR upper(i.code) = upper($1) OR i.stem ILIKE $2)
               AND ($3::bigint IS NULL OR i.domain_id = $3)
               AND ($4::text IS NULL OR i.level = $4)
               AND ($5::text IS NULL OR i.status = $5)
               AND ($6::bigint[] IS NULL OR i.id = ANY($6))
           )
           SELECT b.id AS "id!", b.code AS "code!", b.domain_id AS "domain_id!", b.level AS "level!", b.status AS "status!",
                  b.stem_preview AS "stem_preview!", b.exposure AS "exposure!", b.estimated AS "estimated!",
                  b.p AS "p!", b.r_pb AS "r_pb!", b.over_exposed AS "over_exposed!",
                  ARRAY(SELECT CASE WHEN e.item_lo = b.id THEN e.item_hi ELSE e.item_lo END
                        FROM enemy_pairs e WHERE e.item_lo = b.id OR e.item_hi = b.id ORDER BY 1) AS "enemy_ids!",
                  count(*) OVER () AS "total!"
           FROM base b
           WHERE NOT ($7::bool AND b.over_exposed)
           ORDER BY
             CASE WHEN $8::text = 'p' THEN b.p END ASC,
             CASE WHEN $8::text = '-p' THEN b.p END DESC,
             CASE WHEN $8::text = 'r_pb' THEN b.r_pb END ASC,
             CASE WHEN $8::text = '-r_pb' THEN b.r_pb END DESC,
             CASE WHEN $8::text = 'exposure' THEN b.exposure END ASC,
             CASE WHEN $8::text = '-exposure' THEN b.exposure END DESC,
             CASE WHEN $8::text = '-code' THEN b.code END DESC,
             b.code ASC
           LIMIT $9 OFFSET $10"#,
        f.q.as_deref(),
        pattern.as_deref(),
        f.domain_id,
        f.level.as_deref(),
        f.status.as_deref(),
        f.ids.as_deref(),
        f.hide_over_exposed,
        f.sort.as_str(),
        f.limit,
        f.offset
    )
    .fetch_all(conn)
    .await?;
    let total = rows.first().map_or(0, |r| r.total);
    let items = rows
        .into_iter()
        .map(|r| ItemSummary {
            id: r.id,
            code: r.code,
            domain_id: r.domain_id,
            level: CognitiveLevel::parse(&r.level),
            status: ItemStatus::parse(&r.status).unwrap_or(ItemStatus::Draft),
            stem_preview: r.stem_preview,
            p: r.p,
            r_pb: r.r_pb,
            exposure: r.exposure,
            stats_estimated: r.estimated,
            over_exposed: r.over_exposed,
            enemy_ids: r.enemy_ids,
        })
        .collect();
    Ok((items, total))
}

/// Summaries for a set of ids (unordered).
pub async fn summaries_by_ids(conn: &mut PgConnection, ids: &[i64]) -> ApiResult<Vec<ItemSummary>> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let f = SummaryFilter { ids: Some(ids.to_vec()), sort: "code".into(), limit: ids.len() as i64, ..Default::default() };
    Ok(summaries(conn, &f).await?.0)
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ItemsQuery {
    /// Exact item code (PL-0142) or a stem substring.
    #[param(max_length = 200)]
    pub q: Option<String>,
    pub domain_id: Option<i64>,
    #[param(inline)]
    pub level: Option<CognitiveLevel>,
    #[param(inline)]
    pub status: Option<ItemStatus>,
    pub hide_over_exposed: Option<bool>,
    /// code | -code | p | -p | r_pb | -r_pb | exposure | -exposure. Ties break on code ascending.
    pub sort: Option<String>,
    #[param(minimum = 1, maximum = 500)]
    pub limit: Option<i64>,
    #[param(minimum = 0)]
    pub offset: Option<i64>,
}

#[utoipa::path(get, path = "/api/items", tag = "items", operation_id = "listItems", params(ItemsQuery),
    responses((status = 200, description = "One page of items plus the filtered total.", body = ItemPage), R400, R401))]
pub async fn list_items(State(st): State<AppState>, ApiQuery(q): ApiQuery<ItemsQuery>) -> ApiResult<Api<ItemPage>> {
    let limit = q.limit.unwrap_or(50);
    if !(1..=500).contains(&limit) {
        return Err(AppError::BadRequest("limit: must be between 1 and 500".into()));
    }
    let offset = q.offset.unwrap_or(0);
    if offset < 0 {
        return Err(AppError::BadRequest("offset: must be 0 or more".into()));
    }
    let sort = q.sort.unwrap_or_else(|| "code".into());
    if !["code", "-code", "p", "-p", "r_pb", "-r_pb", "exposure", "-exposure"].contains(&sort.as_str()) {
        return Err(AppError::BadRequest("sort: must be one of code, p, r_pb, exposure (prefix - for descending)".into()));
    }
    let qs = q.q.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    if qs.as_ref().is_some_and(|s| s.chars().count() > 200) {
        return Err(AppError::BadRequest("q: at most 200 characters".into()));
    }
    let mut f = SummaryFilter {
        q: qs,
        domain_id: q.domain_id,
        level: q.level.map(|l| l.as_str().to_string()),
        status: q.status.map(|s| s.as_str().to_string()),
        ids: None,
        hide_over_exposed: q.hide_over_exposed.unwrap_or(false),
        sort,
        limit,
        offset,
    };
    let mut conn = st.pool.acquire().await?;
    let (items, mut total) = summaries(&mut conn, &f).await?;
    if items.is_empty() && offset > 0 {
        f.offset = 0;
        f.limit = 1;
        total = summaries(&mut conn, &f).await?.1;
    }
    Ok(Api(ItemPage { items, total }))
}

// ----------------------------------------------------------------------------------- full item

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ItemOption {
    pub label: OptionLabel,
    #[schema(min_length = 1, max_length = 1000)]
    pub text: String,
}

#[derive(Serialize, ToSchema)]
pub struct ItemEvent {
    pub from_status: ItemStatus,
    pub to_status: ItemStatus,
    pub comment: String,
    pub actor_name: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize, ToSchema)]
pub struct Item {
    #[serde(flatten)]
    pub summary: ItemSummary,
    pub stem: String,
    pub options: Vec<ItemOption>,
    pub key: OptionLabel,
    pub rationale: String,
    pub version: i32,
    pub updated_at: DateTime<Utc>,
    pub history: Vec<ItemEvent>,
}

pub async fn load_item(conn: &mut PgConnection, item_id: i64) -> ApiResult<Item> {
    let summary = summaries_by_ids(&mut *conn, &[item_id])
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| AppError::not_found(format!("Item {item_id} does not exist.")))?;
    let r = sqlx::query!(
        "SELECT stem, option_a, option_b, option_c, option_d, answer_key, rationale, version, updated_at FROM items WHERE id = $1",
        item_id
    )
    .fetch_one(&mut *conn)
    .await?;
    let history = sqlx::query!(
        "SELECT e.from_status, e.to_status, e.comment, u.name AS actor_name, e.created_at
         FROM item_events e JOIN users u ON u.id = e.actor_id
         WHERE e.item_id = $1 ORDER BY e.created_at DESC, e.id DESC LIMIT 20",
        item_id
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|h| ItemEvent {
        from_status: ItemStatus::parse(&h.from_status).unwrap_or(ItemStatus::Draft),
        to_status: ItemStatus::parse(&h.to_status).unwrap_or(ItemStatus::Draft),
        comment: h.comment,
        actor_name: h.actor_name,
        created_at: h.created_at,
    })
    .collect();
    let opt = |l: OptionLabel, t: String| ItemOption { label: l, text: t };
    Ok(Item {
        summary,
        stem: r.stem,
        options: vec![
            opt(OptionLabel::A, r.option_a),
            opt(OptionLabel::B, r.option_b),
            opt(OptionLabel::C, r.option_c),
            opt(OptionLabel::D, r.option_d),
        ],
        key: OptionLabel::parse(&r.answer_key).unwrap_or(OptionLabel::A),
        rationale: r.rationale,
        version: r.version,
        updated_at: r.updated_at,
        history,
    })
}

#[utoipa::path(get, path = "/api/items/{itemId}", tag = "items", operation_id = "getItem",
    params(("itemId" = i64, Path, minimum = 1)),
    responses((status = 200, description = "The item with its key, rationale and last 20 workflow events (newest first).", body = Item), R401, R404))]
pub async fn get_item(State(st): State<AppState>, ApiPath(item_id): ApiPath<i64>) -> ApiResult<Api<Item>> {
    let item_id = id(item_id, "itemId")?;
    Ok(Api(load_item(&mut *st.pool.acquire().await?, item_id).await?))
}

// ----------------------------------------------------------------------------------- create / update

#[derive(Deserialize, ToSchema, Default)]
pub struct ItemContent {
    pub domain_id: Option<i64>,
    pub level: Option<CognitiveLevel>,
    #[schema(min_length = 1, max_length = 4000)]
    pub stem: Option<String>,
    /// Exactly A, B, C, D in order.
    #[schema(min_items = 4, max_items = 4)]
    pub options: Option<Vec<ItemOption>>,
    pub key: Option<OptionLabel>,
    #[schema(max_length = 4000)]
    pub rationale: Option<String>,
    #[schema(max_items = 50)]
    pub enemy_ids: Option<Vec<i64>>,
}

#[derive(Deserialize, ToSchema)]
pub struct ItemCreate {
    pub domain_id: i64,
    pub level: CognitiveLevel,
    #[schema(min_length = 1, max_length = 4000)]
    pub stem: String,
    #[schema(min_items = 4, max_items = 4)]
    pub options: Vec<ItemOption>,
    pub key: OptionLabel,
    #[schema(max_length = 4000)]
    pub rationale: Option<String>,
    #[schema(max_items = 50)]
    pub enemy_ids: Option<Vec<i64>>,
}

#[derive(Deserialize, ToSchema)]
pub struct ItemUpdate {
    #[schema(minimum = 1)]
    pub version: i32,
    #[serde(flatten)]
    pub content: ItemContent,
}

async fn validate_content(conn: &mut PgConnection, c: &ItemContent, self_id: Option<i64>) -> ApiResult<()> {
    let mut errs = Vec::new();
    if let Some(d) = c.domain_id {
        let exists = sqlx::query_scalar!("SELECT EXISTS(SELECT 1 FROM domains WHERE id = $1) AS \"e!\"", d).fetch_one(&mut *conn).await?;
        if !exists {
            errs.push(FieldError::new("domain_id", "Choose one of the blueprint domains."));
        }
    }
    if let Some(s) = &c.stem {
        let n = s.trim().chars().count();
        if n == 0 || s.chars().count() > 4000 {
            errs.push(FieldError::new("stem", "The stem must be 1-4000 characters."));
        }
    }
    if let Some(opts) = &c.options {
        if opts.len() != 4 || opts.iter().zip(OptionLabel::ALL).any(|(o, l)| o.label != l) {
            errs.push(FieldError::new("options", "Provide exactly four options labelled A, B, C, D in order."));
        }
        for o in opts {
            let n = o.text.trim().chars().count();
            if n == 0 || o.text.chars().count() > 1000 {
                errs.push(FieldError::new(format!("options.{}", o.label.as_str()), "Each option needs 1-1000 characters."));
            }
        }
        let mut texts: Vec<String> = opts.iter().map(|o| o.text.trim().to_lowercase()).collect();
        texts.sort();
        texts.dedup();
        if texts.len() != opts.len() {
            errs.push(FieldError::new("options", "Options must be different from each other."));
        }
    }
    if c.rationale.as_ref().is_some_and(|r| r.chars().count() > 4000) {
        errs.push(FieldError::new("rationale", "The rationale must be at most 4000 characters."));
    }
    if let Some(en) = &c.enemy_ids {
        if en.len() > 50 {
            errs.push(FieldError::new("enemy_ids", "At most 50 enemies."));
        } else {
            if self_id.is_some_and(|s| en.contains(&s)) {
                errs.push(FieldError::new("enemy_ids", "An item cannot be its own enemy."));
            }
            let found =
                sqlx::query_scalar!("SELECT count(*) AS \"n!\" FROM items WHERE id = ANY($1)", en).fetch_one(&mut *conn).await?;
            let uniq: HashSet<&i64> = en.iter().collect();
            if found != uniq.len() as i64 {
                errs.push(FieldError::new("enemy_ids", "One or more enemy items do not exist."));
            }
        }
    }
    if errs.is_empty() {
        Ok(())
    } else {
        Err(AppError::Validation(errs))
    }
}

async fn replace_enemies(conn: &mut PgConnection, item_id: i64, enemies: &[i64]) -> ApiResult<()> {
    sqlx::query!("DELETE FROM enemy_pairs WHERE item_lo = $1 OR item_hi = $1", item_id).execute(&mut *conn).await?;
    let mut others: Vec<i64> = enemies.iter().copied().filter(|e| *e != item_id).collect();
    others.sort_unstable();
    others.dedup();
    sqlx::query!(
        "INSERT INTO enemy_pairs (item_lo, item_hi)
         SELECT least($1, e), greatest($1, e) FROM UNNEST($2::bigint[]) AS e ON CONFLICT DO NOTHING",
        item_id,
        &others
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

#[utoipa::path(post, path = "/api/items", tag = "items", operation_id = "createItem", request_body = ItemCreate,
    responses((status = 201, description = "The created draft item.", body = Item), R400, R401, R403, R422))]
pub async fn create_item(State(st): State<AppState>, Extension(staff): Extension<Staff>, ApiJson(b): ApiJson<ItemCreate>) -> ApiResult<Created<Item>> {
    let content = ItemContent {
        domain_id: Some(b.domain_id),
        level: Some(b.level),
        stem: Some(b.stem),
        options: Some(b.options),
        key: Some(b.key),
        rationale: b.rationale,
        enemy_ids: b.enemy_ids,
    };
    let mut tx = st.pool.begin().await?;
    validate_content(&mut tx, &content, None).await?;
    let opts = content.options.unwrap_or_default();
    let text = |i: usize| opts.get(i).map(|o| o.text.trim().to_string()).unwrap_or_default();
    let new_id = sqlx::query_scalar!(
        "INSERT INTO items (domain_id, level, status, stem, option_a, option_b, option_c, option_d, answer_key, rationale, created_by)
         VALUES ($1, $2, 'draft', $3, $4, $5, $6, $7, $8, $9, $10) RETURNING id",
        b.domain_id,
        b.level.as_str(),
        content.stem.as_deref().map(str::trim).unwrap_or_default(),
        text(0),
        text(1),
        text(2),
        text(3),
        b.key.as_str(),
        content.rationale.as_deref().map(str::trim).unwrap_or_default(),
        staff.user_id
    )
    .fetch_one(&mut *tx)
    .await?;
    if let Some(en) = &content.enemy_ids {
        replace_enemies(&mut tx, new_id, en).await?;
    }
    let item = load_item(&mut tx, new_id).await?;
    tx.commit().await?;
    Ok(Created(item))
}

async fn lock_item(conn: &mut PgConnection, item_id: i64, version: i32) -> ApiResult<ItemStatus> {
    let row = sqlx::query!("SELECT status, version FROM items WHERE id = $1 FOR UPDATE", item_id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| AppError::not_found(format!("Item {item_id} does not exist.")))?;
    if row.version != version {
        return Err(AppError::conflict(
            "version-conflict",
            format!("This item was saved elsewhere (version {}). Reload to see the latest version.", row.version),
        ));
    }
    Ok(ItemStatus::parse(&row.status).unwrap_or(ItemStatus::Draft))
}

#[utoipa::path(patch, path = "/api/items/{itemId}", tag = "items", operation_id = "updateItem",
    params(("itemId" = i64, Path, minimum = 1)), request_body = ItemUpdate,
    responses((status = 200, description = "The updated item.", body = Item), R400, R401, R403, R404, R409, R422))]
pub async fn update_item(State(st): State<AppState>, ApiPath(item_id): ApiPath<i64>, ApiJson(b): ApiJson<ItemUpdate>) -> ApiResult<Api<Item>> {
    let item_id = id(item_id, "itemId")?;
    let c = b.content;
    let mut tx = st.pool.begin().await?;
    let status = lock_item(&mut tx, item_id, b.version).await?;
    let touches_content =
        c.domain_id.is_some() || c.level.is_some() || c.stem.is_some() || c.options.is_some() || c.key.is_some() || c.rationale.is_some();
    if touches_content && !matches!(status, ItemStatus::Draft | ItemStatus::InReview) {
        return Err(AppError::conflict(
            "item-locked",
            format!("Content of a {} item is locked. Send it back to review first.", status.as_str().replace('_', " ")),
        ));
    }
    if c.enemy_ids.is_some() && status == ItemStatus::Retired {
        return Err(AppError::conflict("item-locked", "Enemies of a retired item cannot change."));
    }
    validate_content(&mut tx, &c, Some(item_id)).await?;
    let opt = |i: usize| c.options.as_ref().and_then(|o| o.get(i)).map(|o| o.text.trim().to_string());
    sqlx::query!(
        "UPDATE items SET
            domain_id = COALESCE($2, domain_id), level = COALESCE($3, level), stem = COALESCE($4, stem),
            option_a = COALESCE($5, option_a), option_b = COALESCE($6, option_b), option_c = COALESCE($7, option_c),
            option_d = COALESCE($8, option_d), answer_key = COALESCE($9, answer_key), rationale = COALESCE($10, rationale),
            version = version + 1, updated_at = now()
         WHERE id = $1",
        item_id,
        c.domain_id,
        c.level.map(CognitiveLevel::as_str),
        c.stem.as_deref().map(str::trim),
        opt(0),
        opt(1),
        opt(2),
        opt(3),
        c.key.map(OptionLabel::as_str),
        c.rationale.as_deref().map(str::trim)
    )
    .execute(&mut *tx)
    .await?;
    if let Some(en) = &c.enemy_ids {
        replace_enemies(&mut tx, item_id, en).await?;
    }
    let item = load_item(&mut tx, item_id).await?;
    tx.commit().await?;
    Ok(Api(item))
}

#[derive(Deserialize, ToSchema)]
pub struct TransitionRequest {
    pub to: ItemStatus,
    #[schema(min_length = 1, max_length = 2000)]
    pub comment: String,
    #[schema(minimum = 1)]
    pub version: i32,
}

#[utoipa::path(post, path = "/api/items/{itemId}/transitions", tag = "items", operation_id = "transitionItem",
    params(("itemId" = i64, Path, minimum = 1)), request_body = TransitionRequest,
    responses((status = 200, description = "The item after the status change.", body = Item), R400, R401, R403, R404, R409, R422))]
pub async fn transition_item(
    State(st): State<AppState>,
    Extension(staff): Extension<Staff>,
    ApiPath(item_id): ApiPath<i64>,
    ApiJson(b): ApiJson<TransitionRequest>,
) -> ApiResult<Api<Item>> {
    let item_id = id(item_id, "itemId")?;
    let comment = b.comment.trim().to_string();
    if comment.is_empty() {
        return Err(AppError::invalid("comment", "A comment is required for every status change."));
    }
    if comment.chars().count() > 2000 {
        return Err(AppError::invalid("comment", "Keep the comment under 2000 characters."));
    }
    let mut tx = st.pool.begin().await?;
    let from = lock_item(&mut tx, item_id, b.version).await?;
    if !from.can_move_to(b.to) {
        return Err(AppError::conflict(
            "invalid-transition",
            format!("An item cannot move from {} to {}.", from.as_str(), b.to.as_str()),
        ));
    }
    sqlx::query!("UPDATE items SET status = $2, version = version + 1, updated_at = now() WHERE id = $1", item_id, b.to.as_str())
        .execute(&mut *tx)
        .await?;
    sqlx::query!(
        "INSERT INTO item_events (item_id, from_status, to_status, comment, actor_id) VALUES ($1, $2, $3, $4, $5)",
        item_id,
        from.as_str(),
        b.to.as_str(),
        comment,
        staff.user_id
    )
    .execute(&mut *tx)
    .await?;
    let item = load_item(&mut tx, item_id).await?;
    tx.commit().await?;
    Ok(Api(item))
}

// ----------------------------------------------------------------------------------- stats

#[derive(Serialize, ToSchema)]
pub struct ItemFormStat {
    pub form_id: i64,
    pub form_name: String,
    pub n: i32,
    #[schema(required = true)]
    pub p: Option<f64>,
    #[schema(required = true)]
    pub r_pb: Option<f64>,
}

#[derive(Serialize, ToSchema)]
pub struct ItemStats {
    pub item_id: i64,
    pub n: i32,
    pub p: Stat,
    pub r_pb: Stat,
    pub exposure: i32,
    pub over_exposed: bool,
    pub by_form: Vec<ItemFormStat>,
}

#[utoipa::path(get, path = "/api/items/{itemId}/stats", tag = "items", operation_id = "getItemStats",
    params(("itemId" = i64, Path, minimum = 1)),
    responses((status = 200, description = "Pooled p, r_pb and exposure plus one row per form.", body = ItemStats), R401, R404))]
pub async fn item_stats(State(st): State<AppState>, ApiPath(item_id): ApiPath<i64>) -> ApiResult<Api<ItemStats>> {
    let item_id = id(item_id, "itemId")?;
    let mut conn = st.pool.acquire().await?;
    let prog = store::program(&mut conn).await?;
    let item = sqlx::query!(
        "SELECT d.name AS domain_name, d.prior_p, d.prior_r_pb FROM items i JOIN domains d ON d.id = i.domain_id WHERE i.id = $1",
        item_id
    )
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| AppError::not_found(format!("Item {item_id} does not exist.")))?;
    let rows = sqlx::query!(
        "SELECT s.form_id, f.name AS form_name, s.n, s.p, s.r_pb
         FROM item_form_stats s JOIN forms f ON f.id = s.form_id
         WHERE s.item_id = $1 ORDER BY f.published_at NULLS LAST, f.id",
        item_id
    )
    .fetch_all(&mut *conn)
    .await?;
    let n: i32 = rows.iter().map(|r| r.n).sum();
    let p_rows: Vec<(i32, Option<f64>, &str)> = rows.iter().map(|r| (r.n, r.p, r.form_name.as_str())).collect();
    let r_rows: Vec<(i32, Option<f64>, &str)> = rows.iter().map(|r| (r.n, r.r_pb, r.form_name.as_str())).collect();
    let p_pooled = pooled(&p_rows);
    let estimated = n < prog.min_n_for_stats || p_pooled.is_none();
    let ctx = StatCtx { estimated, n, min_n: prog.min_n_for_stats, domain: &item.domain_name };
    let p = pooled_stat(&ctx, "p", "p-value", &p_rows, item.prior_p);
    let r_pb = pooled_stat(&ctx, "r_pb", "Point-biserial (corrected)", &r_rows, item.prior_r_pb);
    Ok(Api(ItemStats {
        item_id,
        n,
        p,
        r_pb,
        exposure: n,
        over_exposed: n > prog.max_exposure,
        by_form: rows.into_iter().map(|r| ItemFormStat { form_id: r.form_id, form_name: r.form_name, n: r.n, p: r.p, r_pb: r.r_pb }).collect(),
    }))
}

fn pooled(rows: &[(i32, Option<f64>, &str)]) -> Option<f64> {
    let (num, den) = rows.iter().fold((0.0, 0.0), |(a, b), (n, v, _)| match v {
        Some(v) => (a + f64::from(*n) * v, b + f64::from(*n)),
        None => (a, b),
    });
    (den > 0.0).then(|| num / den)
}

struct StatCtx<'a> {
    estimated: bool,
    n: i32,
    min_n: i32,
    domain: &'a str,
}

fn pooled_stat(ctx: &StatCtx<'_>, key: &str, label: &str, rows: &[(i32, Option<f64>, &str)], prior: f64) -> Stat {
    let n = ctx.n;
    if ctx.estimated {
        let t = ExplainTrace::new(key, label, format!("{key} = domain prior (fewer than {} responses)", ctx.min_n))
            .input("Responses", i64::from(n), "all published forms")
            .input("Domain prior", prior, format!("domain prior for {} (estimated)", ctx.domain))
            .step(format!("n = {n} < {}, so the {} prior is used: {}", ctx.min_n, ctx.domain, fmt(prior, 2)))
            .sentence(format!("Not enough history yet; using the typical value for {}.", ctx.domain))
            .caveat("Bank stats refresh when results are computed (after a simulation, a submission, or opening Results).");
        return Stat::new(Some(prior), t).estimated(true);
    }
    let mut t = ExplainTrace::new(key, label, format!("{key} = sum(n_f * {key}_f) / sum(n_f)"));
    let mut terms = Vec::new();
    for (fn_, v, form) in rows {
        if let Some(v) = v {
            t = t.input(format!("{key} on {form}"), *v, format!("{form}, {fn_} submitted attempts"));
            terms.push(format!("{fn_} * {}", fmt(*v, 4)));
        }
    }
    let v = pooled(rows).unwrap_or(prior);
    t = t.step(format!("{key} = ({}) / {n} = {}", terms.join(" + "), fmt(v, 4)));
    t = if key == "p" {
        t.sentence(format!("{} of candidates chose the key.", pct(v)))
    } else if v >= 0.2 {
        t.sentence("Candidates who got this right scored higher on the rest of the test.")
    } else {
        t.sentence("This item separates stronger from weaker candidates only weakly.")
    };
    Stat::new(Some(v), t)
}
