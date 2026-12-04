//! Results of published forms: KPIs, histogram, item analysis, distractor detail.

use std::collections::HashMap;

use axum::extract::State;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use super::{id, Api, ApiPath, ApiQuery, AppState};
use crate::engine::analysis::{FormKpis, HistogramBin, ResultFlag};
use crate::engine::{FlagCode, ItemStatus, OptionLabel, Stat};
use crate::error::{AppError, ApiResult};
use crate::openapi::{R400, R401, R404, R409};
use crate::store::{self, CachedAnalysis, Snapshot};

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ResultsQuery {
    /// Limit the analysis to one sitting of this form.
    #[param(minimum = 1)]
    pub sitting_id: Option<i64>,
}

#[derive(Serialize, ToSchema)]
pub struct OptionShare {
    pub label: OptionLabel,
    pub share: f64,
}

#[derive(Serialize, ToSchema)]
pub struct ResultItem {
    pub item_id: i64,
    pub code: String,
    pub position: i32,
    pub domain_id: i64,
    /// Current bank status (in_review after Send to review).
    pub status: ItemStatus,
    #[schema(required = true)]
    pub p: Option<f64>,
    #[schema(required = true)]
    pub r_pb: Option<f64>,
    pub flags: Vec<FlagCode>,
    /// Share of all candidates choosing each option.
    pub option_shares: Vec<OptionShare>,
}

#[derive(Serialize, ToSchema)]
pub struct FormResults {
    pub form_id: i64,
    pub form_name: String,
    #[schema(required = true)]
    pub sitting_id: Option<i64>,
    pub length: i32,
    pub cut_score: i32,
    pub computed_at: DateTime<Utc>,
    pub kpis: FormKpis,
    /// One entry per total score 0..length, zero counts included.
    pub histogram: Vec<HistogramBin>,
    pub items: Vec<ResultItem>,
}

#[derive(Serialize, ToSchema)]
pub struct Distractor {
    pub label: OptionLabel,
    pub text: String,
    pub is_key: bool,
    pub share: f64,
    pub share_upper: f64,
    pub share_lower: f64,
    #[schema(required = true)]
    pub r_pb: Option<f64>,
    pub flags: Vec<FlagCode>,
}

#[derive(Serialize, ToSchema)]
pub struct ResultItemDetail {
    pub item_id: i64,
    pub code: String,
    pub position: i32,
    pub status: ItemStatus,
    /// From the published snapshot.
    pub stem: String,
    pub key: OptionLabel,
    pub n: i64,
    /// Size of the top 27% group by total score.
    pub upper_n: i64,
    pub lower_n: i64,
    pub p: Stat,
    pub r_pb: Stat,
    pub flags: Vec<ResultFlag>,
    /// All four options, key included (is_key marks it).
    pub distractors: Vec<Distractor>,
}

struct Ctx {
    name: String,
    length: i32,
    cut: i32,
    analysis: CachedAnalysis,
    items: HashMap<i64, (i32, String, ItemStatus, Snapshot)>,
}

async fn context(st: &AppState, form_id: i64, sitting_id: Option<i64>) -> ApiResult<Ctx> {
    let form = sqlx::query!("SELECT name, status, length, cut_score FROM forms WHERE id = $1", form_id)
        .fetch_optional(&st.pool)
        .await?
        .ok_or_else(|| AppError::not_found(format!("Form {form_id} does not exist.")))?;
    if form.status != "published" {
        return Err(AppError::conflict("form-not-published", "Results exist only for published forms."));
    }
    let sitting_name = match sitting_id {
        Some(sid) => Some(
            sqlx::query_scalar!("SELECT name FROM sittings WHERE id = $1 AND form_id = $2", sid, form_id)
                .fetch_optional(&st.pool)
                .await?
                .ok_or_else(|| AppError::not_found(format!("Sitting {sid} of this form does not exist.")))?,
        ),
        None => None,
    };
    // Lazily close attempts whose time ran out so they count.
    for f in store::finalize_expired(&st.pool).await? {
        if f != form_id {
            store::spawn_refresh(st, f);
        }
    }
    let analysis = store::form_analysis(st, form_id, sitting_id.unwrap_or(0), &form.name, sitting_name.as_deref()).await?;
    let rows = sqlx::query!(
        r#"SELECT fi.item_id, fi.position, fi.snapshot, i.code AS "code!", i.status
           FROM form_items fi JOIN items i ON i.id = fi.item_id WHERE fi.form_id = $1"#,
        form_id
    )
    .fetch_all(&st.pool)
    .await?;
    let mut items = HashMap::new();
    for r in rows {
        let snap = store::parse_snapshot(r.snapshot)?;
        items.insert(r.item_id, (r.position, r.code, ItemStatus::parse(&r.status).unwrap_or(ItemStatus::Draft), snap));
    }
    Ok(Ctx { name: form.name, length: form.length, cut: form.cut_score, analysis, items })
}

#[utoipa::path(get, path = "/api/forms/{formId}/results", tag = "results", operation_id = "getFormResults",
    params(("formId" = i64, Path, minimum = 1), ResultsQuery),
    responses((status = 200, description = "Form-level analysis.", body = FormResults), R400, R401, R404, R409))]
pub async fn form_results(State(st): State<AppState>, ApiPath(form_id): ApiPath<i64>, ApiQuery(q): ApiQuery<ResultsQuery>) -> ApiResult<Api<FormResults>> {
    let form_id = id(form_id, "formId")?;
    if let Some(s) = q.sitting_id {
        id(s, "sitting_id")?;
    }
    let ctx = context(&st, form_id, q.sitting_id).await?;
    let a = ctx.analysis.analysis;
    let items = a
        .items
        .into_iter()
        .map(|ia| {
            let (code, status, domain_id) = ctx
                .items
                .get(&ia.item_id)
                .map_or((String::new(), ItemStatus::Approved, 0), |(_, c, s, snap)| (c.clone(), *s, snap.domain_id));
            ResultItem {
                item_id: ia.item_id,
                code,
                position: ia.position,
                domain_id,
                status,
                p: ia.p.value,
                r_pb: ia.r_pb.value,
                flags: ia.flags.iter().map(|f| f.code).collect(),
                option_shares: ia.options.iter().map(|o| OptionShare { label: o.label, share: o.share }).collect(),
            }
        })
        .collect();
    Ok(Api(FormResults {
        form_id,
        form_name: ctx.name,
        sitting_id: q.sitting_id,
        length: ctx.length,
        cut_score: ctx.cut,
        computed_at: ctx.analysis.computed_at,
        kpis: a.kpis,
        histogram: a.histogram,
        items,
    }))
}

#[utoipa::path(get, path = "/api/forms/{formId}/results/items/{itemId}", tag = "results", operation_id = "getResultItem",
    params(("formId" = i64, Path, minimum = 1), ("itemId" = i64, Path, minimum = 1), ResultsQuery),
    responses((status = 200, description = "One item's analysis on this form (staff only; includes the key).", body = ResultItemDetail), R400, R401, R404, R409))]
pub async fn result_item(
    State(st): State<AppState>,
    ApiPath((form_id, item_id)): ApiPath<(i64, i64)>,
    ApiQuery(q): ApiQuery<ResultsQuery>,
) -> ApiResult<Api<ResultItemDetail>> {
    let form_id = id(form_id, "formId")?;
    let item_id = id(item_id, "itemId")?;
    let ctx = context(&st, form_id, q.sitting_id).await?;
    let a = ctx.analysis.analysis;
    let (upper_n, lower_n) = (a.upper_n, a.lower_n);
    let ia = a
        .items
        .into_iter()
        .find(|i| i.item_id == item_id)
        .ok_or_else(|| AppError::not_found(format!("Item {item_id} is not on this form.")))?;
    let (_, code, status, snap) =
        ctx.items.get(&item_id).cloned().ok_or_else(|| AppError::not_found(format!("Item {item_id} is not on this form.")))?;
    let text_of = |l: OptionLabel| snap.options.iter().find(|o| o.label == l.as_str()).map(|o| o.text.clone()).unwrap_or_default();
    let distractors = if ia.options.is_empty() {
        OptionLabel::ALL
            .iter()
            .map(|l| Distractor {
                label: *l,
                text: text_of(*l),
                is_key: *l == ia.key,
                share: 0.0,
                share_upper: 0.0,
                share_lower: 0.0,
                r_pb: None,
                flags: vec![],
            })
            .collect()
    } else {
        ia.options
            .iter()
            .map(|o| Distractor {
                label: o.label,
                text: text_of(o.label),
                is_key: o.label == ia.key,
                share: o.share,
                share_upper: o.share_upper,
                share_lower: o.share_lower,
                r_pb: o.r_pb,
                flags: o.flags.clone(),
            })
            .collect()
    };
    Ok(Api(ResultItemDetail {
        item_id,
        code,
        position: ia.position,
        status,
        stem: snap.stem.clone(),
        key: ia.key,
        n: ia.n,
        upper_n,
        lower_n,
        p: ia.p,
        r_pb: ia.r_pb,
        flags: ia.flags,
        distractors,
    }))
}
