//! Engines behind object-safe traits (boxed futures and streams): `Stt`, `Llm`, `Tts`.
//! `sim` is deterministic and model-free; `local` talks to Ollama and the voice-engine sidecar.
//! A call picks its `EngineSet` at ticket time and keeps it if the mode is switched mid-call.
//! Clients never log request or response bodies; errors carry status codes and fixed text only.

pub mod local;
pub mod sim;

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use futures_util::Stream;
use zeroize::{Zeroize, Zeroizing};

use crate::config::{Config, EngineMode};
use crate::domain::context::Msg;

pub type BoxFut<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
pub type BoxStream<T> = Pin<Box<dyn Stream<Item = T> + Send + 'static>>;

/// Agent audio sample rate (Chatterbox native).
pub const OUT_RATE: usize = 24_000;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EngineError {
    #[error("engine unavailable: {0}")]
    Unavailable(String),
    #[error("model is not pulled")]
    ModelMissing,
    #[error("voice not loaded")]
    VoiceNotLoaded,
    #[error("rejected input: {0}")]
    Invalid(String),
    #[error("engine failed: {0}")]
    Failed(String),
}

pub struct ChatReq {
    pub model: String,
    /// Persona name: selects the sim script; ignored by Ollama.
    pub persona: String,
    pub messages: Vec<Msg>,
    pub temperature: f64,
    pub num_ctx: usize,
}

pub enum LlmEvent {
    Token(Zeroizing<String>),
    Done { prompt_tokens: Option<u64>, eval_tokens: Option<u64> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnloadOutcome {
    Unloaded,
    NotSupported,
}

/// What TTS needs to speak in a voice. The blob copy lives in the call actor and is zeroized
/// when the last reference drops (after W2 has awaited every task).
#[derive(Clone)]
pub struct VoiceSpec {
    pub exaggeration: f64,
    pub cfg_weight: f64,
    pub conditioning: Option<Arc<Zeroizing<Vec<u8>>>>,
    pub sha256: Option<[u8; 32]>,
    /// chatterbox | sim | None (preset).
    pub conditioned_by: Option<String>,
    /// Ask the voice engine to keep this render on disk. ONLY for configuration audio (the fixed
    /// preview phrase, persona greetings); never set for anything said in a call.
    pub cache: bool,
    /// Built-in voice name (Hushed, Warm, ...): the voice engine maps it to a catalog voice.
    pub preset: Option<String>,
}

pub struct Conditioning {
    pub blob: Zeroizing<Vec<u8>>,
    pub sha256: [u8; 32],
    pub by: &'static str,
}

pub type PcmStream = BoxStream<Result<Zeroizing<Vec<i16>>, EngineError>>;
pub type LlmStream = BoxStream<Result<LlmEvent, EngineError>>;

pub trait Stt: Send + Sync {
    /// `index` = 0-based user utterance number in this call (sim picks its phrase by it).
    fn transcribe<'a>(&'a self, pcm: &'a [i16], index: usize) -> BoxFut<'a, Result<Zeroizing<String>, EngineError>>;
}

pub trait Llm: Send + Sync {
    fn chat(&self, req: ChatReq) -> BoxFut<'_, Result<LlmStream, EngineError>>;
    fn unload<'a>(&'a self, model: &'a str) -> BoxFut<'a, UnloadOutcome>;
    /// Load the model ahead of the first reply (no prompt, no content). Default: nothing to load.
    fn preload<'a>(&'a self, _model: &'a str) -> BoxFut<'a, ()> {
        Box::pin(async {})
    }
}

pub trait Tts: Send + Sync {
    fn synth<'a>(&'a self, text: &'a str, voice: &'a VoiceSpec) -> BoxFut<'a, Result<PcmStream, EngineError>>;
    fn condition<'a>(&'a self, clip: &'a [u8]) -> BoxFut<'a, Result<Conditioning, EngineError>>;
}

#[derive(Clone)]
pub struct EngineSet {
    pub mode: EngineMode,
    pub stt: Arc<dyn Stt>,
    pub llm: Arc<dyn Llm>,
    pub tts: Arc<dyn Tts>,
}

pub struct Engines {
    pub sim: EngineSet,
    pub local: EngineSet,
    pub ollama: Arc<local::Ollama>,
    pub voice: Arc<local::VoiceEngine>,
}

impl Engines {
    pub fn new(cfg: &Config) -> Result<Self, EngineError> {
        let http = local::http_client()?;
        let ollama = Arc::new(local::Ollama::new(http.clone(), &cfg.ollama_url));
        let voice = Arc::new(local::VoiceEngine::new(http, &cfg.voice_engine_url));
        let sim = Arc::new(sim::Sim::new(cfg.sim_delays));
        Ok(Engines {
            sim: EngineSet { mode: EngineMode::Sim, stt: sim.clone(), llm: sim.clone(), tts: sim },
            local: EngineSet { mode: EngineMode::Local, stt: voice.clone(), llm: ollama.clone(), tts: voice.clone() },
            ollama,
            voice,
        })
    }
    pub fn for_mode(&self, mode: EngineMode) -> EngineSet {
        match mode {
            EngineMode::Sim => self.sim.clone(),
            EngineMode::Local => self.local.clone(),
        }
    }
}

/// Owner for `bytes::Bytes` that zeroizes its buffer when the last `Bytes` handle drops, so request
/// bodies we hand to hyper (audio, prompts) are zeroed after sending instead of just freed.
pub struct ZeroOnDrop(pub Vec<u8>);

impl AsRef<[u8]> for ZeroOnDrop {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

impl Drop for ZeroOnDrop {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

pub fn zeroizing_bytes(v: Vec<u8>) -> bytes::Bytes {
    bytes::Bytes::from_owner(ZeroOnDrop(v))
}

/// Samples -> PCM16 LE bytes in a zeroizing buffer of exact size.
pub fn samples_to_le(samples: &[i16]) -> Zeroizing<Vec<u8>> {
    let mut v = Zeroizing::new(Vec::with_capacity(samples.len() * 2));
    for s in samples {
        v.extend_from_slice(&s.to_le_bytes());
    }
    v
}

/// Extend a zeroizing byte buffer without leaking the old allocation on growth.
pub fn zextend(buf: &mut Zeroizing<Vec<u8>>, data: &[u8]) {
    if buf.len() + data.len() > buf.capacity() {
        let mut grown = Zeroizing::new(Vec::with_capacity((buf.capacity() * 2).max(buf.len() + data.len())));
        grown.extend_from_slice(buf);
        grown.extend_from_slice(data);
        *buf = grown;
    } else {
        buf.extend_from_slice(data);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_on_drop_and_helpers() {
        let b = zeroizing_bytes(vec![1, 2, 3]);
        assert_eq!(&b[..], &[1, 2, 3]);
        assert_eq!(samples_to_le(&[1, -1]).as_slice(), &[1, 0, 0xff, 0xff]);
        let mut z = Zeroizing::new(Vec::with_capacity(2));
        zextend(&mut z, &[1, 2, 3, 4]);
        assert_eq!(z.as_slice(), &[1, 2, 3, 4]);
    }
}
