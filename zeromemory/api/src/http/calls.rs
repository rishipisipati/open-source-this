//! Call admission. POST /api/calls/tickets runs every admission check and mints a single-use,
//! 30 s ticket bound to the session; GET /api/calls/ws?ticket= upgrades after checking, in order,
//! Origin (403), session cookie (401) and ticket (401), consumes the ticket, re-checks one call per
//! user and capacity (409 / 503), and hands the socket to the call actor.

use axum::extract::ws::rejection::WebSocketUpgradeRejection;
use axum::extract::ws::WebSocketUpgrade;
use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use zeroize::Zeroizing;

use super::auth::{cookie_value, token_hash, CurrentUser, COOKIE_NAME};
use super::engines::same_model;
use super::voices::voice_spec;
use super::{ApiJson, AppState, Params};
use crate::call::actor::{self, CallParams, Limits, PersonaCopy};
use crate::call::hub::{Admission, Ticket, TICKET_TTL};
use crate::config::EngineMode;
use crate::engine::EngineError;
use crate::error::{problem_response, AppError, AppResult};
use crate::model::{CallTicket, CallTicketRequest};
use crate::store::{personas, sessions};

fn admission_error(a: Admission) -> AppError {
    match a {
        Admission::CallActive => AppError::conflict(
            "call-active",
            "You are already in a call",
            "You already have a call open (maybe in another tab). Hang up there first.",
        ),
        Admission::AtCapacity => AppError::unavailable(
            "at-capacity",
            "All lines are busy",
            "The server is at its call limit. Try again in a moment.",
        ),
        Admission::Unavailable => AppError::unavailable("at-capacity", "Calls unavailable", "Calls are unavailable right now."),
    }
}

fn engine_unavailable(detail: impl Into<String>) -> AppError {
    AppError::unavailable("engine-unavailable", "Engine not ready", detail)
}

pub async fn create_ticket(
    State(st): State<AppState>,
    me: CurrentUser,
    ApiJson(b): ApiJson<CallTicketRequest>,
) -> AppResult<(StatusCode, Json<CallTicket>)> {
    if b.persona_id < 1 {
        return Err(AppError::field("persona_id", "Pick a persona."));
    }
    let persona = personas::get(&st.pool, me.user.id, b.persona_id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Persona {} does not exist.", b.persona_id)))?;
    st.hub.check_admission(me.user.id).map_err(admission_error)?;
    let mode = st.mode.get();
    if mode == EngineMode::Local {
        let (tags, health) = tokio::join!(st.engines.ollama.tags(), st.engines.voice.health());
        let tags = tags.map_err(|_| engine_unavailable("Ollama is not answering. Open Engines to see what is down."))?;
        if !tags.iter().any(|t| same_model(&t.name, &persona.model)) {
            return Err(engine_unavailable(format!(
                "The model {} is not pulled in Ollama. Pull it or pick another model.",
                persona.model
            )));
        }
        let health = health.map_err(|e| {
            let why = match &e {
                EngineError::Unavailable(r) | EngineError::Failed(r) | EngineError::Invalid(r) => r.clone(),
                other => other.to_string(),
            };
            tracing::warn!(url = st.engines.voice.url(), reason = %why, "voice_engine_unreachable");
            engine_unavailable(format!(
                "The voice engine at {} is not answering ({why}). Is it running and listening there?",
                st.engines.voice.url()
            ))
        })?;
        if health.state.as_deref() == Some("error") {
            return Err(engine_unavailable(
                "The voice engine could not load its models. Check its logs (docker compose logs voice-engine).",
            ));
        }
        if !(health.stt.ready && health.tts.ready) {
            return Err(engine_unavailable(
                "The voice engine is still loading its models. The first start downloads about 3 GB; try again in a minute.",
            ));
        }
    }
    let ticket = st
        .hub
        .issue_ticket(Ticket {
            user_id: me.user.id,
            session_hash: me.session_hash.clone(),
            persona_id: persona.id,
            mode,
            expires: std::time::Instant::now() + TICKET_TTL,
        })
        .map_err(admission_error)?;
    let ttl_ms = TICKET_TTL.as_millis() as u64;
    let expires_at = chrono::Utc::now() + chrono::Duration::milliseconds(ttl_ms as i64);
    Ok((
        StatusCode::CREATED,
        Json(CallTicket { ws_path: format!("/api/calls/ws?ticket={ticket}"), ticket, expires_at, ttl_ms, persona_id: persona.id, mode }),
    ))
}

pub async fn ws(
    State(st): State<AppState>,
    headers: HeaderMap,
    Params(q): Params,
    upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Response {
    match admit(&st, &headers, &q, upgrade).await {
        Ok(r) => r,
        Err(e) => e.into_response(),
    }
}

async fn admit(
    st: &AppState,
    headers: &HeaderMap,
    q: &std::collections::HashMap<String, String>,
    upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> AppResult<Response> {
    // 1. Origin: the upgrade is a GET, so the CSRF middleware skips it (cross-site WS hijacking).
    let origin_ok = headers
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|o| st.cfg.app_origins.iter().any(|a| a == o));
    if !origin_ok {
        return Ok(problem_response(
            StatusCode::FORBIDDEN,
            "forbidden",
            "Forbidden",
            Some("Cross-origin WebSocket rejected (Origin header missing or not allowed).".into()),
        ));
    }
    let Ok(upgrade) = upgrade else {
        return Err(AppError::BadRequest("Expected a WebSocket upgrade.".into()));
    };
    // 2. Session cookie.
    let unauthorized = || AppError::Unauthorized("Sign in to continue.".into());
    let token = cookie_value(headers, COOKIE_NAME).ok_or_else(unauthorized)?;
    let session_hash = token_hash(&token);
    let session = sessions::active(&st.pool, &session_hash).await?.ok_or_else(unauthorized)?;
    // 3. Ticket: consumed atomically before the 101, valid only for this session.
    let raw = q.get("ticket").map(String::as_str).unwrap_or("");
    let ticket = st
        .hub
        .take_ticket(raw, &session_hash)
        .filter(|t| t.user_id == session.user_id)
        .ok_or_else(|| AppError::Unauthorized("That call ticket is invalid or expired. Start the call again.".into()))?;
    // Persona + voice copies for the actor's RAM (a persona deleted meanwhile is a 404).
    let persona = personas::get(&st.pool, session.user_id, ticket.persona_id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Persona {} does not exist.", ticket.persona_id)))?;
    let voice = voice_spec(st, session.user_id, persona.voice_id, persona.expressiveness)
        .await?
        .ok_or_else(|| AppError::NotFound("The persona's voice does not exist.".into()))?;
    // 4. Race between ticket and upgrade: re-check one call per user + capacity, and register.
    let (entry, end_rx) = st.hub.register(session.user_id, ticket.mode, &persona.model).map_err(admission_error)?;
    let params = CallParams {
        entry: entry.clone(),
        end_rx,
        hub: st.hub.clone(),
        engines: st.engines.for_mode(ticket.mode),
        persona: PersonaCopy {
            id: persona.id,
            name: Zeroizing::new(persona.name),
            greeting: Zeroizing::new(persona.greeting),
            system_prompt: Zeroizing::new(persona.system_prompt),
            model: persona.model,
            temperature: persona.temperature,
        },
        voice,
        pool: st.pool.clone(),
        session_hash,
        limits: Limits {
            idle_ms: st.cfg.idle_ms,
            max_call_ms: st.cfg.max_call_ms,
            start_timeout_ms: st.cfg.start_timeout_ms,
            session_check_ms: st.cfg.session_check_ms,
            context_tokens: st.cfg.context_tokens,
            stt_partials: st.cfg.stt_partials,
            wipe_unloads_model: st.cfg.wipe_unloads_model,
        },
    };
    let hub_fail = st.hub.clone();
    let hub_panic = st.hub.clone();
    let id_fail = entry.call_id.clone();
    let id_panic = entry.call_id.clone();
    drop(entry);
    let res = upgrade
        .max_message_size(64 * 1024)
        .max_frame_size(64 * 1024)
        .on_failed_upgrade(move |_| hub_fail.remove(&id_fail, false))
        .on_upgrade(move |socket| async move {
            let task = tokio::spawn(actor::run(socket, params));
            if task.await.is_err() {
                tracing::error!("call actor panicked");
                hub_panic.remove(&id_panic, false);
            }
        });
    Ok(res)
}

