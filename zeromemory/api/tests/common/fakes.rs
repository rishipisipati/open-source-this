//! A fake Ollama + voice-engine on a random local port (G5 and local-mode tests). It records
//! unload requests (`POST /api/generate {model, keep_alive}`) and can be told to fail.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub const MODEL: &str = "llama3.2:3b";
pub const REPLY: &str = "Fake model reply here. It has two sentences.";

#[derive(Clone, Default)]
pub struct FakeState {
    pub unloads: Arc<Mutex<Vec<(String, i64)>>>,
    pub chats: Arc<AtomicUsize>,
    pub fail_chat: Arc<AtomicBool>,
    pub fail_unload: Arc<AtomicBool>,
    /// Voice-engine /health reports models still loading (warm-up in progress).
    pub warming: Arc<AtomicBool>,
    /// Every /tts request: (cache flag, text).
    pub tts_calls: Arc<Mutex<Vec<(bool, String)>>>,
}

impl FakeState {
    pub fn unloads(&self) -> Vec<(String, i64)> {
        self.unloads.lock().map(|v| v.clone()).unwrap_or_default()
    }
}

pub struct Fake {
    pub url: String,
    pub state: FakeState,
}

async fn chat(State(s): State<FakeState>) -> Response {
    s.chats.fetch_add(1, Ordering::SeqCst);
    if s.fail_chat.load(Ordering::SeqCst) {
        return (StatusCode::INTERNAL_SERVER_ERROR, "{\"error\":\"boom\"}").into_response();
    }
    let mut out = String::new();
    for w in REPLY.split_inclusive(' ') {
        out.push_str(&json!({"model": MODEL, "message": {"role": "assistant", "content": w}, "done": false}).to_string());
        out.push('\n');
    }
    out.push_str(&json!({"model": MODEL, "done": true, "prompt_eval_count": 42, "eval_count": 10}).to_string());
    out.push('\n');
    ([(header::CONTENT_TYPE, "application/x-ndjson")], out).into_response()
}

async fn generate(State(s): State<FakeState>, Json(v): Json<Value>) -> Response {
    let model = v["model"].as_str().unwrap_or("").to_string();
    // A preload sends keep_alive "5m" (a string); only numeric keep_alive (the unload) is recorded.
    let Some(keep) = v["keep_alive"].as_i64() else {
        return Json(json!({"done": true})).into_response();
    };
    if let Ok(mut u) = s.unloads.lock() {
        u.push((model, keep));
    }
    if s.fail_unload.load(Ordering::SeqCst) {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    Json(json!({"done": true})).into_response()
}

async fn tts(State(s): State<FakeState>, body: Bytes) -> Response {
    if let Ok(v) = serde_json::from_slice::<Value>(&body) {
        let cache = v["cache"].as_bool().unwrap_or(false);
        let text = v["text"].as_str().unwrap_or("").to_string();
        if let Ok(mut calls) = s.tts_calls.lock() {
            calls.push((cache, text));
        }
    }
    let samples: Vec<u8> = (0..4800i32).flat_map(|i| (((i % 48) - 24) as i16 * 200).to_le_bytes()).collect();
    ([(header::CONTENT_TYPE, "application/octet-stream")], Body::from(samples)).into_response()
}

async fn condition(_body: Bytes) -> Response {
    let blob = b"fake-chatterbox-conditionals".to_vec();
    let sha = hex::encode(Sha256::digest(&blob));
    ([("x-sha256", sha), ("x-clip-duration-ms", "6000".to_string())], blob).into_response()
}

async fn health(State(s): State<FakeState>) -> Json<Value> {
    let ready = !s.warming.load(Ordering::SeqCst);
    Json(json!({
        "state": if ready { "ready" } else { "loading" },
        "error": null,
        "stt": {"ready": ready, "model": "small", "device": "cpu"},
        "tts": {"ready": ready, "model": "chatterbox", "device": "cpu", "watermark": true},
        "version": "fake"
    }))
}

pub async fn start() -> Fake {
    let state = FakeState::default();
    let app = Router::new()
        .route("/api/version", get(|| async { Json(json!({"version": "0.0.0-fake"})) }))
        .route(
            "/api/tags",
            get(|| async { Json(json!({"models": [{"name": MODEL, "size": 2_019_393_189u64, "modified_at": "2026-11-01T00:00:00Z"}]})) }),
        )
        .route("/api/chat", post(chat))
        .route("/api/generate", post(generate))
        .route("/health", get(health))
        .route("/stt", post(|_b: Bytes| async { Json(json!({"text": "fake transcript", "language": "en", "duration_ms": 1000, "proc_ms": 5})) }))
        .route("/tts", post(tts))
        .route("/voices/condition", post(condition))
        .with_state(state.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind fake");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    Fake { url: format!("http://{addr}"), state }
}
