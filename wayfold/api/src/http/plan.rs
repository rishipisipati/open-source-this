//! Saved plan, live evaluation, Fold and ranking: loads rows via `store`, runs `domain`, renders DTOs.

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::Json;
use chrono::{Datelike, NaiveDate};
use sqlx::PgConnection;
use std::collections::{HashMap, HashSet};

use super::places::{brief, domain_place, parse_filter, place_dto};
use super::trips::owned;
use super::{AppState, MultiParams};
use crate::domain::evaluate::{self as ev, StopIn};
use crate::domain::score::{party_has_interests, rank_place, sort_ranked, RankSort};
use crate::domain::solve::{self, SolveError};
use crate::domain::travel::LegMatrix;
use crate::domain::{self, Mode, Pace};
use crate::error::{AppError, AppResult, FieldErrors};
use crate::http::auth::CurrentUser;
use crate::model::{
    Breakdown, Conflict, DayEval, EvaluateRequest, Evaluation, Layout, LayoutDay, Leg, MemberMatch, Plan, PlaceBrief, RankResult,
    RankedPlace, Relaxed, Satisfaction, SavePlanRequest, ScoreTerm, SolveRequest, SolveResult, SolveStats, StopEval, StopInput,
    Totals,
};
use crate::store::places::{self as pdb, Filter, PlaceRow};
use crate::store::trips::{self as tdb, TripRow};

pub const MAX_STOPS_PER_DAY: usize = 12;

/// A trip as the rules see it, plus what rendering needs.
pub struct Ctx {
    pub row: TripRow,
    pub trip: domain::Trip,
    pub stay: Option<PlaceBrief>,
}

pub async fn load_ctx(conn: &mut PgConnection, row: TripRow) -> AppResult<Ctx> {
    let members = tdb::members(&mut *conn, &[row.id]).await?;
    let ids: Vec<i64> = members.iter().map(|m| m.id).collect();
    let ints = tdb::interests(&mut *conn, &ids).await?;
    let members = members
        .iter()
        .map(|m| {
            let mut dm = domain::Member::new(m.id, &m.name, i32::from(m.earliest_start_min), m.max_walk_m);
            for i in ints.iter().filter(|i| i.member_id == m.id) {
                dm = dm.with(&i.tag, i.weight.clamp(0, 3) as u8);
            }
            dm
        })
        .collect();
    let (stay, stay_brief) = match row.stay_place_id {
        Some(sid) => {
            let rows = pdb::by_ids(&mut *conn, &[sid]).await?;
            let hours = pdb::hours(&mut *conn, &[sid]).await?;
            match rows.first() {
                Some(r) => (Some(domain_place(r, hours.get(&sid))), Some(brief(r))),
                None => (None, None),
            }
        }
        None => (None, None),
    };
    let trip = domain::Trip {
        start_weekday: row.start_date.weekday().num_days_from_monday() as usize,
        days: usize::try_from(row.days).unwrap_or(1),
        daily_budget_cents: i64::from(row.daily_budget_cents),
        pace: Pace::parse(&row.pace).unwrap_or(Pace::Balanced),
        mode: Mode::parse(&row.mode).unwrap_or(Mode::Walk),
        stay,
        members,
    };
    Ok(Ctx { row, trip, stay: stay_brief })
}

/// A checked layout: distinct points (domain + rows) and per-day stops indexing them.
pub struct Prepared {
    pub rows: Vec<PlaceRow>,
    pub points: Vec<domain::Place>,
    pub stops: Vec<Vec<StopIn>>,
}

/// Validate a draft layout against the trip and the catalog (422 with field paths).
pub async fn prepare(conn: &mut PgConnection, ctx: &Ctx, layout: &Layout) -> AppResult<Prepared> {
    let mut e = FieldErrors::new();
    if layout.days.len() != ctx.trip.days {
        e.add("layout.days", format!("The trip has {} days; send exactly {} day entries.", ctx.trip.days, ctx.trip.days));
    }
    let mut seen = HashSet::new();
    for (d, day) in layout.days.iter().enumerate() {
        if day.stops.len() > MAX_STOPS_PER_DAY {
            e.add(format!("layout.days[{d}].stops"), format!("At most {MAX_STOPS_PER_DAY} stops per day."));
        }
        for (i, s) in day.stops.iter().enumerate() {
            if !seen.insert(s.place_id) {
                e.add(format!("layout.days[{d}].stops[{i}].place_id"), "A place can appear only once in a plan.");
            }
            if s.pinned_start_min.is_some_and(|p| !(0..=1439).contains(&p)) {
                e.add(format!("layout.days[{d}].stops[{i}].pinned_start_min"), "Must be a time from 00:00 to 23:59.");
            }
        }
    }
    e.check()?;
    let ids: Vec<i64> = seen.into_iter().collect();
    let rows = pdb::by_ids(&mut *conn, &ids).await?;
    let hours = pdb::hours(&mut *conn, &ids).await?;
    let pos: HashMap<i64, usize> = rows.iter().enumerate().map(|(i, r)| (r.id, i)).collect();
    let mut e = FieldErrors::new();
    let mut stops = Vec::with_capacity(layout.days.len());
    for (d, day) in layout.days.iter().enumerate() {
        let mut v = Vec::with_capacity(day.stops.len());
        for (i, s) in day.stops.iter().enumerate() {
            match pos.get(&s.place_id) {
                None => e.add(format!("layout.days[{d}].stops[{i}].place_id"), format!("Place {} does not exist.", s.place_id)),
                Some(&idx) if rows[idx].kind == "stay" => {
                    e.add(format!("layout.days[{d}].stops[{i}].place_id"), "Stays cannot be stops; set the stay on Party.")
                }
                Some(&idx) => v.push(StopIn { idx, pinned: s.pinned_start_min.map(|p| p as i32) }),
            }
        }
        stops.push(v);
    }
    e.check()?;
    let points = rows.iter().map(|r| domain_place(r, hours.get(&r.id))).collect();
    Ok(Prepared { rows, points, stops })
}

fn day_date(start: NaiveDate, d: usize) -> NaiveDate {
    start + chrono::Days::new(d as u64)
}

/// Evaluate a prepared layout and render it.
pub fn evaluation(ctx: &Ctx, p: &Prepared) -> (Evaluation, i32) {
    let legs = LegMatrix::new(&p.points, ctx.trip.stay.as_ref(), ctx.trip.mode);
    let e = ev::evaluate(&ctx.trip, &p.points, &legs, &p.stops);
    let count = ev::conflict_count(&e);
    let id_of = |o: Option<usize>| o.map(|i| p.points[i].id);
    let days = e
        .days
        .iter()
        .zip(&p.stops)
        .enumerate()
        .map(|(d, (t, stops))| DayEval {
            day_index: d as i64,
            date: day_date(ctx.row.start_date, d),
            depart_min: i64::from(t.depart.min(ev::DAY_MIN_MAX)),
            return_min: i64::from(t.ret),
            spend_cents: t.spend,
            walk_m: i64::from(t.walk_m),
            travel_min: i64::from(t.travel_min),
            stops: stops
                .iter()
                .zip(&t.stops)
                .map(|(s, st)| StopEval {
                    place: brief(&p.rows[s.idx]),
                    arrive_min: i64::from(st.arrive),
                    start_min: i64::from(st.start),
                    leave_min: i64::from(st.leave),
                    wait_min: i64::from(st.wait.max(0)),
                    pinned_start_min: s.pinned.map(i64::from),
                })
                .collect(),
            legs: t
                .legs
                .iter()
                .map(|l| Leg {
                    from_place_id: id_of(l.from),
                    to_place_id: id_of(l.to),
                    mode: l.leg.mode().as_str(),
                    minutes: i64::from(l.leg.minutes),
                    distance_m: i64::from(l.leg.distance_m),
                    walk_m: i64::from(l.leg.walk_m),
                })
                .collect(),
        })
        .collect();
    let conflicts = e
        .conflicts
        .iter()
        .map(|c| Conflict {
            code: c.code.as_str(),
            severity: c.severity().as_str(),
            day_index: c.day_index.map(|d| d as i64),
            place_id: c.place_id,
            member_id: c.member_id,
            title: c.title.clone(),
            message: c.message.clone(),
        })
        .collect();
    let out = Evaluation {
        days,
        conflicts,
        satisfaction: e.satisfaction.iter().map(|(id, s)| Satisfaction { member_id: *id, score: *s }).collect(),
        least_happy_member_id: e.least_happy_member_id,
        stay: ctx.stay.clone(),
        totals: Totals {
            stops: e.totals.stops as i64,
            spend_cents: e.totals.spend_cents,
            distance_m: e.totals.distance_m,
            walk_m: e.totals.walk_m,
            travel_min: e.totals.travel_min,
            errors: e.totals.errors as i64,
            warnings: e.totals.warnings as i64,
            infos: e.totals.infos as i64,
        },
    };
    (out, count)
}

/// The saved layout (one entry per trip day).
pub async fn saved_layout(conn: &mut PgConnection, row: &TripRow) -> AppResult<Layout> {
    let mut days: Vec<LayoutDay> = (0..row.days.max(1)).map(|_| LayoutDay { stops: vec![] }).collect();
    for s in tdb::stops(&mut *conn, row.id).await? {
        if let Some(d) = days.get_mut(s.day_index as usize) {
            d.stops.push(StopInput { place_id: s.place_id, pinned_start_min: s.pinned_start_min.map(i64::from) });
        }
    }
    Ok(Layout { days })
}

/// Recompute `trips.conflict_count` from the saved plan (only once a plan was saved).
pub async fn refresh_conflict_count(conn: &mut PgConnection, owner: i64, trip_id: i64) -> AppResult<()> {
    let Some(row) = tdb::get(&mut *conn, owner, trip_id).await? else {
        return Ok(());
    };
    if row.plan_saved_at.is_none() {
        return Ok(());
    }
    let layout = saved_layout(conn, &row).await?;
    let ctx = load_ctx(conn, row).await?;
    let prepared = prepare(conn, &ctx, &layout).await?;
    let (_, n) = evaluation(&ctx, &prepared);
    tdb::set_conflict_count(&mut *conn, trip_id, n).await
}

async fn plan_response(conn: &mut PgConnection, row: TripRow) -> AppResult<Plan> {
    let layout = saved_layout(conn, &row).await?;
    let (version, saved_at) = (i64::from(row.plan_version), row.plan_saved_at);
    let ctx = load_ctx(conn, row).await?;
    let prepared = prepare(conn, &ctx, &layout).await?;
    let (evaluation, _) = evaluation(&ctx, &prepared);
    Ok(Plan { version, saved_at, layout, evaluation })
}

pub async fn get_plan(State(st): State<AppState>, me: CurrentUser, Path(raw): Path<String>) -> AppResult<Json<Plan>> {
    let mut conn = st.pool.acquire().await?;
    let row = owned(&mut conn, me.user.id, &raw).await?;
    Ok(Json(plan_response(&mut conn, row).await?))
}

/// PUT /plan: validate, then one transaction: optimistic version bump, replace stops (UNNEST),
/// store the conflict count.
pub async fn save_plan(
    State(st): State<AppState>,
    me: CurrentUser,
    Path(raw): Path<String>,
    super::ApiJson(body): super::ApiJson<SavePlanRequest>,
) -> AppResult<Json<Plan>> {
    if body.version < 1 {
        return Err(AppError::field("version", "Must be at least 1."));
    }
    let mut tx = st.pool.begin().await?;
    let row = owned(&mut tx, me.user.id, &raw).await?;
    let ctx = load_ctx(&mut tx, row.clone()).await?;
    let prepared = prepare(&mut tx, &ctx, &body.layout).await?;
    let expected = i32::try_from(body.version).unwrap_or(i32::MAX);
    if tdb::bump_plan_version(&mut *tx, row.id, expected).await?.is_none() {
        return Err(AppError::conflict(
            "stale-plan",
            "Plan changed elsewhere",
            format!("Saved version is {}; this edit was based on version {}.", row.plan_version, body.version),
        ));
    }
    let (mut day, mut pos, mut place, mut pinned) = (vec![], vec![], vec![], vec![]);
    for (d, stops) in body.layout.days.iter().enumerate() {
        for (i, s) in stops.stops.iter().enumerate() {
            day.push(d as i16);
            pos.push(i as i16);
            place.push(s.place_id);
            pinned.push(s.pinned_start_min.map(|p| p as i16));
        }
    }
    tdb::replace_stops(&mut tx, row.id, &day, &pos, &place, &pinned).await?;
    let (_, n) = evaluation(&ctx, &prepared);
    tdb::set_conflict_count(&mut *tx, row.id, n).await?;
    let row = tdb::get(&mut *tx, me.user.id, row.id).await?.ok_or_else(|| AppError::internal("trip vanished"))?;
    let plan = plan_response(&mut tx, row).await?;
    tx.commit().await?;
    Ok(Json(plan))
}

pub async fn evaluate(
    State(st): State<AppState>,
    me: CurrentUser,
    Path(raw): Path<String>,
    super::ApiJson(body): super::ApiJson<EvaluateRequest>,
) -> AppResult<Json<Evaluation>> {
    let mut conn = st.pool.acquire().await?;
    let row = owned(&mut conn, me.user.id, &raw).await?;
    let ctx = load_ctx(&mut conn, row).await?;
    let prepared = prepare(&mut conn, &ctx, &body.layout).await?;
    Ok(Json(evaluation(&ctx, &prepared).0))
}

/// The whole catalog as domain places (+ rows), id order.
pub async fn catalog(conn: &mut PgConnection, f: &Filter) -> AppResult<(Vec<PlaceRow>, HashMap<i64, pdb::Week>)> {
    let (rows, _) = pdb::list(&mut *conn, f, "name", 100_000, 0).await?;
    let ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
    let hours = pdb::hours(&mut *conn, &ids).await?;
    Ok((rows, hours))
}

pub async fn solve(State(st): State<AppState>, me: CurrentUser, Path(raw): Path<String>, body: Bytes) -> AppResult<Json<SolveResult>> {
    let req: SolveRequest = if body.iter().all(u8::is_ascii_whitespace) {
        SolveRequest::default()
    } else {
        serde_json::from_slice(&body).map_err(|e| AppError::field("body", e.to_string()))?
    };
    let seed = req.seed.unwrap_or(0);
    if !(0..=1_000_000).contains(&seed) {
        return Err(AppError::field("seed", "Must be from 0 to 1000000."));
    }
    let mut conn = st.pool.acquire().await?;
    let row = owned(&mut conn, me.user.id, &raw).await?;
    let ctx = load_ctx(&mut conn, row).await?;
    let (rows, hours) = catalog(&mut conn, &Filter::default()).await?;
    drop(conn);
    let places: Vec<domain::Place> = rows.iter().map(|r| domain_place(r, hours.get(&r.id))).collect();
    let permit = st.solver.clone().acquire_owned().await.map_err(AppError::internal)?;
    let trip = ctx.trip.clone();
    let out = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        solve::solve(&trip, &places, seed as u64)
    })
    .await
    .map_err(AppError::internal)?;
    let out = out.map_err(|e| {
        let detail = match e {
            SolveError::NoCandidates => "No place is open on these days. Add places or change the dates on Party.",
            SolveError::Unsolvable => "No open places fit these days. Raise the budget or the pace on Party.",
        };
        AppError::Unprocessable { slug: "infeasible", title: "No feasible plan", detail: detail.into() }
    })?;
    let layout = Layout {
        days: out
            .layout
            .iter()
            .map(|d| LayoutDay { stops: d.iter().map(|&place_id| StopInput { place_id, pinned_start_min: None }).collect() })
            .collect(),
    };
    // Evaluate the proposal with the same code path as /evaluate (rows already loaded).
    let pos: HashMap<i64, usize> = rows.iter().enumerate().map(|(i, r)| (r.id, i)).collect();
    let used: Vec<usize> = out.layout.iter().flatten().filter_map(|id| pos.get(id).copied()).collect();
    let prepared = Prepared {
        rows: used.iter().map(|&i| rows[i].clone()).collect(),
        points: used.iter().map(|&i| domain_place(&rows[i], hours.get(&rows[i].id))).collect(),
        stops: {
            let mut k = 0;
            out.layout
                .iter()
                .map(|d| {
                    d.iter()
                        .map(|_| {
                            k += 1;
                            StopIn { idx: k - 1, pinned: None }
                        })
                        .collect()
                })
                .collect()
        },
    };
    let (evaluation, _) = evaluation(&ctx, &prepared);
    Ok(Json(SolveResult {
        layout,
        evaluation,
        relaxed: out.relaxed.iter().map(|r| Relaxed { code: r.code, title: r.title }).collect(),
        stats: SolveStats { candidates: out.candidates as i64, iterations: out.iterations as i64 },
    }))
}

pub async fn rank(State(st): State<AppState>, me: CurrentUser, Path(raw): Path<String>, p: MultiParams) -> AppResult<Json<RankResult>> {
    let mut errs = FieldErrors::new();
    let (mut f, limit) = parse_filter(&p, &mut errs);
    let sort = match p.one("sort").unwrap_or("match") {
        "match" => RankSort::Match,
        "distance" => RankSort::Distance,
        "rating" => RankSort::Rating,
        _ => {
            errs.add("sort", "Use match, distance or rating.");
            RankSort::Match
        }
    };
    errs.check()?;
    let non_stay = ["sight", "food", "activity", "night"];
    f.kinds = if f.kinds.is_empty() {
        non_stay.iter().map(|s| s.to_string()).collect()
    } else {
        f.kinds.into_iter().filter(|k| non_stay.contains(&k.as_str())).collect()
    };
    let mut conn = st.pool.acquire().await?;
    let row = owned(&mut conn, me.user.id, &raw).await?;
    let ctx = load_ctx(&mut conn, row).await?;
    let rows = if f.kinds.is_empty() { vec![] } else { pdb::list(&mut conn, &f, "name", 100_000, 0).await?.0 };
    let has = party_has_interests(&ctx.trip.members);
    let dplaces: Vec<domain::Place> = rows.iter().map(|r| domain_place(r, None)).collect();
    let mut ranked: Vec<_> = dplaces.iter().map(|dp| (dp, rank_place(&ctx.trip, dp, has))).collect();
    sort_ranked(&mut ranked, sort);
    let total = ranked.len() as i64;
    ranked.truncate(usize::try_from(limit).unwrap_or(200));
    let ids: Vec<i64> = ranked.iter().map(|(dp, _)| dp.id).collect();
    let hours = pdb::hours(&mut *conn, &ids).await?;
    let by_id: HashMap<i64, &PlaceRow> = rows.iter().map(|r| (r.id, r)).collect();
    let items = ranked
        .into_iter()
        .filter_map(|(dp, r)| {
            by_id.get(&dp.id).map(|row| RankedPlace {
                place: place_dto(row, hours.get(&dp.id)),
                score: r.score,
                distance_m: r.distance_m,
                breakdown: Breakdown {
                    terms: r.terms.iter().map(|t| ScoreTerm { key: t.key, value: t.value, weight: t.weight, points: t.points }).collect(),
                    members: r
                        .members
                        .iter()
                        .map(|m| MemberMatch { member_id: m.member_id, weight: i64::from(m.weight), value: m.value })
                        .collect(),
                },
            })
        })
        .collect();
    Ok(Json(RankResult { items, total, party_has_interests: has }))
}
