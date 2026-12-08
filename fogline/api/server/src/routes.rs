//! HTTP handlers. They load rows, call the engine and serialize; no domain math here.

use crate::auth::{self, CurrentUser};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::ingest;
use crate::sim_task;
use crate::state::{read, write, AppState, LiveStatus, LiveView, Source, LIVE_IDLE_AFTER};
use axum::body::Bytes;
use axum::extract::rejection::{BytesRejection, ExtensionRejection};
use axum::extract::{ConnectInfo, FromRequest, Path, Query, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use chrono::{DateTime, Utc};
use fogline_engine::bench;
use fogline_engine::constants::table;
use fogline_engine::derive::{self, ItemEvent};
use fogline_engine::moments::{Thresholds, LIMITS};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::time::Duration;
use tokio::sync::broadcast::error::RecvError;

/// JSON body extractor whose failures are 422 problems (400 is reserved for /api/gsi).
pub struct JsonBody<T>(pub T);

impl<S: Send + Sync, T: DeserializeOwned> FromRequest<S> for JsonBody<T> {
    type Rejection = ApiError;

    async fn from_request(req: Request, state: &S) -> Result<Self, ApiError> {
        let bytes = Bytes::from_request(req, state).await.map_err(|e| {
            if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
                ApiError::TooLarge
            } else {
                ApiError::field("body", e.body_text())
            }
        })?;
        if bytes.is_empty() {
            return serde_json::from_value(json!({}))
                .map(JsonBody)
                .map_err(|e| ApiError::field("body", e.to_string()));
        }
        serde_json::from_slice(&bytes)
            .map(JsonBody)
            .map_err(|e| ApiError::field("body", e.to_string()))
    }
}

fn match_id(raw: &str) -> ApiResult<i64> {
    match raw.parse::<i64>() {
        Ok(id) if id >= 1 => Ok(id),
        _ => Err(ApiError::NotFound(format!("Match {raw} does not exist."))),
    }
}

fn int_param(
    q: &HashMap<String, String>,
    name: &str,
    min: i64,
    max: i64,
    message: &str,
) -> ApiResult<Option<i64>> {
    match q.get(name).map(|s| s.trim()) {
        None | Some("") => Ok(None),
        Some(v) => match v.parse::<i64>() {
            Ok(n) if n >= min && n <= max => Ok(Some(n)),
            _ => Err(ApiError::field(name, message)),
        },
    }
}

fn no_store(mut res: Response) -> Response {
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

// ------------------------------------------------------------------ system + auth

pub async fn health(State(state): State<AppState>) -> Response {
    let db_ok = tokio::time::timeout(
        Duration::from_secs(2),
        sqlx::query_scalar!("SELECT 1 AS one").fetch_one(&state.db),
    )
    .await
    .map(|r| r.is_ok())
    .unwrap_or(false);
    let demo = if db_ok {
        sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM users WHERE lower(email) = $1) AS "e!""#,
            auth::DEMO_EMAIL
        )
        .fetch_one(&state.db)
        .await
        .unwrap_or(false)
    } else {
        false
    };
    let body = json!({
        "status": if db_ok { "ok" } else { "degraded" },
        "version": env!("CARGO_PKG_VERSION"),
        "db": if db_ok { "ok" } else { "down" },
        "demo": demo,
    });
    let code = if db_ok {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    no_store((code, Json(body)).into_response())
}

async fn live_match_id(state: &AppState) -> ApiResult<Option<i64>> {
    Ok(
        sqlx::query_scalar!("SELECT id FROM matches WHERE status = 'live'")
            .fetch_optional(&state.db)
            .await?,
    )
}

pub async fn login(
    State(state): State<AppState>,
    peer: Result<ConnectInfo<SocketAddr>, ExtensionRejection>,
    headers: HeaderMap,
    JsonBody(body): JsonBody<Value>,
) -> ApiResult<Response> {
    let Some(ip) = auth::client_ip(peer.ok(), &headers, state.cfg.trusted_proxy_hops) else {
        // No client address: refuse rather than share one bucket with everyone.
        return Err(ApiError::RateLimited(auth::LOGIN_WINDOW.as_secs()));
    };
    auth::login_gate(&state, ip)?;
    let email = body
        .get("email")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let password = body
        .get("password")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut errors = Vec::new();
    if let Err(ApiError::Validation(mut e)) = auth::validate_email(&email) {
        errors.append(&mut e);
    }
    if password.is_empty() || password.len() > auth::MAX_PASSWORD_LEN {
        errors.push(fogline_engine::moments::FieldError {
            field: "password".into(),
            message: "Enter your password.".into(),
        });
    }
    if !errors.is_empty() {
        return Err(ApiError::Validation(errors));
    }
    let Some((user_id, email)) = auth::check_credentials(&state.db, &email, &password).await?
    else {
        auth::login_failed(&state, ip);
        return Err(ApiError::BadCredentials);
    };
    let token = auth::create_session(&state.db, user_id).await?;
    let body = json!({ "user": { "id": user_id, "email": email }, "live_match_id": live_match_id(&state).await? });
    let mut res = Json(body).into_response();
    let cookie = HeaderValue::from_str(&auth::session_cookie(&token, state.cfg.secure_cookie))
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    res.headers_mut().insert(header::SET_COOKIE, cookie);
    Ok(no_store(res))
}

pub async fn logout(State(state): State<AppState>, headers: HeaderMap) -> ApiResult<Response> {
    if let Some(token) = auth::cookie_token(&headers) {
        let h = auth::sha256(token.as_bytes()).to_vec();
        sqlx::query!("DELETE FROM sessions WHERE id_hash = $1", h)
            .execute(&state.db)
            .await?;
    }
    let mut res = StatusCode::NO_CONTENT.into_response();
    if let Ok(v) = HeaderValue::from_str(&auth::clear_cookie(state.cfg.secure_cookie)) {
        res.headers_mut().insert(header::SET_COOKIE, v);
    }
    Ok(res)
}

pub async fn me(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
) -> ApiResult<Response> {
    let body = json!({ "user": { "id": user.id, "email": user.email }, "live_match_id": live_match_id(&state).await? });
    Ok(no_store(Json(body).into_response()))
}

// ------------------------------------------------------------------ GSI

pub async fn gsi(
    State(state): State<AppState>,
    body: Result<Bytes, BytesRejection>,
) -> ApiResult<StatusCode> {
    let bytes = body.map_err(|e| {
        if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
            ApiError::TooLarge
        } else {
            ApiError::BadJson(e.body_text())
        }
    })?;
    ingest::accept(&state, &bytes, Source::Game, None, Utc::now())?;
    Ok(StatusCode::OK)
}

// ------------------------------------------------------------------ live

pub fn live_json(state: &AppState) -> Value {
    let mut v: LiveView = read(&state.live).clone();
    if v.status == LiveStatus::Ended && v.ended_at.is_some_and(|t| t.elapsed() > LIVE_IDLE_AFTER) {
        v = LiveView::default();
    }
    json!({
        "status": v.status,
        "connection": state.connection(),
        "match": v.match_info,
        "latest": v.latest,
        "series": v.series,
        "items": v.items,
        "moments": v.moments,
        "benchmark": v.benchmark,
        "ended": v.ended,
    })
}

pub async fn live(State(state): State<AppState>) -> Response {
    no_store(Json(live_json(&state)).into_response())
}

pub async fn live_stream(State(state): State<AppState>) -> impl IntoResponse {
    let rx = state.events.subscribe();
    let iv = tokio::time::interval(Duration::from_secs(2));
    let stream =
        futures_util::stream::unfold((rx, iv, state), |(mut rx, mut iv, state)| async move {
            let ev = tokio::select! {
                r = rx.recv() => match r {
                    Ok(e) => SseEvent::default().event(e.name).data(e.data),
                    Err(RecvError::Lagged(_)) => SseEvent::default().event("resync").data("{}"),
                    Err(RecvError::Closed) => return None,
                },
                _ = iv.tick() => SseEvent::default()
                    .event("connection")
                    .data(serde_json::to_string(&state.connection()).unwrap_or_default()),
            };
            Some((Ok::<_, Infallible>(ev), (rx, iv, state)))
        });
    let sse = Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("keep-alive"),
    );
    (
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::HeaderName::from_static("x-accel-buffering"), "no"),
        ],
        sse,
    )
}

// ------------------------------------------------------------------ matches

struct ListRow {
    id: i64,
    dota_match_id: String,
    started_at: DateTime<Utc>,
    hero_id: i32,
    hero_name: String,
    team: Option<String>,
    result: String,
    status: String,
    duration_s: i32,
    kills: i32,
    deaths: i32,
    assists: i32,
    lh10: Option<i32>,
    moments_count: i32,
    simulated: bool,
}

impl ListRow {
    fn json(&self) -> Value {
        json!({
            "id": self.id,
            "dota_match_id": self.dota_match_id,
            "started_at": self.started_at,
            "hero": derive::hero_ref(self.hero_id, &self.hero_name),
            "team": self.team,
            "result": self.result,
            "status": self.status,
            "duration_s": self.duration_s,
            "kills": self.kills,
            "deaths": self.deaths,
            "assists": self.assists,
            "lh10": self.lh10,
            "moments_count": self.moments_count,
            "simulated": self.simulated,
        })
    }
}

pub async fn list_matches(
    State(state): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult<Response> {
    let mut errors = Vec::new();
    let mut take = |r: ApiResult<Option<i64>>| match r {
        Ok(v) => v,
        Err(ApiError::Validation(mut e)) => {
            errors.append(&mut e);
            None
        }
        Err(_) => None,
    };
    let hero_id = take(int_param(
        &q,
        "hero_id",
        0,
        32_767,
        "Pick a hero from the list.",
    ));
    let limit = take(int_param(
        &q,
        "limit",
        1,
        500,
        "Enter a number from 1 to 500.",
    ))
    .unwrap_or(100);
    let offset = take(int_param(
        &q,
        "offset",
        0,
        i64::from(i32::MAX),
        "Enter 0 or more.",
    ))
    .unwrap_or(0);
    let result = q
        .get("result")
        .map(String::as_str)
        .filter(|s| !s.is_empty());
    if result.is_some_and(|r| r != "win" && r != "loss") {
        errors.push(fogline_engine::moments::FieldError {
            field: "result".into(),
            message: "Use win or loss.".into(),
        });
    }
    let sort = q.get("sort").map(String::as_str).unwrap_or("date");
    if ![
        "date", "hero", "result", "duration", "kda", "lh10", "moments",
    ]
    .contains(&sort)
    {
        errors.push(fogline_engine::moments::FieldError {
            field: "sort".into(),
            message: "Use date, hero, result, duration, kda, lh10 or moments.".into(),
        });
    }
    let order = q.get("order").map(String::as_str).unwrap_or("desc");
    if order != "asc" && order != "desc" {
        errors.push(fogline_engine::moments::FieldError {
            field: "order".into(),
            message: "Use asc or desc.".into(),
        });
    }
    if !errors.is_empty() {
        return Err(ApiError::Validation(errors));
    }
    let rows = sqlx::query!(
        r#"SELECT id, dota_match_id, started_at, hero_id, hero_name, team::text AS team, result::text AS "result!",
                  status::text AS "status!", duration_s, kills, deaths, assists, lh10, moments_count, simulated
           FROM matches
           WHERE status <> 'live' AND ($1::int4 IS NULL OR hero_id = $1) AND ($2::text IS NULL OR result::text = $2)"#,
        hero_id.map(|h| h as i32),
        result
    )
    .fetch_all(&state.db)
    .await?;
    let z = |v: Option<i16>| v.map(i32::from).unwrap_or(0);
    let mut items: Vec<ListRow> = rows
        .into_iter()
        .map(|r| ListRow {
            id: r.id,
            dota_match_id: r.dota_match_id,
            started_at: r.started_at,
            hero_id: r.hero_id.into(),
            hero_name: r.hero_name,
            team: r.team,
            result: r.result,
            status: r.status,
            duration_s: r.duration_s,
            kills: z(r.kills),
            deaths: z(r.deaths),
            assists: z(r.assists),
            lh10: r.lh10.map(i32::from),
            moments_count: r.moments_count.into(),
            simulated: r.simulated,
        })
        .collect();
    let tbl = table();
    let result_rank = |r: &str| match r {
        "win" => 2,
        "loss" => 1,
        _ => 0,
    };
    let kda = |r: &ListRow| f64::from(r.kills + r.assists) / f64::from(r.deaths.max(1));
    items.sort_by(|a, b| {
        use std::cmp::Ordering;
        let primary = match sort {
            "hero" => tbl
                .hero_ref(a.hero_id, &a.hero_name)
                .display_name
                .cmp(&tbl.hero_ref(b.hero_id, &b.hero_name).display_name),
            "result" => result_rank(&a.result).cmp(&result_rank(&b.result)),
            "duration" => a.duration_s.cmp(&b.duration_s),
            "kda" => kda(a).total_cmp(&kda(b)),
            "lh10" => match (a.lh10, b.lh10) {
                (Some(x), Some(y)) => x.cmp(&y),
                // Matches without LH@10 go last in either order.
                (None, Some(_)) => return Ordering::Greater,
                (Some(_), None) => return Ordering::Less,
                (None, None) => Ordering::Equal,
            },
            "moments" => a.moments_count.cmp(&b.moments_count),
            _ => a.started_at.cmp(&b.started_at),
        };
        let primary = if order == "asc" {
            primary
        } else {
            primary.reverse()
        };
        primary
            .then_with(|| b.started_at.cmp(&a.started_at))
            .then_with(|| b.id.cmp(&a.id))
    });
    let total = items.len();
    let page: Vec<Value> = items
        .iter()
        .skip(offset as usize)
        .take(limit as usize)
        .map(ListRow::json)
        .collect();
    Ok(
        Json(json!({ "total": total, "limit": limit, "offset": offset, "items": page }))
            .into_response(),
    )
}

pub async fn get_match(
    State(state): State<AppState>,
    Path(raw): Path<String>,
) -> ApiResult<Response> {
    let id = match_id(&raw)?;
    let r = sqlx::query!(
        r#"SELECT id, dota_match_id, started_at, hero_id, hero_name, team::text AS team, result::text AS "result!",
                  status::text AS "status!", ended_reason, duration_s, kills, deaths, assists, last_hits, denies, lh10,
                  gpm, xpm, net_worth_end, nw_at_20, gold_lost_deaths, buybacks, moments_count, simulated
           FROM matches WHERE id = $1"#,
        id
    )
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| ApiError::match_not_found(id))?;
    let hero_id: i32 = r.hero_id.into();
    let others = db::agg_rows(&state.db, Some(hero_id), Some(id)).await?;
    let z = |v: Option<i16>| v.map(i32::from).unwrap_or(0);
    let body = json!({
        "id": r.id,
        "dota_match_id": r.dota_match_id,
        "started_at": r.started_at,
        "hero": derive::hero_ref(hero_id, &r.hero_name),
        "team": r.team,
        "result": r.result,
        "status": r.status,
        "ended_reason": r.ended_reason,
        "duration_s": r.duration_s,
        "kills": z(r.kills),
        "deaths": z(r.deaths),
        "assists": z(r.assists),
        "last_hits": z(r.last_hits),
        "denies": z(r.denies),
        "lh10": r.lh10.map(i32::from),
        "gpm": z(r.gpm),
        "xpm": z(r.xpm),
        "net_worth_end": r.net_worth_end.unwrap_or(0),
        "nw_at_20": r.nw_at_20,
        "gold_lost_deaths": r.gold_lost_deaths.unwrap_or(0),
        "buybacks": z(r.buybacks),
        "moments_count": i32::from(r.moments_count),
        "simulated": r.simulated,
        "benchmark": bench::match_benchmark(&others),
    });
    Ok(Json(body).into_response())
}

pub async fn delete_match(
    State(state): State<AppState>,
    Path(raw): Path<String>,
) -> ApiResult<StatusCode> {
    let id = match_id(&raw)?;
    let status = sqlx::query_scalar!(
        r#"SELECT status::text AS "s!" FROM matches WHERE id = $1"#,
        id
    )
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| ApiError::match_not_found(id))?;
    if status == "live" {
        return Err(ApiError::Conflict(
            "A match is in progress",
            format!("Match {id} is still live. Delete it after it ends."),
        ));
    }
    sqlx::query!("DELETE FROM matches WHERE id = $1 AND status <> 'live'", id)
        .execute(&state.db)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn match_hero(state: &AppState, id: i64) -> ApiResult<(i32, String)> {
    let r = sqlx::query!("SELECT hero_id, hero_name FROM matches WHERE id = $1", id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| ApiError::match_not_found(id))?;
    Ok((r.hero_id.into(), r.hero_name))
}

pub async fn series(
    State(state): State<AppState>,
    Path(raw): Path<String>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult<Response> {
    let id = match_id(&raw)?;
    let (hero_id, _) = match_hero(&state, id).await?;
    let minute = q.get("res").map(String::as_str) == Some("minute");
    let ticks = db::load_ticks(&state.db, id).await?;
    let inventory = db::load_inventory(&state.db, id).await?;
    let s = derive::build_series(&ticks, &inventory);
    let deaths = derive::deaths(&s);
    let purchases = derive::first_purchases(&inventory);
    let others = db::agg_rows(&state.db, Some(hero_id), Some(id)).await?;
    let curves = db::nw_curves(&state.db, hero_id, Some(id)).await?;
    let item_rows = db::hero_item_rows(&state.db, hero_id, Some(id)).await?;
    let medians = bench::item_medians(&item_rows);
    let items: Vec<ItemEvent> = derive::item_events(&purchases, &medians);
    let lh_rate = s.lh_per_min();
    let pick = |v: &[i32]| -> Vec<i32> {
        if minute {
            v.iter().step_by(60).copied().collect()
        } else {
            v.to_vec()
        }
    };
    let rate: Vec<f32> = if minute {
        lh_rate.iter().step_by(60).copied().collect()
    } else {
        lh_rate
    };
    let body = json!({
        "match_id": id,
        "res": if minute { "minute" } else { "second" },
        "start_t": 0,
        "step_s": if minute { 60 } else { 1 },
        "duration_s": s.duration,
        "net_worth": pick(&s.net_worth),
        "lh_per_min": rate,
        "last_hits": pick(&s.last_hits),
        "gold": pick(&s.gold),
        "level": pick(&s.level),
        "gaps": s.gaps,
        "deaths": deaths,
        "items": items,
        "benchmark": bench::curve_benchmark(hero_id, &others, &curves),
    });
    Ok(Json(body).into_response())
}

pub async fn snapshot(
    State(state): State<AppState>,
    Path(raw): Path<String>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult<Response> {
    let id = match_id(&raw)?;
    let t = int_param(
        &q,
        "t",
        -600,
        14_400,
        "Enter a game second from -600 to 14,400.",
    )?
    .ok_or_else(|| ApiError::field("t", "Enter a game second from -600 to 14,400."))?
        as i32;
    match_hero(&state, id).await?;
    let range = sqlx::query!(
        r#"SELECT min(t) AS lo, max(t) AS hi FROM ticks WHERE match_id = $1"#,
        id
    )
    .fetch_one(&state.db)
    .await?;
    let (Some(lo), Some(hi)) = (range.lo, range.hi) else {
        return Err(ApiError::NotFound(format!(
            "Match {id} has no recorded seconds yet."
        )));
    };
    let want = t.clamp(lo, hi);
    let ticks = db::load_ticks_at(&state.db, id, want).await?;
    let Some(tick) = ticks else {
        return Err(ApiError::NotFound(format!(
            "Match {id} has no recorded seconds yet."
        )));
    };
    let inv = db::inventory_at(&state.db, id, tick.t).await?;
    Ok(Json(derive::snapshot(&tick, &inv, tick.t == want)).into_response())
}

pub async fn moments(
    State(state): State<AppState>,
    Path(raw): Path<String>,
) -> ApiResult<Response> {
    let id = match_id(&raw)?;
    match_hero(&state, id).await?;
    let rows = sqlx::query!(
        r#"SELECT id, kind, title, rule, start_t, end_t, actual, threshold, evidence, samples
           FROM moments WHERE match_id = $1 ORDER BY start_t, kind"#,
        id
    )
    .fetch_all(&state.db)
    .await?;
    let list: Vec<_> = rows
        .into_iter()
        .filter_map(|r| {
            db::moment_from_row(
                r.id,
                &r.kind,
                r.title,
                r.rule,
                r.start_t,
                r.end_t,
                r.actual,
                r.threshold,
                r.evidence,
                r.samples,
            )
        })
        .collect();
    Ok(Json(list).into_response())
}

pub async fn heroes(State(state): State<AppState>) -> ApiResult<Response> {
    let rows = sqlx::query!(
        r#"SELECT hero_id, max(hero_name) AS "hero_name!", count(*) AS "games!"
           FROM matches WHERE status <> 'live' GROUP BY hero_id ORDER BY count(*) DESC, hero_id"#
    )
    .fetch_all(&state.db)
    .await?;
    let list: Vec<Value> = rows
        .into_iter()
        .map(|r| {
            let h = derive::hero_ref(r.hero_id.into(), &r.hero_name);
            json!({ "id": h.id, "name": h.name, "display_name": h.display_name, "games": r.games })
        })
        .collect();
    Ok(Json(list).into_response())
}

pub async fn trends(
    State(state): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult<Response> {
    let hero_id =
        int_param(&q, "hero_id", 0, 32_767, "Pick a hero from the list.")?.map(|h| h as i32);
    let last = match q.get("last").map(String::as_str) {
        None | Some("") => 20,
        Some("10") => 10,
        Some("20") => 20,
        Some("30") => 30,
        Some(_) => return Err(ApiError::field("last", "Use 10, 20 or 30.")),
    };
    let rows = db::agg_rows(&state.db, hero_id, None).await?;
    let ids: Vec<i64> = rows.iter().take(last).map(|r| r.match_id).collect();
    let items = sqlx::query!(
        "SELECT match_id, item, t FROM match_items WHERE match_id = ANY($1)",
        &ids
    )
    .fetch_all(&state.db)
    .await?;
    let item_rows: Vec<(i64, String, i32)> = items
        .into_iter()
        .map(|r| (r.match_id, r.item, r.t))
        .collect();
    Ok(Json(bench::trends(hero_id, last, &rows, &item_rows)).into_response())
}

pub async fn benchmarks(State(state): State<AppState>) -> ApiResult<Response> {
    let rows = db::agg_rows(&state.db, None, None).await?;
    Ok(Json(bench::benchmark_table(&rows)).into_response())
}

// ------------------------------------------------------------------ setup

pub const CFG_FILENAME: &str = "gamestate_integration_fogline.cfg";

pub fn cfg_text(uri: &str, token: &str) -> String {
    format!(
        "\"Fogline\"\n{{\n  \"uri\"       \"{uri}\"\n  \"timeout\"   \"5.0\"\n  \"buffer\"    \"0.1\"\n  \"throttle\"  \"0.5\"\n  \"heartbeat\" \"30.0\"\n  \"data\"\n  {{\n    \"provider\"  \"1\"\n    \"map\"       \"1\"\n    \"player\"    \"1\"\n    \"hero\"      \"1\"\n    \"abilities\" \"1\"\n    \"items\"     \"1\"\n    \"buildings\" \"1\"\n    \"draft\"     \"1\"\n  }}\n  \"auth\"\n  {{\n    \"token\" \"{token}\"\n  }}\n}}\n"
    )
}

async fn gsi_config_json(state: &AppState) -> ApiResult<Value> {
    let r =
        sqlx::query!("SELECT gsi_token_nonce, gsi_token_rotated_at FROM app_settings WHERE id = 1")
            .fetch_one(&state.db)
            .await?;
    let token = auth::derive_gsi_token(&state.secret, &r.gsi_token_nonce)?;
    let (uri, port) = state.cfg.gsi_uri();
    Ok(json!({
        "filename": CFG_FILENAME,
        "uri": uri,
        "port": port,
        "token": token,
        "rotated_at": r.gsi_token_rotated_at,
        "launch_option": "-gamestateintegration",
        "cfg_text": cfg_text(&uri, &token),
        "paths": [
            { "os": "windows", "path": "C:\\Program Files (x86)\\Steam\\steamapps\\common\\dota 2 beta\\game\\dota\\cfg\\gamestate_integration\\" },
            { "os": "macos", "path": "~/Library/Application Support/Steam/steamapps/common/dota 2 beta/game/dota/cfg/gamestate_integration/" },
            { "os": "linux", "path": "~/.local/share/Steam/steamapps/common/dota 2 beta/game/dota/cfg/gamestate_integration/" }
        ],
    }))
}

pub async fn gsi_config(State(state): State<AppState>) -> ApiResult<Response> {
    Ok(no_store(
        Json(gsi_config_json(&state).await?).into_response(),
    ))
}

/// Ensures the settings row exists; returns the current token hash.
pub async fn ensure_settings(db: &sqlx::PgPool, secret: &[u8; 32]) -> ApiResult<[u8; 32]> {
    if let Some(h) = sqlx::query_scalar!("SELECT gsi_token_hash FROM app_settings WHERE id = 1")
        .fetch_optional(db)
        .await?
    {
        let nonce = sqlx::query_scalar!("SELECT gsi_token_nonce FROM app_settings WHERE id = 1")
            .fetch_one(db)
            .await?;
        // A different secret (moved data dir) makes the stored hash useless: re-derive.
        let derived = auth::sha256(auth::derive_gsi_token(secret, &nonce)?.as_bytes());
        if h.as_slice() != derived {
            sqlx::query!(
                "UPDATE app_settings SET gsi_token_hash = $1 WHERE id = 1",
                derived.to_vec()
            )
            .execute(db)
            .await?;
        }
        return Ok(derived);
    }
    let nonce: [u8; 16] = auth::random_bytes()?;
    let hash = auth::sha256(auth::derive_gsi_token(secret, &nonce)?.as_bytes());
    sqlx::query!(
        "INSERT INTO app_settings (id, gsi_token_nonce, gsi_token_hash) VALUES (1, $1, $2) ON CONFLICT (id) DO NOTHING",
        nonce.to_vec(),
        hash.to_vec()
    )
    .execute(db)
    .await?;
    Ok(hash)
}

pub async fn rotate_token(State(state): State<AppState>) -> ApiResult<Response> {
    let nonce: [u8; 16] = auth::random_bytes()?;
    let hash = auth::sha256(auth::derive_gsi_token(&state.secret, &nonce)?.as_bytes());
    sqlx::query!(
        "UPDATE app_settings SET gsi_token_nonce = $1, gsi_token_hash = $2, gsi_token_rotated_at = now(), updated_at = now() WHERE id = 1",
        nonce.to_vec(),
        hash.to_vec()
    )
    .execute(&state.db)
    .await?;
    *write(&state.gsi_hash) = hash;
    Ok(no_store(
        Json(gsi_config_json(&state).await?).into_response(),
    ))
}

pub async fn connection(State(state): State<AppState>) -> Response {
    no_store(Json(state.connection()).into_response())
}

fn thresholds_view(values: Thresholds) -> Value {
    let limits: serde_json::Map<String, Value> = LIMITS
        .iter()
        .map(|(f, lo, hi)| ((*f).to_string(), json!({ "min": lo, "max": hi })))
        .collect();
    json!({ "values": values, "defaults": Thresholds::default(), "limits": limits })
}

pub async fn get_thresholds(State(state): State<AppState>) -> Response {
    let v = *read(&state.thresholds);
    Json(thresholds_view(v)).into_response()
}

pub async fn put_thresholds(
    State(state): State<AppState>,
    JsonBody(body): JsonBody<Value>,
) -> ApiResult<Response> {
    let t = Thresholds::validate_input(&body).map_err(ApiError::Validation)?;
    let stored = serde_json::to_value(t).map_err(|e| ApiError::Internal(e.to_string()))?;
    sqlx::query!(
        "UPDATE app_settings SET thresholds = $1, updated_at = now() WHERE id = 1",
        stored
    )
    .execute(&state.db)
    .await?;
    *write(&state.thresholds) = t;
    Ok(Json(t).into_response())
}

// ------------------------------------------------------------------ simulator

pub async fn sim_status(State(state): State<AppState>) -> Response {
    no_store(Json(state.sim_status()).into_response())
}

pub async fn sim_speed(
    State(state): State<AppState>,
    JsonBody(body): JsonBody<Value>,
) -> ApiResult<Response> {
    Ok(Json(sim_task::set_speed(&state, &body)?).into_response())
}

pub async fn sim_start(
    State(state): State<AppState>,
    JsonBody(body): JsonBody<Value>,
) -> ApiResult<Response> {
    Ok(Json(sim_task::start(&state, &body).await?).into_response())
}

pub async fn sim_stop(State(state): State<AppState>) -> Response {
    Json(sim_task::stop(&state).await).into_response()
}

pub async fn not_found() -> ApiError {
    ApiError::NotFound("No such endpoint.".into())
}
