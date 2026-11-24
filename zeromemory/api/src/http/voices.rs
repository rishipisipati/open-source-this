//! Voices: list, clone from an upload, rename, delete, preview. The uploaded clip is streamed into
//! a `Zeroizing` buffer capped at 10 MB, sniffed, demuxed for its duration, conditioned (voice
//! engine in local mode, a fingerprint in sim), then dropped (zeroized). It never touches disk.

use std::sync::Arc;

use axum::extract::multipart::MultipartRejection;
use axum::extract::{Multipart, Path, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use futures_util::StreamExt;
use zeroize::Zeroizing;

use super::auth::CurrentUser;
use super::{path_id, ApiJson, AppState, Params};
use crate::domain::clip::{self, MAX_CLIP_BYTES, MAX_CLIP_MS, MIN_CLIP_MS};
use crate::domain::voice::{default_clone_name, effective_exaggeration, PREVIEW_TEXT};
use crate::engine::{zextend, EngineError, VoiceSpec, OUT_RATE};
use crate::error::{AppError, AppResult};
use crate::model::{Items, Voice, VoiceParams, VoiceRename};
use crate::store::voices::{self, NewClone, VoiceRow};

fn to_dto(r: VoiceRow) -> Voice {
    Voice {
        id: r.id,
        name: r.name,
        kind: r.kind,
        params: VoiceParams { exaggeration: r.exaggeration, cfg_weight: r.cfg_weight },
        conditioned_by: r.conditioned_by,
        clip_duration_ms: r.clip_duration_ms,
        is_fallback: r.is_fallback,
        persona_count: r.persona_count,
        created_at: r.created_at,
    }
}

fn voice_name(v: &str) -> AppResult<String> {
    let t = v.trim();
    let n = t.chars().count();
    if !(1..=60).contains(&n) || t.contains('\0') {
        return Err(AppError::field("name", "Use 1-60 characters."));
    }
    Ok(t.to_string())
}

fn engine_down(_e: &EngineError) -> AppError {
    AppError::unavailable(
        "engine-unavailable",
        "Voice engine not answering",
        "The voice engine is not answering. Open Engines to see what is down.",
    )
}

pub async fn list(State(st): State<AppState>, me: CurrentUser) -> AppResult<Json<Items<Voice>>> {
    let rows = voices::list(&st.pool, me.user.id).await?;
    Ok(Json(Items { items: rows.into_iter().map(to_dto).collect() }))
}

fn too_large() -> AppError {
    AppError::PayloadTooLarge("That file is larger than the 10 MB limit.".into())
}

pub async fn create(
    State(st): State<AppState>,
    me: CurrentUser,
    mp: Result<Multipart, MultipartRejection>,
) -> AppResult<(StatusCode, Json<Voice>)> {
    if !st.cfg.voice_cloning {
        return Err(AppError::conflict(
            "cloning-disabled",
            "Voice cloning is off",
            "Voice cloning is turned off in this version. Pick one of the built-in voices.",
        ));
    }
    let mut mp = mp.map_err(|_| AppError::field("file", "Send the clip as multipart/form-data with a `file` field."))?;
    if voices::count_clones(&st.pool, me.user.id).await? >= voices::MAX_CLONES {
        return Err(AppError::conflict(
            "limit-reached",
            "Voice limit reached",
            format!("You can keep up to {} cloned voices. Delete one first.", voices::MAX_CLONES),
        ));
    }
    let mut clip_buf: Option<Zeroizing<Vec<u8>>> = None;
    let mut name: Option<String> = None;
    loop {
        let field = match mp.next_field().await {
            Ok(Some(f)) => f,
            Ok(None) => break,
            Err(e) if e.status() == StatusCode::PAYLOAD_TOO_LARGE => return Err(too_large()),
            Err(_) => return Err(AppError::field("file", "The upload was cut off. Try again.")),
        };
        match field.name() {
            Some("file") if clip_buf.is_none() => {
                let mut buf = Zeroizing::new(Vec::with_capacity(256 * 1024));
                let mut field = field;
                while let Some(chunk) = field.next().await {
                    let chunk = match chunk {
                        Ok(c) => c,
                        Err(e) if e.status() == StatusCode::PAYLOAD_TOO_LARGE => return Err(too_large()),
                        Err(_) => return Err(AppError::field("file", "The upload was cut off. Try again.")),
                    };
                    if buf.len() + chunk.len() > MAX_CLIP_BYTES {
                        return Err(too_large());
                    }
                    zextend(&mut buf, &chunk);
                }
                clip_buf = Some(buf);
            }
            Some("name") => {
                let mut field = field;
                let mut raw = Vec::new();
                while let Some(Ok(chunk)) = field.next().await {
                    raw.extend_from_slice(&chunk);
                    if raw.len() > 1024 {
                        return Err(AppError::field("name", "Use 1-60 characters."));
                    }
                }
                let s = String::from_utf8(raw).map_err(|_| AppError::field("name", "Use 1-60 characters."))?;
                if !s.trim().is_empty() {
                    name = Some(voice_name(&s)?);
                }
            }
            _ => {
                let mut field = field;
                while let Some(Ok(_)) = field.next().await {}
            }
        }
    }
    let clip = clip_buf.ok_or_else(|| AppError::field("file", "Choose an audio file."))?;
    let kind = clip::sniff(&clip).ok_or(AppError::UnsupportedAudio)?;
    let clip = Arc::new(clip);
    let for_demux = clip.clone();
    let duration = tokio::task::spawn_blocking(move || clip::duration_ms(for_demux, kind))
        .await
        .map_err(AppError::internal)?
        .ok_or_else(|| AppError::field("file", "We could not read that audio. Try another file."))?;
    if !(MIN_CLIP_MS..=MAX_CLIP_MS).contains(&duration) {
        return Err(AppError::field(
            "file",
            format!("The clip is {:.1} s long. Use 5 to 60 seconds.", duration as f64 / 1000.0),
        ));
    }
    let mode = st.mode.get();
    let cond = st.engines.for_mode(mode).tts.condition(&clip).await;
    drop(clip); // last reference: the clip is zeroized here
    let cond = match cond {
        Ok(c) => c,
        Err(EngineError::Invalid(_)) => {
            return Err(AppError::field("file", "The voice engine could not use that clip. Try a cleaner recording."))
        }
        Err(e) => return Err(engine_down(&e)),
    };
    let name = match name {
        Some(n) => n,
        None => default_clone_name(&voices::clone_names(&st.pool, me.user.id).await?),
    };
    let nc = NewClone {
        name: &name,
        conditioning: &cond.blob,
        sha256: &cond.sha256,
        conditioned_by: cond.by,
        clip_duration_ms: duration as i32,
    };
    let id = voices::insert_clone(&st.pool, me.user.id, &nc).await?;
    tracing::info!(conditioned_by = cond.by, "voice_cloned");
    crate::prewarm::kick(st.clone());
    let row = voices::get(&st.pool, me.user.id, id).await?.ok_or_else(|| AppError::internal("voice vanished"))?;
    Ok((StatusCode::CREATED, Json(to_dto(row))))
}

fn builtin_conflict() -> AppError {
    AppError::conflict("builtin-voice", "Built-in voice", "Built-in presets cannot be renamed or deleted.")
}

pub async fn rename(
    State(st): State<AppState>,
    me: CurrentUser,
    Path(raw): Path<String>,
    ApiJson(b): ApiJson<VoiceRename>,
) -> AppResult<Json<Voice>> {
    let id = path_id(&raw, "Voice")?;
    let v = voices::get(&st.pool, me.user.id, id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Voice {id} does not exist.")))?;
    if v.kind == "builtin" {
        return Err(builtin_conflict());
    }
    let name = voice_name(&b.name)?;
    if !voices::rename(&st.pool, me.user.id, id, &name).await? {
        return Err(AppError::NotFound(format!("Voice {id} does not exist.")));
    }
    let row = voices::get(&st.pool, me.user.id, id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Voice {id} does not exist.")))?;
    Ok(Json(to_dto(row)))
}

pub async fn delete(State(st): State<AppState>, me: CurrentUser, Path(raw): Path<String>) -> AppResult<StatusCode> {
    let id = path_id(&raw, "Voice")?;
    let v = voices::get(&st.pool, me.user.id, id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Voice {id} does not exist.")))?;
    if v.kind == "builtin" {
        return Err(builtin_conflict());
    }
    let mut tx = st.pool.begin().await?;
    let deleted = voices::delete_clone(&mut tx, me.user.id, id).await?;
    tx.commit().await?;
    if !deleted {
        return Err(AppError::NotFound(format!("Voice {id} does not exist.")));
    }
    tracing::info!("voice_deleted");
    Ok(StatusCode::NO_CONTENT)
}

/// Load a voice for TTS (blob copied into a zeroizing buffer at once).
pub async fn voice_spec(st: &AppState, owner: i64, id: i64, expressiveness: f64) -> AppResult<Option<VoiceSpec>> {
    let Some(row) = voices::spec(&st.pool, owner, id).await? else { return Ok(None) };
    let sha256 = row.conditioning_sha256.as_deref().and_then(|h| <[u8; 32]>::try_from(h).ok());
    Ok(Some(VoiceSpec {
        exaggeration: effective_exaggeration(row.exaggeration, expressiveness),
        cfg_weight: row.cfg_weight,
        conditioning: row.conditioning.map(|b| Arc::new(Zeroizing::new(b))),
        sha256,
        conditioned_by: row.conditioned_by,
        cache: false,
        preset: (row.kind == "builtin").then_some(row.name),
    }))
}

pub async fn preview(
    State(st): State<AppState>,
    me: CurrentUser,
    Path(raw): Path<String>,
    Params(q): Params,
) -> AppResult<Response> {
    let id = path_id(&raw, "Voice")?;
    let expressiveness = match q.get("expressiveness") {
        None => 0.5,
        Some(v) => v
            .parse::<f64>()
            .ok()
            .filter(|x| x.is_finite() && (0.0..=1.0).contains(x))
            .ok_or_else(|| AppError::field("expressiveness", "Use a number from 0 to 1."))?,
    };
    let mut spec = voice_spec(&st, me.user.id, id, expressiveness)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Voice {id} does not exist.")))?;
    spec.cache = true; // the fixed preview phrase: rendered at boot, served from the engine's cache
    let mode = st.mode.get();
    let tts = st.engines.for_mode(mode).tts;
    let mut stream = tts.synth(PREVIEW_TEXT, &spec).await.map_err(|e| engine_down(&e))?;
    let mut samples: Zeroizing<Vec<i16>> = Zeroizing::new(Vec::with_capacity(OUT_RATE * 3));
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| engine_down(&e))?;
        if samples.len() + chunk.len() > OUT_RATE * 20 {
            break;
        }
        if samples.len() + chunk.len() > samples.capacity() {
            let mut grown = Zeroizing::new(Vec::with_capacity(samples.capacity() * 2 + chunk.len()));
            grown.extend_from_slice(&samples);
            samples = grown;
        }
        samples.extend_from_slice(&chunk);
    }
    let wav = clip::wav_bytes(&samples, OUT_RATE as u32);
    let mut res = (StatusCode::OK, wav).into_response();
    res.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("audio/wav"));
    res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(res)
}
