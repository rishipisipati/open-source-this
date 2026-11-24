//! Endpoint handlers (all under `/api`, session required). Thin: parse + validate, call store
//! and domain, render.

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use chrono::{Duration, NaiveDate};
use std::cmp::Reverse;

use super::auth::CurrentUser;
use super::{path_id, ApiJson, AppState, Params};
use crate::domain::evaluate::{shift_severity, shift_used, OtherLoad};
use crate::domain::projection::{fill_pct, hourly_history, severity};
use crate::domain::HORIZON_HOURS;
use crate::error::{AppError, AppResult, FieldErrors};
use crate::model::*;
use crate::store::inventory::{readings_since, DeliveryScope, Snapshot};
use crate::store::loads::{self as loads_store, attach_runouts, Cursor};
use crate::store::{self, buying, reference};

type P = Problem;

// ------------------------------------------------------------------ param helpers

fn int_param(p: &Params, key: &str, min: i64, max: i64, fe: &mut FieldErrors) -> Option<i64> {
    let raw = p.0.get(key)?;
    match raw.parse::<i64>() {
        Ok(v) if (min..=max).contains(&v) => Some(v),
        _ => {
            fe.add(key, format!("Must be an integer from {min} to {max}."));
            None
        }
    }
}

fn required_int(p: &Params, key: &str, min: i64, max: i64, fe: &mut FieldErrors) -> Option<i64> {
    if !p.0.contains_key(key) {
        fe.add(key, "Required.");
        return None;
    }
    int_param(p, key, min, max, fe)
}

fn bool_param(p: &Params, key: &str, fe: &mut FieldErrors) -> bool {
    match p.0.get(key).map(String::as_str) {
        None | Some("false") | Some("0") => false,
        Some("true") | Some("1") => true,
        Some(_) => {
            fe.add(key, "Must be true or false.");
            false
        }
    }
}

// ------------------------------------------------------------------ sim

#[utoipa::path(get, path = "/api/sim/clock", tag = "sim",
    responses((status = 200, body = SimClock), (status = 401, body = P)))]
pub async fn sim_clock(State(st): State<AppState>) -> AppResult<Json<SimClock>> {
    let mut conn = st.pool.acquire().await?;
    let c = store::clock(&mut conn).await?;
    let s = store::settings(&mut conn).await?;
    Ok(Json(c.dto(&s)))
}

#[utoipa::path(post, path = "/api/sim/step", tag = "sim", request_body = SimStepRequest,
    responses((status = 200, body = SimClock), (status = 401, body = P), (status = 422, body = P)))]
pub async fn sim_step(State(st): State<AppState>, ApiJson(req): ApiJson<SimStepRequest>) -> AppResult<Json<SimClock>> {
    if !(1..=24).contains(&req.hours) {
        return Err(AppError::field("hours", "Step 1 to 24 hours."));
    }
    let hours = i32::try_from(req.hours).map_err(AppError::internal)?;
    let mut tx = st.pool.begin().await?;
    let c = store::sim::step(&mut tx, hours).await?;
    let s = store::settings(&mut tx).await?;
    tx.commit().await?;
    tracing::info!(hours, now = %c.now, "sim step");
    Ok(Json(c.dto(&s)))
}

#[utoipa::path(post, path = "/api/sim/reset", tag = "sim", request_body(content = SimResetRequest, description = "Optional"),
    responses((status = 200, body = SimClock), (status = 401, body = P)))]
pub async fn sim_reset(
    State(st): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    body: Bytes,
) -> AppResult<Json<SimClock>> {
    let req: SimResetRequest = if body.iter().all(u8::is_ascii_whitespace) {
        SimResetRequest::default()
    } else {
        serde_json::from_slice(&body).map_err(|e| AppError::field("body", e.to_string()))?
    };
    let seed = req.seed.unwrap_or(st.cfg.sim_seed);
    let mut tx = st.pool.begin().await?;
    let _lock = store::clock_for_update(&mut tx).await?;
    crate::seed::reset(&mut tx, seed, st.cfg.sim_start, Some(me.user.id)).await?;
    let c = store::clock(&mut tx).await?;
    let s = store::settings(&mut tx).await?;
    tx.commit().await?;
    tracing::info!(seed, "sim reset");
    Ok(Json(c.dto(&s)))
}

// ------------------------------------------------------------------ inventory

#[utoipa::path(get, path = "/api/inventory", tag = "inventory",
    responses((status = 200, body = InventoryResponse), (status = 401, body = P), (status = 422, body = P)))]
pub async fn inventory(State(st): State<AppState>, params: Params) -> AppResult<Json<InventoryResponse>> {
    let mut fe = FieldErrors::new();
    let product = match params.0.get("product") {
        None => None,
        Some(v) => {
            let p = ProductCode::parse(v);
            if p.is_none() {
                fe.add("product", "Use regular, premium or diesel.");
            }
            p
        }
    };
    let reorder_only = bool_param(&params, "reorder_only", &mut fe);
    let q = params.0.get("q").map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty());
    if q.as_ref().is_some_and(|q| q.chars().count() > 80) {
        fe.add("q", "Use at most 80 characters.");
    }
    let sort = params.0.get("sort").map_or("urgency", String::as_str).to_string();
    if !["urgency", "site", "product", "gallons", "fill"].contains(&sort.as_str()) {
        fe.add("sort", "Use urgency, site, product, gallons or fill.");
    }
    fe.check()?;

    let mut conn = st.pool.acquire().await?;
    let c = store::clock(&mut conn).await?;
    let s = store::settings(&mut conn).await?;
    let snap = Snapshot::load(&mut conn, &s, DeliveryScope::IN_FLIGHT).await?;
    let proj = snap.project_all(c.now);
    let hist = readings_since(&mut conn, c.now, 48, None).await?;
    let mut summary = InventorySummary { runout_lt_12h: 0, in_reorder_window: 0, healthy: 0 };
    let mut rows = Vec::new();
    for t in &snap.tanks {
        let p = proj.get(&t.tank_id);
        let sev = severity(p, t.params, &s);
        match sev {
            Severity::Red => summary.runout_lt_12h += 1,
            Severity::Amber => summary.in_reorder_window += 1,
            Severity::Green => summary.healthy += 1,
        }
        if product.is_some_and(|pc| pc != t.product.code) {
            continue;
        }
        if reorder_only && !p.is_some_and(|p| p.window.open_now || p.gallons_now < t.params.safety_gal) {
            continue;
        }
        if let Some(q) = &q {
            let hay = format!("{} {} {}", t.site.name, t.site.code, t.site.city).to_lowercase();
            if !hay.contains(q.as_str()) {
                continue;
            }
        }
        let gallons = p.map(|p| p.gallons_now);
        rows.push(InventoryRow {
            tank_id: t.tank_id,
            site: t.site.clone(),
            product: t.product.clone(),
            capacity_gal: t.params.capacity_gal,
            safety_gal: t.params.safety_gal,
            gallons,
            fill_pct: fill_pct(gallons.unwrap_or(0), t.params.capacity_gal),
            runout_at: p.and_then(|p| p.runout_at),
            minutes_to_runout: p.and_then(|p| p.minutes_to_runout()),
            severity: sev,
            reorder_window: p.map_or(ReorderWindow { opens_at: None, closes_at: None, open_now: false }, |p| p.window),
            sparkline: Sparkline {
                step_minutes: 60,
                history: hist.get(&t.tank_id).map_or_else(Vec::new, |h| hourly_history(h, c.now, 48)),
                forecast: p.map_or_else(Vec::new, |p| p.forecast.clone()),
            },
        });
    }
    match sort.as_str() {
        "site" => rows.sort_by(|a, b| a.site.name.cmp(&b.site.name).then(a.product.id.cmp(&b.product.id))),
        "product" => rows.sort_by(|a, b| a.product.id.cmp(&b.product.id).then(a.site.name.cmp(&b.site.name))),
        "gallons" => rows.sort_by_key(|r| (r.gallons.unwrap_or(-1), r.tank_id)),
        "fill" => rows.sort_by_key(|r| (r.fill_pct, r.tank_id)),
        _ => rows.sort_by(|a, b| {
            Reverse(a.severity)
                .cmp(&Reverse(b.severity))
                .then(a.minutes_to_runout.unwrap_or(i32::MAX).cmp(&b.minutes_to_runout.unwrap_or(i32::MAX)))
                .then(a.fill_pct.cmp(&b.fill_pct))
                .then(a.site.name.cmp(&b.site.name))
                .then(a.product.id.cmp(&b.product.id))
        }),
    }
    Ok(Json(InventoryResponse { as_of: c.now, summary, rows }))
}

#[utoipa::path(get, path = "/api/sites/{siteId}/inventory", tag = "inventory",
    params(("siteId" = i64, Path, description = "Site id")),
    responses((status = 200, body = SiteInventory), (status = 401, body = P), (status = 404, body = P)))]
pub async fn site_inventory(State(st): State<AppState>, Path(raw): Path<String>) -> AppResult<Json<SiteInventory>> {
    let site_id = path_id(&raw, "Site")?;
    let mut conn = st.pool.acquire().await?;
    let site = reference::site_geo(&mut conn, site_id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Site {site_id} does not exist.")))?;
    let c = store::clock(&mut conn).await?;
    let s = store::settings(&mut conn).await?;
    let snap = Snapshot::load(&mut conn, &s, DeliveryScope::IN_FLIGHT).await?;
    let hist = readings_since(&mut conn, c.now, 48, Some(site_id)).await?;
    let mut tanks = Vec::new();
    for t in snap.tanks.iter().filter(|t| t.site.id == site_id) {
        let p = snap.project(t.tank_id, c.now, None);
        let projection = p.as_ref().map_or_else(Vec::new, |p| {
            (1..=HORIZON_HOURS)
                .map(|h| {
                    let at = c.now + Duration::hours(h);
                    LevelPoint { at, gallons: p.curve.gallons_at(at) }
                })
                .collect()
        });
        tanks.push(TankDetail {
            tank_id: t.tank_id,
            product: t.product.clone(),
            capacity_gal: t.params.capacity_gal,
            safety_gal: t.params.safety_gal,
            target_drop_gal: t.params.target_drop_gal,
            gallons: p.as_ref().map(|p| p.gallons_now),
            runout_at: p.as_ref().and_then(|p| p.runout_at),
            severity: severity(p.as_ref(), t.params, &s),
            reorder_window: p
                .as_ref()
                .map_or(ReorderWindow { opens_at: None, closes_at: None, open_now: false }, |p| p.window),
            history: hist
                .get(&t.tank_id)
                .map_or_else(Vec::new, |h| h.iter().map(|(at, g)| LevelPoint { at: *at, gallons: *g }).collect()),
            projection,
            why: p.as_ref().map(|p| RunoutWhy {
                reading_gallons: p.reading_gal,
                reading_at: p.reading_at,
                avg_rate_gal_per_hour: p.avg_rate_gal_per_hour,
                safety_gal: t.params.safety_gal,
                minutes_to_safety: p.minutes_to_safety(),
                minutes_to_runout: p.minutes_to_runout(),
            }),
        });
    }
    tanks.sort_by_key(|t| t.product.id);
    Ok(Json(SiteInventory { site: site.site, as_of: c.now, tanks }))
}

// ------------------------------------------------------------------ buying

#[utoipa::path(get, path = "/api/best-buy", tag = "buying",
    responses((status = 200, body = BestBuyResponse), (status = 401, body = P), (status = 404, body = P), (status = 422, body = P)))]
pub async fn best_buy(State(st): State<AppState>, params: Params) -> AppResult<Json<BestBuyResponse>> {
    let mut fe = FieldErrors::new();
    let product_id = required_int(&params, "product_id", 1, i64::MAX, &mut fe);
    let site_id = required_int(&params, "site_id", 1, i64::MAX, &mut fe);
    let gallons = int_param(&params, "gallons", 1, 20_000, &mut fe).unwrap_or(9_000);
    fe.check()?;
    let (Some(product_id), Some(site_id)) = (product_id, site_id) else {
        return Err(AppError::Internal("unreachable: validated above".into()));
    };
    let gallons = i32::try_from(gallons).map_err(AppError::internal)?;
    let mut conn = st.pool.acquire().await?;
    let product = reference::product(&mut conn, product_id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Product {product_id} does not exist.")))?;
    let site = reference::site_geo(&mut conn, site_id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Site {site_id} does not exist.")))?;
    let has_tank = reference::sites(&mut conn)
        .await?
        .iter()
        .any(|s| s.id == site_id && s.tanks.iter().any(|t| t.product_id == product_id));
    if !has_tank {
        return Err(AppError::field("site_id", format!("{} has no {} tank.", site.site.name, product.name)));
    }
    let c = store::clock(&mut conn).await?;
    let s = store::settings(&mut conn).await?;
    let cands = buying::candidates(&mut conn, product_id, c.now.date_naive(), None).await?;
    let options = buying::rank_for(&cands, &[site.pos], product.tax_micros_per_gal, gallons, &s);
    Ok(Json(BestBuyResponse { as_of: c.now, product_id, site_id, gallons, options }))
}

#[utoipa::path(get, path = "/api/rack-prices", tag = "buying",
    responses((status = 200, body = RackPriceList), (status = 401, body = P), (status = 422, body = P)))]
pub async fn rack_prices(State(st): State<AppState>, params: Params) -> AppResult<Json<RackPriceList>> {
    let mut fe = FieldErrors::new();
    let date = match params.0.get("date") {
        None => None,
        Some(v) => match NaiveDate::parse_from_str(v, "%Y-%m-%d") {
            Ok(d) => Some(d),
            Err(_) => {
                fe.add("date", "Use YYYY-MM-DD.");
                None
            }
        },
    };
    let product_id = int_param(&params, "product_id", 1, i64::MAX, &mut fe);
    fe.check()?;
    let mut conn = st.pool.acquire().await?;
    let c = store::clock(&mut conn).await?;
    let day = date.unwrap_or_else(|| c.now.date_naive());
    let items = buying::prices_on(&mut conn, day, product_id).await?;
    Ok(Json(RackPriceList { date: day, items }))
}

#[utoipa::path(get, path = "/api/rack-prices/history", tag = "buying",
    responses((status = 200, body = PriceHistoryResponse), (status = 401, body = P), (status = 422, body = P)))]
pub async fn rack_price_history(State(st): State<AppState>, params: Params) -> AppResult<Json<PriceHistoryResponse>> {
    let mut fe = FieldErrors::new();
    let product_id = required_int(&params, "product_id", 1, i64::MAX, &mut fe);
    let days = int_param(&params, "days", 1, 30, &mut fe).unwrap_or(7);
    fe.check()?;
    let product_id = product_id.ok_or_else(|| AppError::Internal("unreachable: validated above".into()))?;
    let mut conn = st.pool.acquire().await?;
    if reference::product(&mut conn, product_id).await?.is_none() {
        return Err(AppError::field("product_id", format!("Product {product_id} does not exist.")));
    }
    let c = store::clock(&mut conn).await?;
    let (from, to) = buying::history_range(c.now, days);
    let series = buying::history(&mut conn, product_id, from, to).await?;
    Ok(Json(PriceHistoryResponse { product_id, from, to, series }))
}

#[utoipa::path(patch, path = "/api/rack-prices/{priceId}", tag = "buying", request_body = RackPricePatch,
    params(("priceId" = i64, Path, description = "Rack price id")),
    responses((status = 200, body = RackPrice), (status = 401, body = P), (status = 404, body = P), (status = 422, body = P)))]
pub async fn update_rack_price(
    State(st): State<AppState>,
    Path(raw): Path<String>,
    ApiJson(req): ApiJson<RackPricePatch>,
) -> AppResult<Json<RackPrice>> {
    let id = path_id(&raw, "Rack price")?;
    if !(100_000..=20_000_000).contains(&req.price_micros) || req.price_micros % 100 != 0 {
        return Err(AppError::field("price_micros", "Enter a price like 2.3417"));
    }
    let mut tx = st.pool.begin().await?;
    let c = store::clock_for_share(&mut tx).await?;
    let p = buying::update_price(&mut tx, id, req.price_micros)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Rack price {id} does not exist.")))?;
    if p.date <= c.now.date_naive() {
        buying::reprice_planned(&mut tx, c.now.date_naive()).await?;
    }
    tx.commit().await?;
    Ok(Json(p))
}

// ------------------------------------------------------------------ dispatch

#[utoipa::path(get, path = "/api/dispatch/board", tag = "dispatch",
    responses((status = 200, body = DispatchBoard), (status = 401, body = P)))]
pub async fn dispatch_board(State(st): State<AppState>) -> AppResult<Json<DispatchBoard>> {
    let mut conn = st.pool.acquire().await?;
    let c = store::clock(&mut conn).await?;
    let s = store::settings(&mut conn).await?;
    let window = c.window(&s);
    let trucks = reference::trucks_info(&mut conn).await?;
    let mut shifts = reference::shifts_in(&mut conn, window.0, window.1, &s).await?;
    let placed = loads_store::placed_in(&mut conn, window.0, window.1).await?;
    let unassigned = loads_store::unassigned_ids(&mut conn).await?;
    let ids: Vec<i64> = placed.iter().map(|p| p.1).chain(unassigned.iter().copied()).collect();
    let mut recs = loads_store::fetch(&mut conn, &ids).await?;
    let snap = Snapshot::load(&mut conn, &s, DeliveryScope::IN_FLIGHT).await?;
    attach_runouts(&mut recs, &snap.project_all(c.now));
    let mut lanes = Vec::new();
    for t in trucks {
        let shift = shifts.remove(&t.id);
        let loads: Vec<Load> = recs
            .iter()
            .filter(|r| r.load.truck_id == Some(t.id))
            .map(|r| r.load.clone())
            .collect();
        let others: Vec<OtherLoad> = loads
            .iter()
            .filter_map(|l| {
                Some(OtherLoad { code: l.code.clone(), start_at: l.start_at?, end_at: l.end_at? })
            })
            .collect();
        let span = shift.as_ref().map_or(window, |sh| (sh.starts_at, sh.ends_at));
        let used = shift_used(&others, span, 0);
        let mut sev = shift_severity(used, shift.as_ref().map(|sh| sh.limit_minutes), &s);
        if used > s.legal_max_duty_minutes {
            sev = Severity::Red;
        }
        lanes.push(Lane {
            truck: TruckRef { id: t.id, code: t.code, compartments: t.compartments },
            shift,
            used_minutes: used,
            shift_severity: sev,
            loads,
        });
    }
    let mut tray: Vec<Load> = recs
        .into_iter()
        .filter(|r| r.load.truck_id.is_none())
        .map(|r| r.load)
        .collect();
    tray.sort_by_key(|l| (l.earliest_runout_at.is_none(), l.earliest_runout_at, l.id));
    Ok(Json(DispatchBoard {
        now: c.now,
        window: TimeWindow { from: window.0, to: window.1 },
        snap_minutes: crate::domain::SNAP_MINUTES,
        lanes,
        unassigned: tray,
    }))
}

#[utoipa::path(post, path = "/api/plan/evaluate", tag = "dispatch", request_body = EvaluateRequest,
    responses((status = 200, body = Evaluation), (status = 401, body = P), (status = 422, body = P)))]
pub async fn evaluate(State(st): State<AppState>, ApiJson(req): ApiJson<EvaluateRequest>) -> AppResult<Json<Evaluation>> {
    if !crate::domain::is_snapped(req.start_at) {
        return Err(AppError::field("start_at", "Start must be on a 15-minute boundary."));
    }
    let mut conn = st.pool.acquire().await?;
    if let Some(id) = req.load_id {
        if loads_store::fetch(&mut conn, &[id]).await?.is_empty() {
            return Err(AppError::field("load_id", format!("Load {id} does not exist.")));
        }
    }
    let c = store::clock(&mut conn).await?;
    let s = store::settings(&mut conn).await?;
    let product = loads_store::product_or_422(&mut conn, req.product_id).await?;
    let drops = loads_store::resolve_drops(&mut conn, &product, &loads_store::drop_specs_from_input(&req.drops)).await?;
    let priced =
        loads_store::price_source(&mut conn, &c, &s, &product, (req.terminal_id, req.supplier_id), &drops, req.load_id)
            .await?;
    let pl = loads_store::Placement { load_id: req.load_id, truck_id: req.truck_id, start_at: req.start_at };
    let (eval, _) = loads_store::evaluate_placement(&mut conn, &c, &s, &product, &priced, &drops, pl).await?;
    Ok(Json(eval))
}

// ------------------------------------------------------------------ loads

#[utoipa::path(get, path = "/api/loads", tag = "loads",
    responses((status = 200, body = LoadPage), (status = 401, body = P), (status = 422, body = P)))]
pub async fn list_loads(State(st): State<AppState>, params: Params) -> AppResult<Json<LoadPage>> {
    let mut fe = FieldErrors::new();
    let status = match params.0.get("status") {
        None => None,
        Some(v) => {
            let s = LoadStatus::parse(v);
            if s.is_none() {
                fe.add("status", "Use planned, dispatched, loaded or delivered.");
            }
            s
        }
    };
    let limit = int_param(&params, "limit", 1, 200, &mut fe).unwrap_or(100);
    let cursor = match params.0.get("cursor") {
        None => None,
        Some(v) => {
            let c = Cursor::decode(v);
            if c.is_none() {
                fe.add("cursor", "Invalid cursor.");
            }
            c
        }
    };
    fe.check()?;
    let mut conn = st.pool.acquire().await?;
    let c = store::clock(&mut conn).await?;
    let s = store::settings(&mut conn).await?;
    let counts = loads_store::counts(&mut conn).await?;
    let (ids, next) = loads_store::page_ids(&mut conn, status, cursor, limit).await?;
    let items = loads_store::fetch_full(&mut conn, &ids, c.now, &s).await?;
    Ok(Json(LoadPage { counts, items, next_cursor: next.map(|n| n.encode()) }))
}

#[utoipa::path(post, path = "/api/loads", tag = "loads", request_body = LoadCreate,
    responses((status = 201, body = Load), (status = 401, body = P), (status = 422, body = P)))]
pub async fn create_load(
    State(st): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    ApiJson(req): ApiJson<LoadCreate>,
) -> AppResult<Response> {
    let source = match (req.terminal_id, req.supplier_id) {
        (Some(t), Some(s)) => Some((t, s)),
        (None, None) => None,
        _ => {
            let mut fe = FieldErrors::new();
            fe.add("terminal_id", "Send terminal_id and supplier_id together, or neither for the best buy.");
            fe.add("supplier_id", "Send terminal_id and supplier_id together, or neither for the best buy.");
            return Err(fe.check().err().unwrap_or(AppError::Internal("unreachable".into())));
        }
    };
    let drops = req
        .drops
        .iter()
        .map(|d| loads_store::DropSpec {
            site_id: d.site_id,
            compartments: d.compartments.as_ref().map(|cs| cs.iter().map(|c| (c.position, c.gallons)).collect()),
        })
        .collect();
    let mut tx = st.pool.begin().await?;
    let c = store::clock_for_share(&mut tx).await?;
    let s = store::settings(&mut tx).await?;
    let spec = loads_store::CreateSpec { product_id: req.product_id, source, drops };
    let id = loads_store::create_load(&mut tx, &c, &s, Some(me.user.id), spec).await?;
    tx.commit().await?;
    let mut conn = st.pool.acquire().await?;
    let load = loads_store::fetch_full(&mut conn, &[id], c.now, &s)
        .await?
        .pop()
        .ok_or_else(|| AppError::Internal("created load not found".into()))?;
    tracing::info!(load = %load.code, "load created");
    Ok((StatusCode::CREATED, [(header::LOCATION, format!("/api/loads/{id}"))], Json(load)).into_response())
}

#[utoipa::path(post, path = "/api/loads/suggest", tag = "dispatch",
    responses((status = 200, body = SuggestResponse), (status = 401, body = P)))]
pub async fn suggest_loads(
    State(st): State<AppState>,
    Extension(me): Extension<CurrentUser>,
) -> AppResult<Json<SuggestResponse>> {
    let mut tx = st.pool.begin().await?;
    let c = store::clock_for_update(&mut tx).await?;
    let s = store::settings(&mut tx).await?;
    let (ids, uncovered) = loads_store::suggest(&mut tx, &c, &s, Some(me.user.id)).await?;
    tx.commit().await?;
    let mut conn = st.pool.acquire().await?;
    let created = loads_store::fetch_full(&mut conn, &ids, c.now, &s).await?;
    Ok(Json(SuggestResponse { created, tanks_uncovered: uncovered }))
}

#[utoipa::path(get, path = "/api/loads/{loadId}", tag = "loads",
    params(("loadId" = i64, Path, description = "Load id")),
    responses((status = 200, body = LoadDetail), (status = 401, body = P), (status = 404, body = P)))]
pub async fn get_load(State(st): State<AppState>, Path(raw): Path<String>) -> AppResult<Json<LoadDetail>> {
    let id = path_id(&raw, "Load")?;
    let mut conn = st.pool.acquire().await?;
    let c = store::clock(&mut conn).await?;
    let s = store::settings(&mut conn).await?;
    Ok(Json(loads_store::detail(&mut conn, &c, &s, id).await?))
}

#[utoipa::path(patch, path = "/api/loads/{loadId}", tag = "loads", request_body = LoadPatch,
    params(("loadId" = i64, Path, description = "Load id")),
    responses((status = 200, body = Load), (status = 401, body = P), (status = 404, body = P),
              (status = 409, body = P), (status = 422, body = P)))]
pub async fn update_load(
    State(st): State<AppState>,
    Path(raw): Path<String>,
    ApiJson(req): ApiJson<LoadPatch>,
) -> AppResult<Json<Load>> {
    let id = path_id(&raw, "Load")?;
    let mut tx = st.pool.begin().await?;
    let c = store::clock_for_share(&mut tx).await?;
    let s = store::settings(&mut tx).await?;
    loads_store::update_load(&mut tx, &c, &s, id, req).await?;
    tx.commit().await?;
    let mut conn = st.pool.acquire().await?;
    let load = loads_store::fetch_full(&mut conn, &[id], c.now, &s)
        .await?
        .pop()
        .ok_or_else(|| AppError::NotFound(format!("Load {id} does not exist.")))?;
    Ok(Json(load))
}

#[utoipa::path(post, path = "/api/loads/{loadId}/advance", tag = "loads", request_body = AdvanceRequest,
    params(("loadId" = i64, Path, description = "Load id")),
    responses((status = 200, body = LoadDetail), (status = 401, body = P), (status = 404, body = P),
              (status = 409, body = P), (status = 422, body = P)))]
pub async fn advance_load(
    State(st): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    Path(raw): Path<String>,
    ApiJson(req): ApiJson<AdvanceRequest>,
) -> AppResult<Json<LoadDetail>> {
    let id = path_id(&raw, "Load")?;
    if req.to == LoadStatus::Planned {
        return Err(AppError::field("to", "Use dispatched, loaded or delivered."));
    }
    let mut tx = st.pool.begin().await?;
    let c = store::clock_for_share(&mut tx).await?;
    let s = store::settings(&mut tx).await?;
    loads_store::advance_load(&mut tx, &c, &s, Some(me.user.id), id, req.to, req.version).await?;
    tx.commit().await?;
    let mut conn = st.pool.acquire().await?;
    Ok(Json(loads_store::detail(&mut conn, &c, &s, id).await?))
}

// ------------------------------------------------------------------ reference

#[utoipa::path(get, path = "/api/products", tag = "reference",
    responses((status = 200, body = Vec<Product>), (status = 401, body = P)))]
pub async fn products(State(st): State<AppState>) -> AppResult<Json<Vec<Product>>> {
    let mut conn = st.pool.acquire().await?;
    Ok(Json(reference::products(&mut conn).await?))
}

#[utoipa::path(get, path = "/api/sites", tag = "reference",
    responses((status = 200, body = Vec<Site>), (status = 401, body = P)))]
pub async fn sites(State(st): State<AppState>) -> AppResult<Json<Vec<Site>>> {
    let mut conn = st.pool.acquire().await?;
    Ok(Json(reference::sites(&mut conn).await?))
}

#[utoipa::path(get, path = "/api/terminals", tag = "reference",
    responses((status = 200, body = Vec<Terminal>), (status = 401, body = P)))]
pub async fn terminals(State(st): State<AppState>) -> AppResult<Json<Vec<Terminal>>> {
    let mut conn = st.pool.acquire().await?;
    Ok(Json(reference::terminals(&mut conn).await?))
}

#[utoipa::path(get, path = "/api/trucks", tag = "reference",
    responses((status = 200, body = Vec<Truck>), (status = 401, body = P)))]
pub async fn trucks(State(st): State<AppState>) -> AppResult<Json<Vec<Truck>>> {
    let mut conn = st.pool.acquire().await?;
    let c = store::clock(&mut conn).await?;
    let s = store::settings(&mut conn).await?;
    Ok(Json(reference::trucks(&mut conn, c.window(&s), &s).await?))
}
