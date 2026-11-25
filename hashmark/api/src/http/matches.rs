//! Matches (UI sessions): library, create, header, patch, delete, sim frames, practice score.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;

use super::auth::CurrentUser;
use super::params::{check, int, text};
use super::{path_id, ApiJson, AppState, Params};
use crate::domain::sim::{self, EventKind, Variant};
use crate::domain::{scoring, windowing};
use crate::error::{AppError, AppResult};
use crate::model::{
    ExtraInstance, Limits, Match, MatchCreate, MatchKind, MatchList, MatchPatch, PracticeScore, SimFrames, SimVariant, TrueEventDto,
};
use crate::store::{code_windows, instances, matches};

pub async fn load(st: &AppState, raw: &str) -> AppResult<matches::MatchRow> {
    let id = path_id(raw, "Session")?;
    matches::get(&st.pool, id).await?.ok_or_else(|| AppError::NotFound(format!("Session {id} does not exist.")))
}

pub async fn list(State(st): State<AppState>, _me: CurrentUser, Params(p): Params) -> AppResult<Json<MatchList>> {
    let q = p.get("q").map(|s| s.trim()).filter(|s| !s.is_empty());
    if q.is_some_and(|q| q.chars().count() > 100) {
        return Err(AppError::field("q", "At most 100 characters."));
    }
    let kind = match p.get("kind").map(String::as_str) {
        None | Some("") => None,
        Some(k @ ("video" | "sim")) => Some(k),
        Some(_) => return Err(AppError::field("kind", "Use video or sim.")),
    };
    let rows = matches::list(&st.pool, q, kind).await?;
    Ok(Json(MatchList { items: rows.iter().map(matches::MatchRow::to_dto).collect(), limits: Limits { max_upload_bytes: st.cfg.max_upload_bytes } }))
}

async fn check_window(st: &AppState, id: Option<i64>, errs: &mut Vec<(String, String)>) -> AppResult<()> {
    if let Some(w) = id {
        if w < 1 || !code_windows::is_live(&st.pool, w).await? {
            errs.push(("code_window_id".into(), format!("Code window {w} does not exist.")));
        }
    }
    Ok(())
}

pub async fn create(State(st): State<AppState>, me: CurrentUser, ApiJson(b): ApiJson<MatchCreate>) -> AppResult<Response> {
    let mut errs = Vec::new();
    text(&mut errs, "name", &b.name, 1, 120);
    text(&mut errs, "opponent", &b.opponent, 0, 120);
    check_window(&st, b.code_window_id, &mut errs).await?;
    let (variant, seed, duration) = match b.kind {
        MatchKind::Video => (None, None, None),
        MatchKind::Sim => {
            let v = match b.sim_variant.unwrap_or(SimVariant::Match) {
                SimVariant::Match => Variant::Match,
                SimVariant::Drill => Variant::Drill,
            };
            match b.seed.and_then(|s| u32::try_from(s).ok()) {
                Some(s) => (Some(v), Some(s), Some(sim::duration_ms(s, v))),
                None => {
                    errs.push(("seed".into(), "A simulated session needs a seed from 0 to 4294967295.".into()));
                    (None, None, None)
                }
            }
        }
    };
    check(errs)?;
    let kind = if b.kind == MatchKind::Sim { "sim" } else { "video" };
    let id = matches::insert(
        &st.pool,
        &matches::NewMatch {
            name: b.name.trim(),
            opponent: b.opponent.trim(),
            played_on: b.played_on,
            kind,
            sim_variant: variant.map(|v| if v == Variant::Match { "match" } else { "drill" }),
            seed: seed.map(i64::from),
            code_window_id: b.code_window_id,
            duration_ms: duration,
            created_by: Some(me.user.id),
        },
    )
    .await?;
    let m = matches::get(&st.pool, id).await?.ok_or_else(|| AppError::internal("created match vanished"))?;
    Ok((StatusCode::CREATED, Json(m.to_dto())).into_response())
}

pub async fn get(State(st): State<AppState>, _me: CurrentUser, Path(raw): Path<String>) -> AppResult<Json<Match>> {
    Ok(Json(load(&st, &raw).await?.to_dto()))
}

pub async fn patch(State(st): State<AppState>, _me: CurrentUser, Path(raw): Path<String>, ApiJson(b): ApiJson<MatchPatch>) -> AppResult<Json<Match>> {
    let m = load(&st, &raw).await?;
    let mut errs = Vec::new();
    if b.name.is_none() && b.opponent.is_none() && b.played_on.is_none() && b.code_window_id.is_none() && b.duration_ms.is_none() {
        errs.push(("body".into(), "Send at least one field.".into()));
    }
    if let Some(n) = &b.name {
        text(&mut errs, "name", n, 1, 120);
    }
    if let Some(o) = &b.opponent {
        text(&mut errs, "opponent", o, 0, 120);
    }
    check_window(&st, b.code_window_id, &mut errs).await?;
    if let Some(d) = b.duration_ms {
        if m.is_sim() {
            errs.push(("duration_ms".into(), "A simulated session's duration comes from its seed.".into()));
        } else if d < 1 {
            errs.push(("duration_ms".into(), "Must be at least 1 ms.".into()));
        }
    }
    check(errs)?;
    let mut tx = st.pool.begin().await?;
    let locked = matches::lock(&mut tx, m.id).await?.ok_or_else(|| AppError::NotFound(format!("Session {} does not exist.", m.id)))?;
    if let Some(d) = b.duration_ms {
        if locked.duration_ms.is_none_or(|old| d < old) {
            let rows = instances::rows(&mut *tx, m.id, None, None, None).await?;
            let facts: Vec<_> = rows.iter().map(|r| (r.id, r.start_ms, r.end_ms, r.exclusive_group.is_some())).collect();
            let (updates, deletes) = windowing::clamp_to_duration(&facts, d);
            instances::apply_clamp(&mut tx, &updates, &deletes).await?;
        }
    }
    matches::update(
        &mut *tx,
        m.id,
        &matches::MatchUpdate {
            name: b.name.as_deref().map(str::trim),
            opponent: b.opponent.as_deref().map(str::trim),
            played_on: b.played_on,
            code_window_id: b.code_window_id,
            duration_ms: b.duration_ms,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Json(load(&st, &raw).await?.to_dto()))
}

pub async fn delete(State(st): State<AppState>, _me: CurrentUser, Path(raw): Path<String>) -> AppResult<StatusCode> {
    let id = path_id(&raw, "Session")?;
    let file = matches::delete(&st.pool, id).await?.ok_or_else(|| AppError::NotFound(format!("Session {id} does not exist.")))?;
    if let Some(f) = file {
        super::video::remove_media(&st, &f).await;
    }
    Ok(StatusCode::NO_CONTENT)
}

fn sim_of(m: &matches::MatchRow) -> AppResult<(u32, Variant)> {
    m.sim().ok_or_else(|| AppError::conflict("not-simulated", "Not a simulated session", "This session uses video footage."))
}

pub async fn sim_frames(State(st): State<AppState>, _me: CurrentUser, Path(raw): Path<String>, Params(p): Params) -> AppResult<Json<SimFrames>> {
    let m = load(&st, &raw).await?;
    let (seed, variant) = sim_of(&m)?;
    let from = int(&p, "from_ms", 0, i64::MAX)?.ok_or_else(|| AppError::field("from_ms", "Required."))?;
    let span = int(&p, "span_ms", 100, sim::MAX_SPAN_MS)?.unwrap_or(30_000);
    let duration = sim::duration_ms(seed, variant);
    if from >= duration {
        return Err(AppError::field("from_ms", format!("Must be before the end of the session ({duration} ms).")));
    }
    let script = sim::generate(seed, variant);
    let f = sim::frames(&script, from, span);
    Ok(Json(SimFrames {
        t0_ms: f.t0_ms,
        hz: sim::HZ,
        frame_count: f.frame_count,
        entity_count: sim::ENTITIES,
        positions_cm: f.positions_cm,
        possession: f.possession,
    }))
}

pub async fn practice_score(State(st): State<AppState>, _me: CurrentUser, Path(raw): Path<String>, Params(p): Params) -> AppResult<Json<PracticeScore>> {
    let m = load(&st, &raw).await?;
    let (seed, variant) = sim_of(&m)?;
    // The contract has no 422 here: out-of-range values are clamped, unparsable ones use the default.
    let tolerance = p.get("tolerance_ms").and_then(|v| v.parse::<i64>().ok()).map_or(1500, |t| t.clamp(100, 10_000));
    let coded_rows = instances::scored(&st.pool, m.id).await?;
    let mut kinds: Vec<EventKind> = match m.code_window_id {
        Some(w) => instances::window_sim_events(&st.pool, w).await?.iter().filter_map(|s| EventKind::parse(s)).collect(),
        None => Vec::new(),
    };
    for r in &coded_rows {
        if let Some(k) = EventKind::parse(&r.sim_event) {
            if !kinds.contains(&k) {
                kinds.push(k);
            }
        }
    }
    let script = sim::generate(seed, variant);
    let events = scoring::scorable(&script.events, &kinds);
    let coded: Vec<scoring::Coded> = coded_rows
        .iter()
        .filter_map(|r| Some(scoring::Coded { instance_id: r.id, kind: EventKind::parse(&r.sim_event)?, t_ms: r.t_ms }))
        .collect();
    let s = scoring::score(&events, &coded, tolerance);
    Ok(Json(PracticeScore {
        tolerance_ms: tolerance,
        event_count: s.event_count,
        instance_count: s.instance_count,
        matched_count: s.matched_count,
        precision: s.precision,
        recall: s.recall,
        mean_offset_ms: s.mean_offset_ms,
        missed: s
            .missed
            .iter()
            .map(|&i| {
                let e = &events[i];
                TrueEventDto { id: e.id, event: e.kind.as_str(), t_ms: e.t_ms, side: e.side_str() }
            })
            .collect(),
        extra: s
            .extra
            .iter()
            .filter_map(|&i| coded_rows.iter().find(|r| r.id == coded[i].instance_id))
            .map(|r| ExtraInstance { instance_id: r.id, button_id: r.button_id, code_name: r.code_name.clone(), t_ms: r.t_ms })
            .collect(),
    }))
}
