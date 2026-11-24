//! `local` engines: Ollama (`/api/chat` streaming, `/api/tags`, `/api/version`, unload via
//! `/api/generate {keep_alive: 0}`) and the voice-engine sidecar (`/stt`, `/tts`, `/voices/condition`,
//! `/health`). Bodies are built in zeroizing buffers and never logged; errors carry status only.

use std::collections::VecDeque;
use std::time::Duration;

use base64::Engine as _;
use bytes::Bytes;
use futures_util::{stream, StreamExt};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use super::{
    samples_to_le, zextend, zeroizing_bytes, BoxFut, BoxStream, ChatReq, Conditioning, EngineError, Llm, LlmEvent,
    LlmStream, PcmStream, Stt, Tts, UnloadOutcome, VoiceSpec,
};

// CPU-only hosts (e.g. Docker on a Mac) are slow: Whisper on CPU and Chatterbox synthesizing a
// whole sentence before streaming can take 10-20 s. Generous, but still bounded.
pub const STT_TIMEOUT: Duration = Duration::from_secs(30);
pub const TTS_FIRST_BYTE: Duration = Duration::from_secs(45);
pub const CONDITION_TIMEOUT: Duration = Duration::from_secs(30);
pub const HEALTH_TIMEOUT: Duration = Duration::from_secs(3);
/// Ollama may cold-load the model before the first byte (2-10 s on a GPU, more on CPU).
pub const CHAT_FIRST_BYTE: Duration = Duration::from_secs(60);

pub fn http_client() -> Result<reqwest::Client, EngineError> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(2))
        .pool_idle_timeout(Duration::from_secs(30))
        .build()
        .map_err(|_| EngineError::Failed("http client".into()))
}

fn conn_err(e: &reqwest::Error) -> EngineError {
    if e.is_timeout() {
        EngineError::Unavailable("timeout".into())
    } else if e.is_connect() {
        EngineError::Unavailable("connection refused".into())
    } else {
        EngineError::Unavailable("request failed".into())
    }
}

async fn with_timeout<T>(d: Duration, f: impl std::future::Future<Output = Result<T, reqwest::Error>>) -> Result<T, EngineError> {
    match tokio::time::timeout(d, f).await {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(e)) => Err(conn_err(&e)),
        Err(_) => Err(EngineError::Unavailable("timeout".into())),
    }
}

// ------------------------------------------------------------------ Ollama

pub struct Ollama {
    http: reqwest::Client,
    base: String,
}

#[derive(Serialize)]
struct ChatBody<'a> {
    model: &'a str,
    messages: Vec<ChatBodyMsg<'a>>,
    stream: bool,
    keep_alive: &'a str,
    options: ChatOptions,
}

#[derive(Serialize)]
struct ChatBodyMsg<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Serialize)]
struct ChatOptions {
    temperature: f64,
    num_ctx: usize,
}

#[derive(Deserialize)]
struct ChatChunk {
    message: Option<ChunkMsg>,
    #[serde(default)]
    done: bool,
    prompt_eval_count: Option<u64>,
    eval_count: Option<u64>,
    error: Option<serde::de::IgnoredAny>,
}

#[derive(Deserialize)]
struct ChunkMsg {
    #[serde(default)]
    content: Zeroizing<String>,
}

#[derive(Deserialize)]
pub struct Tags {
    #[serde(default)]
    pub models: Vec<TagModel>,
}

#[derive(Deserialize)]
pub struct TagModel {
    pub name: String,
    #[serde(default)]
    pub size: i64,
    pub modified_at: Option<String>,
}

#[derive(Deserialize)]
struct Version {
    version: String,
}

impl Ollama {
    pub fn new(http: reqwest::Client, base: &str) -> Self {
        Ollama { http, base: base.trim_end_matches('/').to_string() }
    }
    pub fn url(&self) -> &str {
        &self.base
    }

    pub async fn version(&self) -> Result<String, EngineError> {
        let r = with_timeout(HEALTH_TIMEOUT, self.http.get(format!("{}/api/version", self.base)).send()).await?;
        if !r.status().is_success() {
            return Err(EngineError::Unavailable(format!("HTTP {}", r.status().as_u16())));
        }
        let b = with_timeout(HEALTH_TIMEOUT, r.bytes()).await?;
        serde_json::from_slice::<Version>(&b).map(|v| v.version).map_err(|_| EngineError::Failed("bad version".into()))
    }

    pub async fn tags(&self) -> Result<Vec<TagModel>, EngineError> {
        let r = with_timeout(HEALTH_TIMEOUT, self.http.get(format!("{}/api/tags", self.base)).send()).await?;
        if !r.status().is_success() {
            return Err(EngineError::Unavailable(format!("HTTP {}", r.status().as_u16())));
        }
        let b = with_timeout(HEALTH_TIMEOUT, r.bytes()).await?;
        serde_json::from_slice::<Tags>(&b).map(|t| t.models).map_err(|_| EngineError::Failed("bad tags".into()))
    }
}

struct NdjsonState {
    body: BoxStream<Result<Bytes, reqwest::Error>>,
    line: Zeroizing<Vec<u8>>,
    pending: VecDeque<Result<LlmEvent, EngineError>>,
    finished: bool,
}

impl NdjsonState {
    fn parse_lines(&mut self) {
        while let Some(nl) = self.line.iter().position(|&b| b == b'\n') {
            let ev = {
                let raw = &self.line[..nl];
                if raw.iter().all(u8::is_ascii_whitespace) {
                    None
                } else {
                    Some(match serde_json::from_slice::<ChatChunk>(raw) {
                        Ok(c) if c.error.is_some() => Err(EngineError::Failed("ollama error".into())),
                        Ok(c) if c.done => Ok(LlmEvent::Done { prompt_tokens: c.prompt_eval_count, eval_tokens: c.eval_count }),
                        Ok(c) => Ok(LlmEvent::Token(c.message.map(|m| m.content).unwrap_or_default())),
                        Err(_) => Err(EngineError::Failed("bad stream line".into())),
                    })
                }
            };
            let mut rest = Zeroizing::new(Vec::with_capacity(self.line.capacity()));
            rest.extend_from_slice(&self.line[nl + 1..]);
            self.line = rest;
            if let Some(ev) = ev {
                if matches!(ev, Ok(LlmEvent::Done { .. }) | Err(_)) {
                    self.finished = true;
                }
                self.pending.push_back(ev);
                if self.finished {
                    return;
                }
            }
        }
    }
}

impl Llm for Ollama {
    fn chat(&self, req: ChatReq) -> BoxFut<'_, Result<LlmStream, EngineError>> {
        Box::pin(async move {
            let body = ChatBody {
                model: &req.model,
                messages: req.messages.iter().map(|m| ChatBodyMsg { role: m.role.as_str(), content: &m.content }).collect(),
                stream: true,
                keep_alive: "5m",
                options: ChatOptions { temperature: req.temperature, num_ctx: req.num_ctx },
            };
            let json = serde_json::to_vec(&body).map_err(|_| EngineError::Failed("encode".into()))?;
            drop(body);
            drop(req); // zeroizes the message copies
            let resp = with_timeout(
                CHAT_FIRST_BYTE,
                self.http
                    .post(format!("{}/api/chat", self.base))
                    .header(reqwest::header::CONTENT_TYPE, "application/json")
                    .body(zeroizing_bytes(json))
                    .send(),
            )
            .await?;
            match resp.status().as_u16() {
                200..=299 => {}
                404 => return Err(EngineError::ModelMissing),
                s => return Err(EngineError::Failed(format!("HTTP {s}"))),
            }
            let st = NdjsonState {
                body: Box::pin(resp.bytes_stream()),
                line: Zeroizing::new(Vec::with_capacity(16 * 1024)),
                pending: VecDeque::new(),
                finished: false,
            };
            let s = stream::unfold(st, |mut st| async move {
                loop {
                    if let Some(ev) = st.pending.pop_front() {
                        return Some((ev, st));
                    }
                    if st.finished {
                        return None;
                    }
                    match st.body.next().await {
                        Some(Ok(chunk)) => {
                            zextend(&mut st.line, &chunk);
                            if st.line.len() > 1024 * 1024 {
                                st.finished = true;
                                return Some((Err(EngineError::Failed("line too long".into())), st));
                            }
                            st.parse_lines();
                        }
                        Some(Err(_)) => {
                            st.finished = true;
                            return Some((Err(EngineError::Unavailable("stream broke".into())), st));
                        }
                        None => {
                            st.finished = true;
                            return Some((Err(EngineError::Failed("stream ended early".into())), st));
                        }
                    }
                }
            });
            Ok(Box::pin(s) as LlmStream)
        })
    }

    fn preload<'a>(&'a self, model: &'a str) -> BoxFut<'a, ()> {
        // Ollama loads a model when /api/generate gets no prompt. Done at call open, while the
        // greeting plays, so the first reply does not pay the load (the wipe unloads it again).
        Box::pin(async move {
            let body = serde_json::json!({ "model": model, "keep_alive": "5m" });
            let send = self.http.post(format!("{}/api/generate", self.base)).json_body(&body).send();
            let _ = tokio::time::timeout(CHAT_FIRST_BYTE, send).await;
        })
    }

    fn unload<'a>(&'a self, model: &'a str) -> BoxFut<'a, UnloadOutcome> {
        Box::pin(async move {
            let body = serde_json::json!({ "model": model, "keep_alive": 0 });
            let send = self.http.post(format!("{}/api/generate", self.base)).json_body(&body).send();
            match send.await {
                Ok(r) if r.status().is_success() => UnloadOutcome::Unloaded,
                _ => UnloadOutcome::NotSupported,
            }
        })
    }
}

trait JsonBody {
    fn json_body(self, v: &serde_json::Value) -> Self;
}

impl JsonBody for reqwest::RequestBuilder {
    fn json_body(self, v: &serde_json::Value) -> Self {
        self.header(reqwest::header::CONTENT_TYPE, "application/json").body(v.to_string())
    }
}

// ------------------------------------------------------------------ voice-engine

pub struct VoiceEngine {
    http: reqwest::Client,
    base: String,
}

#[derive(Deserialize)]
struct SttResp {
    text: Zeroizing<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct ComponentHealth {
    #[serde(default)]
    pub ready: bool,
    pub model: Option<String>,
    pub device: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub watermark: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct VoiceHealth {
    #[serde(default)]
    pub stt: ComponentHealth,
    #[serde(default)]
    pub tts: ComponentHealth,
    /// Warm-up progress: idle | loading | ready | error (absent from older voice-engines).
    #[serde(default)]
    pub state: Option<String>,
    /// Exception type name when warm-up failed (never a message).
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Serialize)]
struct TtsBody<'a> {
    text: &'a str,
    exaggeration: f64,
    cfg_weight: f64,
    voice: Option<TtsVoice>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    cache: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    preset: Option<&'a str>,
}

#[derive(Serialize)]
struct TtsVoice {
    sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    conditioning_b64: Option<String>,
}

impl VoiceEngine {
    pub fn new(http: reqwest::Client, base: &str) -> Self {
        VoiceEngine { http, base: base.trim_end_matches('/').to_string() }
    }
    pub fn url(&self) -> &str {
        &self.base
    }

    pub async fn health(&self) -> Result<VoiceHealth, EngineError> {
        let r = with_timeout(HEALTH_TIMEOUT, self.http.get(format!("{}/health", self.base)).send()).await?;
        if !r.status().is_success() {
            return Err(EngineError::Unavailable(format!("HTTP {}", r.status().as_u16())));
        }
        let b = with_timeout(HEALTH_TIMEOUT, r.bytes()).await?;
        serde_json::from_slice(&b).map_err(|_| EngineError::Failed("bad health".into()))
    }

    async fn tts_request(&self, text: &str, voice: &VoiceSpec, with_blob: bool) -> Result<reqwest::Response, EngineError> {
        // A `sim` fingerprint cannot drive Chatterbox: use the default voice with these params.
        let tv = match (&voice.sha256, voice.conditioned_by.as_deref()) {
            (Some(sha), Some("chatterbox")) => Some(TtsVoice {
                sha256: hex::encode(sha),
                conditioning_b64: if with_blob {
                    voice.conditioning.as_ref().map(|b| base64::engine::general_purpose::STANDARD.encode(b.as_slice()))
                } else {
                    None
                },
            }),
            _ => None,
        };
        let body = TtsBody { text, exaggeration: voice.exaggeration, cfg_weight: voice.cfg_weight, voice: tv, cache: voice.cache, preset: voice.preset.as_deref() };
        let json = Zeroizing::new(serde_json::to_vec(&body).map_err(|_| EngineError::Failed("encode".into()))?);
        drop(body);
        with_timeout(
            TTS_FIRST_BYTE,
            self.http
                .post(format!("{}/tts", self.base))
                .header(reqwest::header::CONTENT_TYPE, "application/json")
                .body(zeroizing_bytes(json.to_vec()))
                .send(),
        )
        .await
    }
}

impl Stt for VoiceEngine {
    fn transcribe<'a>(&'a self, pcm: &'a [i16], _index: usize) -> BoxFut<'a, Result<Zeroizing<String>, EngineError>> {
        Box::pin(async move {
            let bytes = samples_to_le(pcm);
            let r = with_timeout(
                STT_TIMEOUT,
                self.http
                    .post(format!("{}/stt", self.base))
                    .header(reqwest::header::CONTENT_TYPE, "application/octet-stream")
                    .body(zeroizing_bytes(bytes.to_vec()))
                    .send(),
            )
            .await?;
            drop(bytes);
            if !r.status().is_success() {
                return Err(EngineError::Failed(format!("HTTP {}", r.status().as_u16())));
            }
            let b = with_timeout(STT_TIMEOUT, r.bytes()).await?;
            serde_json::from_slice::<SttResp>(&b).map(|s| s.text).map_err(|_| EngineError::Failed("bad stt".into()))
        })
    }
}

impl Tts for VoiceEngine {
    fn synth<'a>(&'a self, text: &'a str, voice: &'a VoiceSpec) -> BoxFut<'a, Result<PcmStream, EngineError>> {
        Box::pin(async move {
            let mut r = self.tts_request(text, voice, false).await?;
            if r.status().as_u16() == 409 && voice.conditioning.is_some() {
                r = self.tts_request(text, voice, true).await?;
            }
            if !r.status().is_success() {
                return Err(EngineError::Failed(format!("HTTP {}", r.status().as_u16())));
            }
            let body: BoxStream<Result<Bytes, reqwest::Error>> = Box::pin(r.bytes_stream());
            let s = stream::unfold((body, None::<u8>), |(mut body, carry)| async move {
                match body.next().await {
                    Some(Ok(chunk)) => {
                        let mut out = Zeroizing::new(Vec::with_capacity(chunk.len() / 2 + 1));
                        let mut i = 0;
                        let mut carry = carry;
                        if let (Some(lo), Some(&hi)) = (carry, chunk.first()) {
                            out.push(i16::from_le_bytes([lo, hi]));
                            i = 1;
                            carry = None;
                        }
                        let rest = &chunk[i..];
                        let pairs = rest.chunks_exact(2);
                        let rem = pairs.remainder().first().copied();
                        out.extend(pairs.map(|c| i16::from_le_bytes([c[0], c[1]])));
                        Some((Ok(out), (body, rem.or(carry))))
                    }
                    Some(Err(_)) => Some((Err(EngineError::Unavailable("tts stream broke".into())), (body, None))),
                    None => None,
                }
            })
            .filter(|r| std::future::ready(!matches!(r, Ok(v) if v.is_empty())));
            Ok(Box::pin(s) as PcmStream)
        })
    }

    fn condition<'a>(&'a self, clip: &'a [u8]) -> BoxFut<'a, Result<Conditioning, EngineError>> {
        Box::pin(async move {
            let r = with_timeout(
                CONDITION_TIMEOUT,
                self.http
                    .post(format!("{}/voices/condition", self.base))
                    .header(reqwest::header::CONTENT_TYPE, "application/octet-stream")
                    .body(zeroizing_bytes(clip.to_vec()))
                    .send(),
            )
            .await?;
            match r.status().as_u16() {
                200..=299 => {}
                422 => return Err(EngineError::Invalid("clip rejected".into())),
                s => return Err(EngineError::Failed(format!("HTTP {s}"))),
            }
            let sha_hdr = r.headers().get("x-sha256").and_then(|v| v.to_str().ok()).map(str::to_string);
            let b = with_timeout(CONDITION_TIMEOUT, r.bytes()).await?;
            if b.is_empty() || b.len() > 2 * 1024 * 1024 {
                return Err(EngineError::Failed("bad conditioning size".into()));
            }
            let blob = Zeroizing::new(b.to_vec());
            let computed: [u8; 32] = sha2::Sha256::digest_bytes(&blob);
            if let Some(h) = sha_hdr {
                if hex::decode(h).ok().as_deref() != Some(&computed[..]) {
                    return Err(EngineError::Failed("conditioning hash mismatch".into()));
                }
            }
            Ok(Conditioning { blob, sha256: computed, by: "chatterbox" })
        })
    }
}

trait DigestBytes {
    fn digest_bytes(data: &[u8]) -> [u8; 32];
}

impl DigestBytes for sha2::Sha256 {
    fn digest_bytes(data: &[u8]) -> [u8; 32] {
        use sha2::Digest;
        sha2::Sha256::digest(data).into()
    }
}
