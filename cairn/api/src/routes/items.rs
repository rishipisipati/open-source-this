//! #15 items, #16 histogram, #17 item detail, #18 templates, #19 generate.

use axum::extract::{Path, RawQuery, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::{DateTime, Utc};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::auth::CurrentUser;
use crate::engine::items as tpl;
use crate::engine::Domain;
use crate::error::{parse_uuid, ApiError, ApiJson, ApiResult, Problem};
use crate::AppState;

#[derive(Serialize, utoipa::ToSchema)]
pub struct ItemSummary {
    pub id: Uuid,
    pub code: String,
    pub stem: String,
    pub domain: Domain,
    pub grade_min: i16,
    pub grade_max: i16,
    pub b: f64,
    pub template_id: String,
    pub administered: i64,
    pub p_value: Option<f64>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ItemPage {
    pub items: Vec<ItemSummary>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

fn p_value(administered: i64, correct: i64) -> Option<f64> {
    (administered > 0).then(|| ((correct as f64 / administered as f64) * 100.0).round() / 100.0)
}

/// Parsed filters shared by #15 and #16 (repeatable `domain` and `grade`).
#[derive(Default)]
struct Filters {
    domains: Option<Vec<String>>,
    grades: Option<Vec<i16>>,
    b_min: Option<f64>,
    b_max: Option<f64>,
    q: Option<String>,
    sort: String,
    page: i64,
    page_size: i64,
}

fn parse_filters(raw: Option<String>) -> ApiResult<Filters> {
    let pairs: Vec<(String, String)> = serde_urlencoded::from_str(raw.as_deref().unwrap_or(""))
        .map_err(|_| ApiError::validation("query", "The query string is malformed."))?;
    let mut f = Filters { sort: "code".into(), page: 1, page_size: 50, ..Default::default() };
    let num = |k: &str, v: &str| -> ApiResult<f64> {
        v.parse::<f64>().ok().filter(|x| x.is_finite()).ok_or_else(|| ApiError::validation(k, "Must be a number."))
    };
    let int = |k: &str, v: &str| -> ApiResult<i64> { v.parse::<i64>().map_err(|_| ApiError::validation(k, "Must be a whole number.")) };
    for (k, v) in pairs {
        match k.as_str() {
            "domain" | "domain[]" => {
                if Domain::parse(&v).is_none() {
                    return Err(ApiError::validation("domain", format!("Unknown domain '{v}'.")));
                }
                f.domains.get_or_insert_with(Vec::new).push(v);
            }
            "grade" | "grade[]" => {
                let g = int("grade", &v)?;
                if !(0..=6).contains(&g) {
                    return Err(ApiError::validation("grade", "Grade must be 0 to 6."));
                }
                f.grades.get_or_insert_with(Vec::new).push(g as i16);
            }
            "b_min" => f.b_min = Some(num("b_min", &v)?),
            "b_max" => f.b_max = Some(num("b_max", &v)?),
            "q" => {
                if v.chars().count() > 100 {
                    return Err(ApiError::validation("q", "Search is limited to 100 characters."));
                }
                let t = v.trim();
                if !t.is_empty() {
                    f.q = Some(t.to_string());
                }
            }
            "sort" => {
                const OK: [&str; 8] = ["code", "-code", "b", "-b", "administered", "-administered", "p_value", "-p_value"];
                if !OK.contains(&v.as_str()) {
                    return Err(ApiError::validation("sort", "Unknown sort."));
                }
                f.sort = v;
            }
            "page" => {
                f.page = int("page", &v)?;
                if f.page < 1 {
                    return Err(ApiError::validation("page", "Page starts at 1."));
                }
            }
            "page_size" => {
                f.page_size = int("page_size", &v)?;
                if !(1..=200).contains(&f.page_size) {
                    return Err(ApiError::validation("page_size", "Page size must be 1 to 200."));
                }
            }
            _ => {}
        }
    }
    if let (Some(a), Some(b)) = (f.b_min, f.b_max) {
        if a > b {
            return Err(ApiError::validation("b_min", "b_min must not exceed b_max."));
        }
    }
    Ok(f)
}

fn like_pattern(q: &str) -> String {
    let escaped = q.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
    format!("%{escaped}%")
}

#[utoipa::path(get, path = "/api/v1/items", operation_id = "listItems",
    responses((status = 200, body = ItemPage), (status = 422, body = Problem), (status = "4XX", body = Problem)))]
pub async fn list_items(State(st): State<AppState>, _user: CurrentUser, RawQuery(raw): RawQuery) -> ApiResult<Json<ItemPage>> {
    let f = parse_filters(raw)?;
    let pattern = f.q.as_deref().map(like_pattern);
    let offset = (f.page - 1).saturating_mul(f.page_size);
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM items i
           WHERE ($1::text[] IS NULL OR i.domain = ANY($1))
             AND ($2::int2[] IS NULL OR EXISTS (SELECT 1 FROM unnest($2::int2[]) g WHERE g BETWEEN i.grade_min AND i.grade_max))
             AND ($3::float8 IS NULL OR i.b >= $3) AND ($4::float8 IS NULL OR i.b <= $4)
             AND ($5::text IS NULL OR i.stem ILIKE $5 OR i.code ILIKE $5)"#,
        f.domains.as_deref() as Option<&[String]>,
        f.grades.as_deref() as Option<&[i16]>,
        f.b_min,
        f.b_max,
        pattern
    )
    .fetch_one(&st.pool)
    .await?;
    let rows = sqlx::query!(
        r#"WITH filtered AS (
               SELECT i.id, i.code, i.stem, i.domain, i.grade_min, i.grade_max, i.b, i.template_id FROM items i
               WHERE ($1::text[] IS NULL OR i.domain = ANY($1))
                 AND ($2::int2[] IS NULL OR EXISTS (SELECT 1 FROM unnest($2::int2[]) g WHERE g BETWEEN i.grade_min AND i.grade_max))
                 AND ($3::float8 IS NULL OR i.b >= $3) AND ($4::float8 IS NULL OR i.b <= $4)
                 AND ($5::text IS NULL OR i.stem ILIKE $5 OR i.code ILIKE $5)
           ), stats AS (
               SELECT r.item_id, count(*) AS administered, count(*) FILTER (WHERE r.correct) AS correct
               FROM responses r WHERE r.sim_true_theta IS NULL AND r.item_id IN (SELECT id FROM filtered)
               GROUP BY r.item_id
           )
           SELECT f.id, f.code, f.stem, f.domain, f.grade_min, f.grade_max, f.b, f.template_id,
                  COALESCE(s.administered, 0) AS "administered!", COALESCE(s.correct, 0) AS "correct!"
           FROM filtered f LEFT JOIN stats s ON s.item_id = f.id
           ORDER BY
             CASE WHEN $6 = 'b' THEN f.b END ASC,
             CASE WHEN $6 = '-b' THEN f.b END DESC,
             CASE WHEN $6 = 'administered' THEN COALESCE(s.administered, 0) END ASC,
             CASE WHEN $6 = '-administered' THEN COALESCE(s.administered, 0) END DESC,
             CASE WHEN $6 = 'p_value' THEN s.correct::float8 / NULLIF(s.administered, 0) END ASC NULLS LAST,
             CASE WHEN $6 = '-p_value' THEN s.correct::float8 / NULLIF(s.administered, 0) END DESC NULLS LAST,
             CASE WHEN $6 = '-code' THEN f.code END DESC,
             f.code ASC
           LIMIT $7 OFFSET $8"#,
        f.domains.as_deref() as Option<&[String]>,
        f.grades.as_deref() as Option<&[i16]>,
        f.b_min,
        f.b_max,
        pattern,
        f.sort,
        f.page_size,
        offset
    )
    .fetch_all(&st.pool)
    .await?;
    let items = rows
        .into_iter()
        .map(|r| ItemSummary {
            id: r.id,
            code: r.code,
            stem: r.stem,
            domain: Domain::parse(&r.domain).unwrap_or(Domain::NumberSense),
            grade_min: r.grade_min,
            grade_max: r.grade_max,
            b: r.b,
            template_id: r.template_id,
            administered: r.administered,
            p_value: p_value(r.administered, r.correct),
        })
        .collect();
    Ok(Json(ItemPage { items, total, page: f.page, page_size: f.page_size }))
}

#[derive(Serialize, Default, utoipa::ToSchema)]
pub struct DomainCounts {
    pub number_sense: i64,
    pub operations: i64,
    pub fractions: i64,
    pub measurement: i64,
    pub ratio: i64,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Bin {
    pub lo: f64,
    pub hi: f64,
    pub by_domain: DomainCounts,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Histogram {
    pub min: f64,
    pub max: f64,
    pub bin_width: f64,
    pub bins: Vec<Bin>,
}

#[utoipa::path(get, path = "/api/v1/items/histogram", operation_id = "getItemHistogram",
    responses((status = 200, body = Histogram), (status = 422, body = Problem), (status = "4XX", body = Problem)))]
pub async fn histogram(State(st): State<AppState>, _user: CurrentUser, RawQuery(raw): RawQuery) -> ApiResult<Json<Histogram>> {
    let f = parse_filters(raw)?;
    let rows = sqlx::query!(
        r#"SELECT LEAST(GREATEST(width_bucket(i.b, -3, 3, 24), 1), 24) AS "bin!", i.domain, count(*) AS "n!"
           FROM items i
           WHERE ($1::text[] IS NULL OR i.domain = ANY($1))
             AND ($2::int2[] IS NULL OR EXISTS (SELECT 1 FROM unnest($2::int2[]) g WHERE g BETWEEN i.grade_min AND i.grade_max))
           GROUP BY 1, 2"#,
        f.domains.as_deref() as Option<&[String]>,
        f.grades.as_deref() as Option<&[i16]>
    )
    .fetch_all(&st.pool)
    .await?;
    let mut bins: Vec<Bin> = (0..24)
        .map(|k| Bin { lo: -3.0 + 0.25 * k as f64, hi: -3.0 + 0.25 * (k + 1) as f64, by_domain: DomainCounts::default() })
        .collect();
    for r in rows {
        let Some(bin) = bins.get_mut((r.bin - 1).clamp(0, 23) as usize) else { continue };
        let c = &mut bin.by_domain;
        match Domain::parse(&r.domain) {
            Some(Domain::NumberSense) => c.number_sense += r.n,
            Some(Domain::Operations) => c.operations += r.n,
            Some(Domain::Fractions) => c.fractions += r.n,
            Some(Domain::Measurement) => c.measurement += r.n,
            Some(Domain::Ratio) => c.ratio += r.n,
            None => {}
        }
    }
    Ok(Json(Histogram { min: -3.0, max: 3.0, bin_width: 0.25, bins }))
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ItemDetail {
    pub id: Uuid,
    pub code: String,
    pub stem: String,
    pub domain: Domain,
    pub grade_min: i16,
    pub grade_max: i16,
    pub b: f64,
    pub template_id: String,
    pub administered: i64,
    pub p_value: Option<f64>,
    pub choices: Vec<String>,
    pub answer_index: i16,
    #[schema(value_type = Option<Object>)]
    pub visual: Option<Value>,
    pub template_name: String,
    #[schema(value_type = Object)]
    pub params: Value,
    pub correct: i64,
    pub last_administered_at: Option<DateTime<Utc>>,
}

#[utoipa::path(get, path = "/api/v1/items/{itemId}", operation_id = "getItem",
    params(("itemId" = Uuid, Path)),
    responses((status = 200, body = ItemDetail), (status = "4XX", body = Problem)))]
pub async fn get_item(State(st): State<AppState>, _user: CurrentUser, Path(id): Path<String>) -> ApiResult<Json<ItemDetail>> {
    let id = parse_uuid(&id)?;
    let r = sqlx::query!(
        r#"SELECT i.id, i.code, i.stem, i.domain, i.grade_min, i.grade_max, i.b, i.template_id, i.choices, i.answer_index,
                  i.visual, i.params, t.name AS template_name,
                  (SELECT count(*) FROM responses r WHERE r.item_id = i.id AND r.sim_true_theta IS NULL) AS "administered!",
                  (SELECT count(*) FROM responses r WHERE r.item_id = i.id AND r.sim_true_theta IS NULL AND r.correct) AS "correct!",
                  (SELECT max(r.answered_at) FROM responses r WHERE r.item_id = i.id AND r.sim_true_theta IS NULL) AS last_administered_at
           FROM items i JOIN item_templates t ON t.id = i.template_id WHERE i.id = $1"#,
        id
    )
    .fetch_optional(&st.pool)
    .await?
    .ok_or_else(ApiError::not_found)?;
    Ok(Json(ItemDetail {
        id: r.id,
        code: r.code,
        stem: r.stem,
        domain: Domain::parse(&r.domain).unwrap_or(Domain::NumberSense),
        grade_min: r.grade_min,
        grade_max: r.grade_max,
        b: r.b,
        template_id: r.template_id,
        administered: r.administered,
        p_value: p_value(r.administered, r.correct),
        choices: r.choices,
        answer_index: r.answer_index,
        visual: r.visual,
        template_name: r.template_name,
        params: r.params,
        correct: r.correct,
        last_administered_at: r.last_administered_at,
    }))
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct TemplateDto {
    pub id: String,
    pub name: String,
    pub domain: Domain,
    pub grade_min: i16,
    pub grade_max: i16,
    pub description: String,
    pub difficulty_model: String,
    pub item_count: i64,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct TemplateList {
    pub templates: Vec<TemplateDto>,
}

#[utoipa::path(get, path = "/api/v1/item-templates", operation_id = "listItemTemplates",
    responses((status = 200, body = TemplateList), (status = "4XX", body = Problem)))]
pub async fn list_templates(State(st): State<AppState>, _user: CurrentUser) -> ApiResult<Json<TemplateList>> {
    let rows = sqlx::query!(
        r#"SELECT t.id, t.name, t.domain, t.grade_min, t.grade_max, t.description, t.difficulty_model,
                  (SELECT count(*) FROM items i WHERE i.template_id = t.id) AS "item_count!"
           FROM item_templates t ORDER BY array_position(ARRAY['number_sense','operations','fractions','measurement','ratio'], t.domain), t.grade_min, t.id"#
    )
    .fetch_all(&st.pool)
    .await?;
    let templates = rows
        .into_iter()
        .map(|r| TemplateDto {
            id: r.id,
            name: r.name,
            domain: Domain::parse(&r.domain).unwrap_or(Domain::NumberSense),
            grade_min: r.grade_min,
            grade_max: r.grade_max,
            description: r.description,
            difficulty_model: r.difficulty_model,
            item_count: r.item_count,
        })
        .collect();
    Ok(Json(TemplateList { templates }))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct GenerateRequest {
    pub count: i64,
    pub seed: Option<i64>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct GenerateResult {
    pub template_id: String,
    pub template_name: String,
    pub requested: i64,
    pub created: i64,
    pub items: Vec<ItemSummary>,
}

/// Insert drafts with UNNEST; duplicates (same params) are skipped. Returns the created rows.
pub async fn insert_drafts(
    conn: &mut sqlx::PgConnection,
    t: &tpl::Template,
    drafts: &[tpl::Draft],
    ids: Option<&[Uuid]>,
    codes: Option<&[String]>,
) -> ApiResult<Vec<ItemSummary>> {
    let n = drafts.len();
    let ids: Vec<Uuid> = match ids {
        Some(v) => v.to_vec(),
        None => (0..n).map(|_| Uuid::new_v4()).collect(),
    };
    let codes: Vec<Option<String>> = match codes {
        Some(v) => v.iter().cloned().map(Some).collect(),
        None => vec![None; n],
    };
    let params: Vec<Value> = drafts.iter().map(|d| d.params.clone()).collect();
    let stems: Vec<String> = drafts.iter().map(|d| d.stem.clone()).collect();
    // text[] columns cannot be nested in UNNEST; pass choices as a JSON array per row.
    let choices: Vec<Value> = drafts.iter().map(|d| serde_json::json!(d.choices)).collect();
    let answers: Vec<i16> = drafts.iter().map(|d| d.answer_index).collect();
    let visuals: Vec<Option<Value>> = drafts.iter().map(|d| d.visual.clone()).collect();
    let bs: Vec<f64> = drafts.iter().map(|d| d.b).collect();
    let bands: Vec<(i16, i16)> = drafts.iter().map(|d| t.band_for(d.b)).collect();
    let gmin: Vec<i16> = bands.iter().map(|b| b.0).collect();
    let gmax: Vec<i16> = bands.iter().map(|b| b.1).collect();
    let rows = sqlx::query!(
        r#"INSERT INTO items (id, code, template_id, params, stem, choices, answer_index, visual, domain, grade_min, grade_max, b)
           SELECT u.id, COALESCE(u.code, $3 || '-' || lpad(nextval('item_code_seq')::text, 4, '0')), $1, u.params, u.stem,
                  ARRAY(SELECT jsonb_array_elements_text(u.choices)), u.answer_index, u.visual, $2, u.gmin, u.gmax, u.b
           FROM UNNEST($4::uuid[], $5::text[], $6::jsonb[], $7::text[], $8::jsonb[], $9::int2[], $10::jsonb[], $11::int2[], $12::int2[], $13::float8[])
                WITH ORDINALITY AS u(id, code, params, stem, choices, answer_index, visual, gmin, gmax, b, ord)
           ORDER BY u.ord
           ON CONFLICT (template_id, params) DO NOTHING
           RETURNING id, code, stem, domain, grade_min, grade_max, b, template_id"#,
        t.id,
        t.domain.as_str(),
        t.code_prefix,
        &ids,
        &codes as &[Option<String>],
        &params,
        &stems,
        &choices,
        &answers,
        &visuals as &[Option<Value>],
        &gmin,
        &gmax,
        &bs
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| ItemSummary {
            id: r.id,
            code: r.code,
            stem: r.stem,
            domain: Domain::parse(&r.domain).unwrap_or(t.domain),
            grade_min: r.grade_min,
            grade_max: r.grade_max,
            b: r.b,
            template_id: r.template_id,
            administered: 0,
            p_value: None,
        })
        .collect())
}

#[utoipa::path(post, path = "/api/v1/item-templates/{templateId}/generate", operation_id = "generateItems",
    params(("templateId" = String, Path)), request_body = GenerateRequest,
    responses((status = 201, body = GenerateResult), (status = 422, body = Problem), (status = "4XX", body = Problem)))]
pub async fn generate(
    State(st): State<AppState>,
    user: CurrentUser,
    Path(template_id): Path<String>,
    ApiJson(body): ApiJson<GenerateRequest>,
) -> ApiResult<(StatusCode, Json<GenerateResult>)> {
    user.require_admin()?;
    let t = tpl::find(&template_id).ok_or_else(ApiError::not_found)?;
    if !(1..=50).contains(&body.count) {
        return Err(ApiError::validation("count", "Count must be 1 to 50."));
    }
    let seed = match body.seed {
        Some(s) if (0..=2_147_483_647).contains(&s) => s as u64,
        Some(_) => return Err(ApiError::validation("seed", "Seed must be between 0 and 2147483647.")),
        None => rand::random::<u32>() as u64,
    };
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut tx = st.pool.begin().await?;
    let existing: std::collections::HashSet<String> =
        sqlx::query_scalar!("SELECT params::text AS \"p!\" FROM items WHERE template_id = $1", t.id)
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .filter_map(|p| serde_json::from_str::<Value>(&p).ok().map(|v| v.to_string()))
            .collect();
    let drafts = tpl::draw_distinct(t, &mut rng, body.count as usize, &existing);
    let items = if drafts.is_empty() { vec![] } else { insert_drafts(&mut tx, t, &drafts, None, None).await? };
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(GenerateResult {
            template_id: t.id.into(),
            template_name: t.name.into(),
            requested: body.count,
            created: items.len() as i64,
            items,
        }),
    ))
}
