//! Engines: status (probes Ollama and the voice engine in parallel, 1.5 s each), runtime mode
//! switch (RAM only, for new calls), and the latency probe (one synthetic turn, one at a time).

use std::time::Instant;

use axum::body::Bytes;
use axum::extract::State;
use axum::Json;
use futures_util::StreamExt;
use zeroize::Zeroizing;

use super::auth::CurrentUser;
use super::{ApiJson, AppState};
use crate::config::EngineMode;
use crate::domain::chunker::Chunker;
use crate::domain::context::{Msg, Role};
use crate::engine::local::ComponentHealth;
use crate::engine::sim::SimVoice;
use crate::engine::{ChatReq, EngineError, LlmEvent, VoiceSpec};
use crate::error::{AppError, AppResult};
use crate::model::{
    EngineComponent, EngineStatus, LatencyProbe, ModeChange, ModeState, OllamaModel, OllamaStatus, ProbeRequest,
    VoiceEngineStatus,
};

fn component(c: Option<&ComponentHealth>, tts: bool) -> EngineComponent {
    EngineComponent {
        ready: c.is_some_and(|c| c.ready),
        model: c.and_then(|c| c.model.clone()),
        device: c.and_then(|c| c.device.clone()),
        // Reported by the voice engine (Pocket TTS: none; Chatterbox: always on).
        watermark: if tts { Some(c.and_then(|c| c.watermark).unwrap_or(false)) } else { None },
    }
}

fn reason(e: &EngineError) -> String {
    match e {
        EngineError::Unavailable(r) | EngineError::Failed(r) | EngineError::Invalid(r) => r.clone(),
        other => other.to_string(),
    }
}

/// Ollama tag names match with or without the implicit `:latest`.
pub fn same_model(a: &str, b: &str) -> bool {
    let norm = |s: &str| if s.contains(':') { s.to_string() } else { format!("{s}:latest") };
    norm(a) == norm(b)
}

pub async fn status(State(st): State<AppState>, _me: CurrentUser) -> Json<EngineStatus> {
    let o = &st.engines.ollama;
    let v = &st.engines.voice;
    let (ver, tags, health) = tokio::join!(o.version(), o.tags(), v.health());
    let checked_at = chrono::Utc::now();
    let reachable = ver.is_ok() || tags.is_ok();
    let error = if reachable { None } else { ver.as_ref().err().map(reason) };
    let models: Vec<OllamaModel> = tags
        .unwrap_or_default()
        .into_iter()
        .map(|t| OllamaModel {
            name: t.name,
            size_bytes: t.size.max(0),
            modified_at: t.modified_at.unwrap_or_else(|| checked_at.to_rfc3339()),
        })
        .collect();
    let mode = st.mode.get();
    let mut selectable: Vec<String> = models.iter().map(|m| m.name.clone()).collect();
    if mode == EngineMode::Sim {
        selectable.push("sim".into());
    }
    let ve = VoiceEngineStatus {
        url: v.url().to_string(),
        reachable: health.is_ok(),
        stt: component(health.as_ref().ok().map(|h| &h.stt), false),
        tts: component(health.as_ref().ok().map(|h| &h.tts), true),
        error: health.as_ref().err().map(reason),
    };
    Json(EngineStatus {
        mode,
        ollama: OllamaStatus { url: o.url().to_string(), reachable, version: ver.ok(), models, error },
        voice_engine: ve,
        selectable_models: selectable,
        wipe_unloads_model: st.cfg.wipe_unloads_model,
        checked_at,
    })
}

pub async fn set_mode(
    State(st): State<AppState>,
    _me: CurrentUser,
    ApiJson(b): ApiJson<ModeChange>,
) -> AppResult<Json<ModeState>> {
    let mode: EngineMode = b.mode.parse().map_err(|_| AppError::field("mode", "Use local or sim."))?;
    let changed_at = st.mode.set(mode)?;
    tracing::info!(mode = mode.as_str(), "engine_mode_changed");
    Ok(Json(ModeState { mode, changed_at }))
}

fn down(what: &str) -> AppError {
    AppError::unavailable(
        "engine-unavailable",
        "Engine not answering",
        format!("The {what} is not answering. Open Engines to see what is down."),
    )
}

pub async fn probe(State(st): State<AppState>, _me: CurrentUser, body: Bytes) -> AppResult<Json<LatencyProbe>> {
    let req: ProbeRequest = if body.iter().all(u8::is_ascii_whitespace) {
        ProbeRequest::default()
    } else {
        serde_json::from_slice::<ProbeRequest>(&body)
            .map_err(|_| AppError::field("body", "Send {} or {\"model\": \"...\"}."))?
    };
    let Ok(_guard) = st.probe.try_lock() else {
        return Err(AppError::conflict("conflict", "Probe running", "A latency probe is already running."));
    };
    let mode = st.mode.get();
    let model = match (mode, req.model.as_deref().map(str::trim)) {
        (_, Some(m)) if m.is_empty() || m.chars().count() > 200 => {
            return Err(AppError::field("model", "Use 1-200 characters."));
        }
        (EngineMode::Sim, m) => m.unwrap_or("sim").to_string(),
        (EngineMode::Local, m) => {
            let tags = st.engines.ollama.tags().await.map_err(|_| down("Ollama server"))?;
            match m {
                Some(m) if tags.iter().any(|t| same_model(&t.name, m)) => m.to_string(),
                Some(_) => return Err(AppError::field("model", "That model is not pulled in Ollama.")),
                None => tags.first().map(|t| t.name.clone()).ok_or_else(|| down("Ollama model list (no models pulled)"))?,
            }
        }
    };
    let set = st.engines.for_mode(mode);
    let voice = VoiceSpec { exaggeration: 0.5, cfg_weight: 0.5, conditioning: None, sha256: None, conditioned_by: None, cache: false, preset: None };
    let mut clip_voice = SimVoice::new("Testing one two three.", &voice, 16_000);
    let clip = clip_voice.next_chunk(clip_voice.total_samples()).unwrap_or_default();

    let t0 = Instant::now();
    set.stt.transcribe(&clip, 0).await.map_err(|_| down("speech recognizer"))?;
    drop(clip);
    let listen_ms = t0.elapsed().as_millis() as u64;

    let t1 = Instant::now();
    let chat = ChatReq {
        model: model.clone(),
        persona: String::new(),
        messages: vec![
            Msg { role: Role::System, content: Zeroizing::new("Answer in one short sentence.".into()) },
            Msg { role: Role::User, content: Zeroizing::new("Say hello to the listener.".into()) },
        ],
        temperature: 0.7,
        num_ctx: 1024,
    };
    let mut stream = set.llm.chat(chat).await.map_err(|e| match e {
        EngineError::ModelMissing => AppError::field("model", "That model is not pulled in Ollama."),
        _ => down("language model"),
    })?;
    let mut chunker = Chunker::new();
    let mut sentence: Option<Zeroizing<String>> = None;
    while let Some(ev) = stream.next().await {
        match ev.map_err(|_| down("language model"))? {
            LlmEvent::Token(t) => {
                if let Some(s) = chunker.push(&t).into_iter().next() {
                    sentence = Some(s.text);
                    break;
                }
            }
            LlmEvent::Done { .. } => break,
        }
    }
    drop(stream);
    let sentence = sentence.or_else(|| chunker.finish().map(|s| s.text)).unwrap_or_else(|| Zeroizing::new("Hello.".into()));
    let think_ms = t1.elapsed().as_millis() as u64;

    let t2 = Instant::now();
    let mut audio = set.tts.synth(&sentence, &voice).await.map_err(|_| down("speech synthesizer"))?;
    match audio.next().await {
        Some(Ok(_)) => {}
        _ => return Err(down("speech synthesizer")),
    }
    drop(audio);
    let speak_ms = t2.elapsed().as_millis() as u64;
    tracing::info!(listen_ms, think_ms, speak_ms, "latency_probe");
    Ok(Json(LatencyProbe {
        mode,
        model,
        listen_ms,
        think_ms,
        speak_ms,
        first_audio_ms: t0.elapsed().as_millis() as u64,
        measured_at: chrono::Utc::now(),
    }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn model_names_match_with_latest() {
        assert!(super::same_model("llama3.2", "llama3.2:latest"));
        assert!(super::same_model("llama3.2:3b", "llama3.2:3b"));
        assert!(!super::same_model("llama3.2:3b", "llama3.2"));
    }
}
