//! #20 get settings, #21 put settings, #22 tier-cut preview.

use std::collections::{BTreeMap, HashMap};

use axum::extract::State;
use axum::Json;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::CurrentUser;
use crate::db::{self, CutMap, WindowDto};
use crate::engine::norms::{self, Cuts};
use crate::engine::rule::RuleParams;
use crate::engine::{Season, Tier};
use crate::error::{is_constraint, ApiError, ApiJson, ApiResult, Problem};
use crate::AppState;

#[derive(Serialize, Deserialize, Clone, Copy, utoipa::ToSchema)]
pub struct TierCutDto {
    pub grade: i64,
    pub season: Season,
    pub on_track_min: i64,
    pub watch_min: i64,
    pub support_min: i64,
}

#[derive(Serialize, Deserialize, Clone, Copy, utoipa::ToSchema)]
pub struct DecisionRuleDto {
    pub consecutive_points: i64,
    pub min_probes_for_trend: i64,
    pub slope_tolerance: f64,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Defaults {
    pub tier_cut: Cuts,
    pub decision_rule: DecisionRuleDto,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct SettingsDto {
    pub version: i32,
    pub editable: bool,
    pub windows: Vec<WindowDto>,
    pub tier_cuts: Vec<TierCutDto>,
    pub decision_rule: DecisionRuleDto,
    pub rule_text: String,
    pub defaults: Defaults,
}

fn rule_dto(p: &RuleParams) -> DecisionRuleDto {
    DecisionRuleDto {
        consecutive_points: p.consecutive_points as i64,
        min_probes_for_trend: p.min_probes_for_trend as i64,
        slope_tolerance: p.slope_tolerance,
    }
}

async fn load_settings(st: &AppState, user: &CurrentUser) -> ApiResult<SettingsDto> {
    let (params, version) = db::rule_params(&st.pool).await?;
    let windows = db::current_windows(&st.pool).await?;
    let cuts = db::load_cuts(&st.pool).await?;
    let mut tier_cuts = Vec::with_capacity(21);
    for g in 0..=6i16 {
        for s in Season::ALL {
            let c = db::cuts_for(&cuts, g, s);
            tier_cuts.push(TierCutDto {
                grade: g as i64,
                season: s,
                on_track_min: c.on_track_min as i64,
                watch_min: c.watch_min as i64,
                support_min: c.support_min as i64,
            });
        }
    }
    Ok(SettingsDto {
        version,
        editable: user.is_admin(),
        windows,
        tier_cuts,
        decision_rule: rule_dto(&params),
        rule_text: params.text(),
        defaults: Defaults { tier_cut: Cuts::DEFAULT, decision_rule: rule_dto(&RuleParams::DEFAULT) },
    })
}

#[utoipa::path(get, path = "/api/v1/settings", operation_id = "getSettings",
    responses((status = 200, body = SettingsDto), (status = "4XX", body = Problem)))]
pub async fn get_settings(State(st): State<AppState>, user: CurrentUser) -> ApiResult<Json<SettingsDto>> {
    Ok(Json(load_settings(&st, &user).await?))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct WindowUpdate {
    pub id: Uuid,
    pub name: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct SettingsUpdate {
    pub version: i64,
    pub windows: Vec<WindowUpdate>,
    pub tier_cuts: Vec<TierCutDto>,
    pub decision_rule: DecisionRuleDto,
}

type Errors = BTreeMap<String, Vec<String>>;

fn push(errs: &mut Errors, k: String, m: &str) {
    errs.entry(k).or_default().push(m.to_string());
}

/// Validate cut rows; returns the parsed rows keyed by (grade, season).
fn validate_cuts(rows: &[TierCutDto], errs: &mut Errors) -> Vec<((i16, Season), Cuts)> {
    if rows.len() > 21 {
        push(errs, "tier_cuts".into(), "At most 21 rows (7 grades × 3 seasons).");
    }
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        if !(0..=6).contains(&r.grade) {
            push(errs, format!("tier_cuts[{i}].grade"), "Grade must be 0 to 6.");
            continue;
        }
        if !seen.insert((r.grade, r.season)) {
            push(errs, format!("tier_cuts[{i}].grade"), "This grade and season appear twice.");
        }
        let in_range = |v: i64| (1..=99).contains(&v);
        if !in_range(r.on_track_min) {
            push(errs, format!("tier_cuts[{i}].on_track_min"), "Cut scores must be between 1 and 99.");
        }
        if !in_range(r.watch_min) {
            push(errs, format!("tier_cuts[{i}].watch_min"), "Cut scores must be between 1 and 99.");
        }
        if !in_range(r.support_min) {
            push(errs, format!("tier_cuts[{i}].support_min"), "Cut scores must be between 1 and 99.");
        }
        if !(in_range(r.on_track_min) && in_range(r.watch_min) && in_range(r.support_min)) {
            continue;
        }
        let c = Cuts { on_track_min: r.on_track_min as i16, watch_min: r.watch_min as i16, support_min: r.support_min as i16 };
        if !c.is_valid() {
            let msg = "Cut scores must be in order: On Track ≥ Watch ≥ Support.";
            if c.on_track_min <= c.watch_min {
                push(errs, format!("tier_cuts[{i}].watch_min"), msg);
            } else {
                push(errs, format!("tier_cuts[{i}].support_min"), msg);
            }
            continue;
        }
        out.push(((r.grade as i16, r.season), c));
    }
    out
}

#[utoipa::path(put, path = "/api/v1/settings", operation_id = "putSettings",
    request_body = SettingsUpdate,
    responses((status = 200, body = SettingsDto), (status = 409, body = Problem), (status = 422, body = Problem), (status = "4XX", body = Problem)))]
pub async fn put_settings(
    State(st): State<AppState>,
    user: CurrentUser,
    ApiJson(body): ApiJson<SettingsUpdate>,
) -> ApiResult<Json<SettingsDto>> {
    user.require_admin()?;
    let mut tx = st.pool.begin().await?;
    let version = sqlx::query_scalar!("SELECT version FROM settings WHERE id = 1 FOR UPDATE")
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| ApiError::Internal("settings row missing".into()))?;
    if body.version != version as i64 {
        return Err(ApiError::conflict(
            "stale-settings",
            "Settings changed meanwhile",
            "Someone else saved settings after you opened them. Reload and try again.",
        ));
    }

    let mut errs = Errors::new();
    // windows
    let current = db::current_windows(&st.pool).await?;
    if body.windows.len() > 3 {
        push(&mut errs, "windows".into(), "At most 3 windows.");
    }
    let mut merged: HashMap<Uuid, (NaiveDate, NaiveDate)> = current.iter().map(|w| (w.id, (w.start_date, w.end_date))).collect();
    let mut seen = std::collections::HashSet::new();
    for (i, w) in body.windows.iter().enumerate() {
        if !merged.contains_key(&w.id) {
            push(&mut errs, format!("windows[{i}].id"), "Unknown window for this school year.");
            continue;
        }
        if !seen.insert(w.id) {
            push(&mut errs, format!("windows[{i}].id"), "This window appears twice.");
        }
        let n = w.name.trim().chars().count();
        if n == 0 || n > 40 {
            push(&mut errs, format!("windows[{i}].name"), "Name must be 1 to 40 characters.");
        }
        if w.end_date < w.start_date {
            push(&mut errs, format!("windows[{i}].end_date"), "End date must be on or after the start date.");
        }
        merged.insert(w.id, (w.start_date, w.end_date));
    }
    // overlap and season order among the resulting windows
    let mut ordered: Vec<(Season, Uuid, NaiveDate, NaiveDate)> = current
        .iter()
        .filter_map(|w| merged.get(&w.id).map(|d| (w.season, w.id, d.0, d.1)))
        .collect();
    ordered.sort_by_key(|x| x.0);
    for pair in ordered.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        if b.2 <= a.3 {
            let idx = body.windows.iter().position(|w| w.id == b.1).or_else(|| body.windows.iter().position(|w| w.id == a.1));
            let key = idx.map(|i| format!("windows[{i}].start_date")).unwrap_or_else(|| "windows".into());
            push(&mut errs, key, "Windows must not overlap and must run fall, winter, spring in order.");
        }
    }
    let cuts = validate_cuts(&body.tier_cuts, &mut errs);
    let r = &body.decision_rule;
    if !(3..=6).contains(&r.consecutive_points) {
        push(&mut errs, "decision_rule.consecutive_points".into(), "Must be 3 to 6.");
    }
    if !(4..=12).contains(&r.min_probes_for_trend) {
        push(&mut errs, "decision_rule.min_probes_for_trend".into(), "Must be 4 to 12.");
    }
    if !r.slope_tolerance.is_finite() || !(0.0..=5.0).contains(&r.slope_tolerance) {
        push(&mut errs, "decision_rule.slope_tolerance".into(), "Must be 0 to 5 CS per week.");
    }
    if !errs.is_empty() {
        return Err(ApiError::validation_map(errs));
    }

    if !body.windows.is_empty() {
        let ids: Vec<Uuid> = body.windows.iter().map(|w| w.id).collect();
        let names: Vec<String> = body.windows.iter().map(|w| w.name.trim().to_string()).collect();
        let starts: Vec<NaiveDate> = body.windows.iter().map(|w| w.start_date).collect();
        let ends: Vec<NaiveDate> = body.windows.iter().map(|w| w.end_date).collect();
        sqlx::query!(
            r#"UPDATE windows w SET name = u.name, start_date = u.start_date, end_date = u.end_date
               FROM UNNEST($1::uuid[], $2::text[], $3::date[], $4::date[]) AS u(id, name, start_date, end_date)
               WHERE w.id = u.id"#,
            &ids,
            &names,
            &starts,
            &ends
        )
        .execute(&mut *tx)
        .await?;
    }
    if !cuts.is_empty() {
        let grades: Vec<i16> = cuts.iter().map(|c| c.0 .0).collect();
        let seasons: Vec<String> = cuts.iter().map(|c| c.0 .1.as_str().to_string()).collect();
        let on: Vec<i16> = cuts.iter().map(|c| c.1.on_track_min).collect();
        let wa: Vec<i16> = cuts.iter().map(|c| c.1.watch_min).collect();
        let su: Vec<i16> = cuts.iter().map(|c| c.1.support_min).collect();
        sqlx::query!(
            r#"INSERT INTO tier_cuts (grade, season, on_track_min, watch_min, support_min)
               SELECT * FROM UNNEST($1::int2[], $2::text[], $3::int2[], $4::int2[], $5::int2[])
               ON CONFLICT (grade, season) DO UPDATE
               SET on_track_min = EXCLUDED.on_track_min, watch_min = EXCLUDED.watch_min, support_min = EXCLUDED.support_min"#,
            &grades,
            &seasons,
            &on,
            &wa,
            &su
        )
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query!(
        r#"UPDATE settings SET version = version + 1, consecutive_points = $1, min_probes_for_trend = $2,
               slope_tolerance = $3, updated_at = now(), updated_by = $4 WHERE id = 1"#,
        r.consecutive_points as i16,
        r.min_probes_for_trend as i16,
        r.slope_tolerance,
        user.id
    )
    .execute(&mut *tx)
    .await?;
    if let Err(e) = tx.commit().await {
        if is_constraint(&e, "23P01", None) || is_constraint(&e, "23505", None) {
            return Err(ApiError::validation("windows", "Windows must not overlap."));
        }
        return Err(e.into());
    }
    Ok(Json(load_settings(&st, &user).await?))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct TierCutPreviewRequest {
    pub tier_cuts: Vec<TierCutDto>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Move {
    pub from: Tier,
    pub to: Tier,
    pub count: i64,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct TierCutPreview {
    pub total: i64,
    pub moved: i64,
    pub up: i64,
    pub down: i64,
    pub matrix: Vec<Move>,
}

#[utoipa::path(post, path = "/api/v1/settings/tier-cuts/preview", operation_id = "previewTierCuts",
    request_body = TierCutPreviewRequest,
    responses((status = 200, body = TierCutPreview), (status = 422, body = Problem), (status = "4XX", body = Problem)))]
pub async fn preview(
    State(st): State<AppState>,
    user: CurrentUser,
    ApiJson(body): ApiJson<TierCutPreviewRequest>,
) -> ApiResult<Json<TierCutPreview>> {
    user.require_admin()?;
    let mut errs = Errors::new();
    let proposed_rows = validate_cuts(&body.tier_cuts, &mut errs);
    if !errs.is_empty() {
        return Err(ApiError::validation_map(errs));
    }
    let saved: CutMap = db::load_cuts(&st.pool).await?;
    let mut proposed = saved.clone();
    for (k, c) in proposed_rows {
        proposed.insert(k, c);
    }
    let window_ids: Vec<Uuid> = db::current_windows(&st.pool).await?.into_iter().map(|w| w.id).collect();
    let ranks = db::norm_ranks(&st.pool, &window_ids, None).await?;
    let mut counts: BTreeMap<(Tier, Tier), i64> = BTreeMap::new();
    let (mut up, mut down) = (0i64, 0i64);
    for r in &ranks {
        let from = norms::tier(r.percentile, &db::cuts_for(&saved, r.grade, r.season));
        let to = norms::tier(r.percentile, &db::cuts_for(&proposed, r.grade, r.season));
        if from != to {
            *counts.entry((from, to)).or_default() += 1;
            if to.rank() < from.rank() {
                up += 1;
            } else {
                down += 1;
            }
        }
    }
    let matrix: Vec<Move> = counts.into_iter().map(|((from, to), count)| Move { from, to, count }).collect();
    Ok(Json(TierCutPreview { total: ranks.len() as i64, moved: up + down, up, down, matrix }))
}
