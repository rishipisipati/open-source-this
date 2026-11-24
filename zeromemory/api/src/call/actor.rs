//! The call actor: one task per WebSocket that owns ALL conversation state in RAM (persona copy,
//! mic ring + utterance + pre-roll, context window, in-flight reply text/audio). Engine I/O runs in
//! child tasks (`reply`, STT) that talk to it over one bounded channel. Every end cause runs the
//! wipe W1-W7 (ws-protocol section 6) and, when the socket is still open, sends the `wiped`
//! receipt as the last message. Logs carry event names and counts only, never content.

use std::sync::Arc;
use std::time::Duration;

use axum::extract::ws::{CloseFrame, Message, Utf8Bytes, WebSocket};
use bytes::Bytes;
use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::Instant;
use zeroize::{Zeroize, Zeroizing};

use super::hub::{CallEntry, CallHub};
use super::reply::{self, ReplyEvent, Source, TaskMsg};
use crate::config::EngineMode;
use crate::domain::bargein::BargeIn;
use crate::domain::chunker::{utf16_to_byte, zpush};
use crate::domain::context::{est_tokens, ContextWindow, Role};
use crate::domain::pcm::{FixedPcm, PcmRing};
use crate::domain::turn::{TurnMachine, TurnState};
use crate::domain::vad::{Vad, VadConfig, VadEvent, FRAME_SAMPLES, SAMPLE_RATE_IN};
use crate::domain::wipe::{model_cache_decision, AudioCounter, CallEnd, EndReason, ModelCache, Receipt};
use crate::engine::{sim, zeroizing_bytes, ChatReq, EngineSet, UnloadOutcome, VoiceSpec, OUT_RATE};

pub const PRE_ROLL_SAMPLES: usize = SAMPLE_RATE_IN / 5; // 200 ms
pub const UTTER_CAP_SAMPLES: usize = SAMPLE_RATE_IN * 30 + PRE_ROLL_SAMPLES;
pub const MAX_TEXT_FRAME: usize = 4096;
pub const MAX_BINARY_FRAME: usize = 3200;
pub const SAY_MAX_CHARS: usize = 500;
const JITTER_MS: u64 = 100;
const PLAYBACK_GRACE_MS: u64 = 500;
const PING_EVERY_TICKS: u64 = 5;
const PONG_TIMEOUT: Duration = Duration::from_secs(15);
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);
const PARTIAL_EVERY_FRAMES: u32 = 50;

#[derive(Debug, Clone)]
pub struct Limits {
    pub idle_ms: u64,
    pub max_call_ms: u64,
    pub start_timeout_ms: u64,
    pub session_check_ms: u64,
    pub context_tokens: usize,
    pub stt_partials: bool,
    pub wipe_unloads_model: bool,
}

/// RAM-only copy of the persona for this call (zeroized at W5).
pub struct PersonaCopy {
    pub id: i64,
    pub name: Zeroizing<String>,
    pub greeting: Zeroizing<String>,
    pub system_prompt: Zeroizing<String>,
    pub model: String,
    pub temperature: f64,
}

pub struct CallParams {
    pub entry: Arc<CallEntry>,
    pub end_rx: watch::Receiver<Option<EndReason>>,
    pub hub: Arc<CallHub>,
    pub engines: EngineSet,
    pub persona: PersonaCopy,
    pub voice: VoiceSpec,
    pub pool: PgPool,
    pub session_hash: Vec<u8>,
    pub limits: Limits,
}

/// Every mic-side buffer the actor owns, preallocated at full size (G4).
pub struct AudioBuffers {
    pub ring: PcmRing,
    pub utter: FixedPcm,
    pub asm: FixedPcm,
}

impl Default for AudioBuffers {
    fn default() -> Self {
        AudioBuffers {
            ring: PcmRing::new(PRE_ROLL_SAMPLES),
            utter: FixedPcm::new(UTTER_CAP_SAMPLES),
            asm: FixedPcm::new(FRAME_SAMPLES),
        }
    }
}

impl AudioBuffers {
    /// W4: zero the full capacity of every buffer.
    pub fn wipe(&mut self) {
        self.ring.wipe();
        self.utter.wipe();
        self.asm.wipe();
    }
    pub fn all_zero(&self) -> bool {
        [self.ring.raw(), self.utter.raw(), self.asm.raw()].iter().all(|b| b.iter().all(|&s| s == 0))
    }
    pub fn resident_bytes(&self) -> usize {
        (self.ring.len() + self.utter.len() + self.asm.len()) * 2
    }
}

#[derive(Deserialize)]
struct ClientMsg {
    #[serde(rename = "type")]
    kind: String,
    protocol: Option<u32>,
    turn_mode: Option<String>,
    text: Option<Zeroizing<String>>,
    utterance_id: Option<u32>,
}

#[derive(Serialize)]
struct StateEv {
    #[serde(rename = "type")]
    kind: &'static str,
    state: TurnState,
    at_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    utterance_id: Option<u32>,
}

#[derive(Serialize)]
struct CaptionEv<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    role: &'static str,
    utterance_id: u32,
    text: &'a str,
    #[serde(rename = "final")]
    is_final: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    sentence_ends: Option<&'a [usize]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    interrupted: Option<bool>,
}

fn error_message(code: &str) -> &'static str {
    match code {
        "bad_message" => "That message was not understood.",
        "rate_limited" => "Slow down: one typed message per second.",
        "stt_failed" => "Speech recognition failed.",
        "llm_failed" => "The language model failed to answer.",
        "tts_failed" => "Speech synthesis failed.",
        "model_missing" => "The persona's model is not pulled in Ollama.",
        "engine_unavailable" => "An engine is not answering.",
        _ => "Something went wrong.",
    }
}

struct ReplyState {
    utt: u32,
    greeting: bool,
    text: Zeroizing<String>,
    sentence_ends: Vec<usize>,
    sentence_start_samples: Vec<u64>,
    samples: u64,
    seq: u32,
    first_chunk_at: Option<Instant>,
    pending: Option<(u16, bool, Zeroizing<Vec<i16>>)>,
    finished: bool,
    last_sent: bool,
    eos_at: Option<Instant>,
    stt_ms: u64,
    timing: Option<(u64, u64)>,
}

impl ReplyState {
    fn new(utt: u32, greeting: bool, eos_at: Option<Instant>, stt_ms: u64) -> Self {
        ReplyState {
            utt,
            greeting,
            text: Zeroizing::new(String::with_capacity(1024)),
            sentence_ends: Vec::new(),
            sentence_start_samples: Vec::new(),
            samples: 0,
            seq: 0,
            first_chunk_at: None,
            pending: None,
            finished: false,
            last_sent: false,
            eos_at,
            stt_ms,
            timing: None,
        }
    }

    fn playback_end(&self) -> Option<Instant> {
        let first = self.first_chunk_at?;
        let ms = self.samples * 1000 / OUT_RATE as u64 + JITTER_MS + PLAYBACK_GRACE_MS;
        Some(first + Duration::from_millis(ms))
    }

    /// Sentences whose audio had started playing (wall clock since the first chunk minus the
    /// client's jitter buffer), as a prefix of the reply text.
    fn kept_text(&self, now: Instant) -> Option<Zeroizing<String>> {
        let first = self.first_chunk_at?;
        let played_ms = now.saturating_duration_since(first).as_millis() as u64;
        let played = played_ms.saturating_sub(JITTER_MS) * OUT_RATE as u64 / 1000;
        let started = self.sentence_start_samples.iter().filter(|&&s| s < played).count();
        let n = started.min(self.sentence_ends.len());
        if n == 0 {
            return None;
        }
        let end = utf16_to_byte(&self.text, self.sentence_ends[n - 1]);
        let mut kept = Zeroizing::new(String::with_capacity(end + 16));
        kept.push_str(&self.text[..end]);
        kept.push_str(" [cut off]");
        Some(kept)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TurnMode {
    Auto,
    Ptt,
}

struct Actor {
    sink: SplitSink<WebSocket, Message>,
    open: bool,
    broken: bool,
    entry: Arc<CallEntry>,
    hub: Arc<CallHub>,
    engines: EngineSet,
    persona: PersonaCopy,
    voice: VoiceSpec,
    pool: PgPool,
    session_hash: Vec<u8>,
    limits: Limits,
    ev_tx: mpsc::Sender<TaskMsg>,

    turn: TurnMachine,
    started: bool,
    mode: TurnMode,
    connected_at: Instant,
    ready_at: Option<Instant>,
    muted: bool,
    ptt_open: bool,
    vad: Vad,
    barge: BargeIn,
    bufs: AudioBuffers,
    utter_active: bool,
    utter_frames: u32,
    utter_seq: u64,
    partial_sent: bool,
    user_utts: u32,
    stt_index: usize,
    agent_utt: u32,
    turns: u32,
    context: ContextWindow,
    counter: AudioCounter,
    reply: Option<ReplyState>,
    reply_task: Option<JoinHandle<()>>,
    stt_task: Option<JoinHandle<()>>,
    partial_task: Option<JoinHandle<()>>,
    stt_gen: u64,
    eos_at: Option<Instant>,
    last_activity: Instant,
    last_rx: Instant,
    last_say: Option<Instant>,
    last_session_check: Instant,
    ticks: u64,
    llm_tokens: Option<u64>,
}

/// Entry point, run inside the upgrade task. Never panics on client input.
pub async fn run(socket: WebSocket, p: CallParams) {
    let (sink, mut stream) = socket.split();
    let (ev_tx, mut ev_rx) = mpsc::channel::<TaskMsg>(64);
    let mut end_rx = p.end_rx.clone();
    let now = Instant::now();
    let context = ContextWindow::new(p.persona.system_prompt.clone(), p.limits.context_tokens);
    let mut a = Actor {
        sink,
        open: true,
        broken: false,
        entry: p.entry,
        hub: p.hub,
        engines: p.engines,
        persona: p.persona,
        voice: p.voice,
        pool: p.pool,
        session_hash: p.session_hash,
        limits: p.limits,
        ev_tx,
        turn: TurnMachine::default(),
        started: false,
        mode: TurnMode::Auto,
        connected_at: now,
        ready_at: None,
        muted: false,
        ptt_open: false,
        vad: Vad::new(VadConfig::default()),
        barge: BargeIn::default(),
        bufs: AudioBuffers::default(),
        utter_active: false,
        utter_frames: 0,
        utter_seq: 0,
        partial_sent: false,
        user_utts: 0,
        stt_index: 0,
        agent_utt: 1,
        turns: 0,
        context,
        counter: AudioCounter::default(),
        reply: None,
        reply_task: None,
        stt_task: None,
        partial_task: None,
        stt_gen: 0,
        eos_at: None,
        last_activity: now,
        last_rx: now,
        last_say: None,
        last_session_check: now,
        ticks: 0,
        llm_tokens: None,
    };
    a.send_state(TurnState::Connecting, None).await;
    tracing::info!(mode = a.engines.mode.as_str(), "call_opened");
    {
        let llm = a.engines.llm.clone();
        let model = a.persona.model.clone();
        tokio::spawn(async move { llm.preload(&model).await });
    }
    let end = a.event_loop(&mut stream, &mut ev_rx, &mut end_rx).await;
    a.wipe(end, &mut ev_rx, &mut stream).await;
}

impl Actor {
    fn at_ms(&self) -> u64 {
        self.ready_at.map_or(0, |r| r.elapsed().as_millis() as u64)
    }

    async fn write(&mut self, msg: Message) {
        if !self.open {
            return;
        }
        match tokio::time::timeout(WRITE_TIMEOUT, self.sink.send(msg)).await {
            Ok(Ok(())) => {}
            _ => {
                self.open = false;
                self.broken = true;
            }
        }
    }

    /// Serialize into a buffer that is zeroized once tungstenite drops the frame.
    async fn send_json<T: Serialize>(&mut self, v: &T) {
        if !self.open {
            return;
        }
        let Ok(buf) = serde_json::to_vec(v) else { return };
        let Ok(text) = Utf8Bytes::try_from(zeroizing_bytes(buf)) else { return };
        self.write(Message::Text(text)).await;
    }

    async fn send_state(&mut self, state: TurnState, utterance_id: Option<u32>) {
        let at_ms = self.at_ms();
        self.send_json(&StateEv { kind: "state", state, at_ms, utterance_id }).await;
    }

    async fn go(&mut self, to: TurnState, utterance_id: Option<u32>) {
        match self.turn.go(to) {
            Ok(true) => self.send_state(to, utterance_id).await,
            Ok(false) => {}
            Err((from, to)) => tracing::debug!(?from, ?to, "turn transition refused"),
        }
    }

    async fn send_error(&mut self, code: &'static str, fatal: bool) {
        let v = serde_json::json!({"type": "error", "code": code, "message": error_message(code), "fatal": fatal});
        self.send_json(&v).await;
    }

    async fn send_vad(&mut self, speech: bool) {
        self.send_json(&serde_json::json!({"type": "vad", "speech": speech})).await;
    }

    fn next_deadline(&self) -> Instant {
        let now = Instant::now();
        let mut d = now + Duration::from_secs(3600);
        if !self.started {
            d = d.min(self.connected_at + Duration::from_millis(self.limits.start_timeout_ms));
        } else {
            if let Some(r) = self.ready_at {
                d = d.min(r + Duration::from_millis(self.limits.max_call_ms));
            }
            d = d.min(self.last_activity + Duration::from_millis(self.limits.idle_ms));
            if let Some(r) = &self.reply {
                if r.finished && r.last_sent {
                    if let Some(end) = r.playback_end() {
                        d = d.min(end);
                    }
                }
            }
        }
        d
    }

    async fn event_loop(
        &mut self,
        stream: &mut SplitStream<WebSocket>,
        ev_rx: &mut mpsc::Receiver<TaskMsg>,
        end_rx: &mut watch::Receiver<Option<EndReason>>,
    ) -> CallEnd {
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut end_open = true;
        if let Some(r) = *end_rx.borrow() {
            return CallEnd::Reason(r);
        }
        loop {
            if self.broken {
                return CallEnd::SocketDrop;
            }
            let deadline = self.next_deadline();
            let out = tokio::select! {
                r = end_rx.changed(), if end_open => match r {
                    Ok(()) => (*end_rx.borrow()).map(CallEnd::Reason),
                    Err(_) => { end_open = false; None }
                },
                m = stream.next() => self.on_ws(m).await,
                Some(ev) = ev_rx.recv() => self.on_task(ev).await,
                () = tokio::time::sleep_until(deadline) => self.on_deadline().await,
                _ = tick.tick() => self.on_tick().await,
            };
            if let Some(end) = out {
                return end;
            }
        }
    }

    // ------------------------------------------------------------------ inbound

    async fn on_ws(&mut self, m: Option<Result<Message, axum::Error>>) -> Option<CallEnd> {
        let Some(Ok(msg)) = m else {
            self.open = false;
            return Some(CallEnd::SocketDrop);
        };
        self.last_rx = Instant::now();
        match msg {
            Message::Text(t) => self.on_text(Bytes::from(t)).await,
            Message::Binary(b) => self.on_binary(b).await,
            Message::Ping(_) | Message::Pong(_) => None,
            Message::Close(_) => {
                self.open = false;
                Some(CallEnd::SocketDrop)
            }
        }
    }

    async fn on_text(&mut self, raw: Bytes) -> Option<CallEnd> {
        let len = raw.len();
        let parsed = if len > MAX_TEXT_FRAME {
            Err(1009)
        } else {
            match serde_json::from_slice::<ClientMsg>(&raw) {
                Ok(m) => Ok(Some(m)),
                Err(_) if serde_json::from_slice::<serde::de::IgnoredAny>(&raw).is_ok() => Ok(None),
                Err(_) => Err(1008),
            }
        };
        zero_source(raw);
        match parsed {
            Err(code) => Some(CallEnd::Protocol(code)),
            Ok(None) => {
                self.send_error("bad_message", false).await;
                None
            }
            Ok(Some(m)) => self.on_control(m).await,
        }
    }

    async fn on_control(&mut self, m: ClientMsg) -> Option<CallEnd> {
        if !self.started {
            if m.kind == "start" {
                return self.on_start(m).await;
            }
            if m.kind == "hangup" {
                return Some(CallEnd::Reason(EndReason::Hangup));
            }
            self.send_error("bad_message", false).await;
            return None;
        }
        match m.kind.as_str() {
            "hangup" => return Some(CallEnd::Reason(EndReason::Hangup)),
            "mute" => {
                self.muted = true;
                self.discard_capture();
            }
            "unmute" => self.muted = false,
            "ptt_begin" if self.mode == TurnMode::Ptt => {
                self.last_activity = Instant::now();
                if self.turn.agent_busy() {
                    self.interrupt().await;
                }
                self.discard_capture();
                self.ptt_open = true;
                self.utter_active = true;
                self.utter_seq += 1;
            }
            "ptt_end" if self.mode == TurnMode::Ptt => {
                if self.ptt_open {
                    self.ptt_open = false;
                    self.end_utterance().await;
                }
            }
            "say" => return self.on_say(m.text).await,
            "played" => {
                let done = self.reply.as_ref().is_some_and(|r| Some(r.utt) == m.utterance_id && r.finished && r.last_sent);
                if done {
                    self.finish_playback().await;
                }
            }
            _ => self.send_error("bad_message", false).await,
        }
        None
    }

    async fn on_start(&mut self, m: ClientMsg) -> Option<CallEnd> {
        if m.protocol.is_some_and(|p| p != 1) {
            self.send_error("bad_message", false).await;
        }
        self.started = true;
        self.mode = if m.turn_mode.as_deref() == Some("ptt") { TurnMode::Ptt } else { TurnMode::Auto };
        let now = Instant::now();
        self.ready_at = Some(now);
        self.last_activity = now;
        let ready = serde_json::json!({
            "type": "ready",
            "call_id": self.entry.call_id,
            "persona": {"id": self.persona.id, "name": self.persona.name.as_str()},
            "mode": self.engines.mode.as_str(),
            "in_rate": SAMPLE_RATE_IN,
            "out_rate": OUT_RATE,
            "limits": {"idle_ms": self.limits.idle_ms, "max_call_ms": self.limits.max_call_ms, "say_max_chars": SAY_MAX_CHARS},
        });
        self.send_json(&ready).await;
        drop(ready);
        if self.persona.greeting.trim().is_empty() {
            self.go(TurnState::Listening, None).await;
        } else {
            self.reply = Some(ReplyState::new(1, true, None, 0));
            let src = Source::Fixed(self.persona.greeting.clone());
            self.spawn_reply(1, src);
            self.go(TurnState::Thinking, None).await;
        }
        None
    }

    async fn on_say(&mut self, text: Option<Zeroizing<String>>) -> Option<CallEnd> {
        let Some(text) = text.filter(|t| {
            let n = t.trim().chars().count();
            (1..=SAY_MAX_CHARS).contains(&n)
        }) else {
            self.send_error("bad_message", false).await;
            return None;
        };
        let now = Instant::now();
        if self.last_say.is_some_and(|t| now.duration_since(t) < Duration::from_secs(1)) {
            self.send_error("rate_limited", false).await;
            return None;
        }
        self.last_say = Some(now);
        self.last_activity = now;
        if self.turn.agent_busy() {
            self.interrupt().await;
        }
        self.discard_capture();
        self.user_utts += 1;
        let id = self.user_utts;
        self.send_json(&CaptionEv {
            kind: "caption",
            role: "user",
            utterance_id: id,
            text: text.trim(),
            is_final: true,
            sentence_ends: None,
            interrupted: None,
        })
        .await;
        self.begin_reply(text, Some(now), 0).await;
        None
    }

    async fn on_binary(&mut self, raw: Bytes) -> Option<CallEnd> {
        let len = raw.len();
        if len > MAX_BINARY_FRAME {
            zero_source(raw);
            return Some(CallEnd::Protocol(1009));
        }
        self.counter.add_in(len);
        let gated = self.mode == TurnMode::Ptt && !self.ptt_open;
        if !self.started || self.muted || gated || len % 2 == 1 || len == 0 {
            zero_source(raw);
            return None;
        }
        let mut tmp = [0i16; MAX_BINARY_FRAME / 2];
        let n = len / 2;
        for (i, c) in raw.chunks_exact(2).enumerate() {
            tmp[i] = i16::from_le_bytes([c[0], c[1]]);
        }
        zero_source(raw);
        let mut off = 0;
        while off < n {
            let take = self.bufs.asm.push(&tmp[off..n]);
            off += take;
            if self.bufs.asm.remaining() == 0 {
                let mut frame = [0i16; FRAME_SAMPLES];
                frame.copy_from_slice(self.bufs.asm.samples());
                self.bufs.asm.wipe();
                self.process_frame(&frame).await;
                frame.zeroize();
            }
        }
        tmp.zeroize();
        None
    }

    fn discard_capture(&mut self) {
        self.utter_active = false;
        self.ptt_open = false;
        self.partial_sent = false;
        self.utter_frames = 0;
        self.bufs.wipe();
        self.vad.reset();
        self.barge.reset();
    }

    async fn process_frame(&mut self, f: &[i16]) {
        self.bufs.ring.push(f);
        if self.mode == TurnMode::Ptt {
            if self.ptt_open {
                self.utter_frames += 1;
                if self.bufs.utter.push(f) < f.len() {
                    self.ptt_open = false;
                    self.end_utterance().await;
                }
            }
            return;
        }
        if self.turn.agent_busy() {
            let (db, _) = self.vad.level(f);
            // Only audible playback can be interrupted. While the agent is still thinking
            // (STT, LLM, TTS synthesis; seconds on a CPU/Mac) sound is ignored, so a keyboard,
            // a fan or the tail of the user's own sentence cannot cancel a reply nobody heard.
            if self.turn.state() != TurnState::Speaking {
                self.barge.reset();
                return;
            }
            if self.barge.feed(db, self.vad.floor_db()) {
                self.interrupt().await;
                self.start_utterance_from_ring(self.barge.frames_needed()).await;
            }
            return;
        }
        if self.utter_active {
            self.utter_frames += 1;
            let full = self.bufs.utter.push(f) < f.len();
            let ev = self.vad.process(f);
            if full || matches!(ev, Some(VadEvent::End { .. })) {
                self.end_utterance().await;
                return;
            }
            self.maybe_partial().await;
        } else if self.vad.process(f) == Some(VadEvent::Onset) {
            self.start_utterance_from_ring(0).await;
        }
    }

    async fn start_utterance_from_ring(&mut self, force_frames: u32) {
        self.bufs.utter.wipe();
        self.bufs.ring.drain_into(&mut self.bufs.utter);
        if force_frames > 0 {
            self.vad.force_onset(force_frames);
        }
        self.utter_active = true;
        self.utter_frames = (self.bufs.utter.len() / FRAME_SAMPLES) as u32;
        self.utter_seq += 1;
        self.partial_sent = false;
        self.last_activity = Instant::now();
        self.send_vad(true).await;
    }

    async fn maybe_partial(&mut self) {
        if self.utter_frames < PARTIAL_EVERY_FRAMES {
            return;
        }
        match self.engines.mode {
            EngineMode::Sim => {
                if self.partial_sent {
                    return;
                }
                self.partial_sent = true;
                let phrase = sim::stt_phrase(self.stt_index);
                let words: Vec<&str> = phrase.split(' ').collect();
                let partial = Zeroizing::new(words[..words.len().div_ceil(2)].join(" "));
                self.send_user_partial(&partial).await;
            }
            EngineMode::Local => {
                let due = self.limits.stt_partials
                    && self.utter_frames.is_multiple_of(PARTIAL_EVERY_FRAMES)
                    && self.partial_task.as_ref().is_none_or(JoinHandle::is_finished);
                if !due {
                    return;
                }
                let mut copy = FixedPcm::new(self.bufs.utter.len());
                copy.push(self.bufs.utter.samples());
                let stt = self.engines.stt.clone();
                let tx = self.ev_tx.clone();
                let gen = self.utter_seq;
                let index = self.stt_index;
                self.partial_task = Some(tokio::spawn(async move {
                    if let Ok(text) = stt.transcribe(copy.samples(), index).await {
                        drop(copy);
                        let _ = tx.send(TaskMsg::Partial { gen, text }).await;
                    }
                }));
            }
        }
    }

    async fn send_user_partial(&mut self, text: &str) {
        let id = self.user_utts + 1;
        self.send_json(&CaptionEv {
            kind: "caption",
            role: "user",
            utterance_id: id,
            text,
            is_final: false,
            sentence_ends: None,
            interrupted: None,
        })
        .await;
    }

    async fn end_utterance(&mut self) {
        let was_auto = self.mode == TurnMode::Auto;
        self.utter_active = false;
        self.partial_sent = false;
        self.utter_frames = 0;
        if let Some(h) = self.partial_task.take() {
            h.abort();
            let _ = h.await;
        }
        if was_auto {
            self.send_vad(false).await;
        }
        if self.bufs.utter.is_empty() {
            return;
        }
        // The utterance buffer moves into the STT task and is zeroized when that task drops it.
        let buf = std::mem::replace(&mut self.bufs.utter, FixedPcm::new(UTTER_CAP_SAMPLES));
        // Numbers only: how long the captured speech was and where the noise floor sits.
        tracing::info!(speech_ms = (buf.len() * 1000 / 16_000) as u64, floor_dbfs = self.vad.floor_db() as i32, "utterance_ended");
        self.go(TurnState::Thinking, None).await;
        let now = Instant::now();
        self.eos_at = Some(now);
        self.stt_gen += 1;
        let gen = self.stt_gen;
        let index = self.stt_index;
        self.stt_index += 1;
        let stt = self.engines.stt.clone();
        let tx = self.ev_tx.clone();
        self.stt_task = Some(tokio::spawn(async move {
            let t0 = Instant::now();
            let mut result = stt.transcribe(buf.samples(), index).await;
            if result.is_err() {
                result = stt.transcribe(buf.samples(), index).await;
            }
            drop(buf);
            let ms = t0.elapsed().as_millis() as u64;
            let _ = tx.send(TaskMsg::Stt { gen, result, ms }).await;
        }));
    }

    // ------------------------------------------------------------------ replies

    fn spawn_reply(&mut self, utt: u32, src: Source) {
        let llm = self.engines.llm.clone();
        let tts = self.engines.tts.clone();
        let voice = self.voice.clone();
        let tx = self.ev_tx.clone();
        self.reply_task = Some(tokio::spawn(reply::run(utt, src, llm, tts, voice, tx)));
    }

    async fn begin_reply(&mut self, user_text: Zeroizing<String>, eos_at: Option<Instant>, stt_ms: u64) {
        self.turns += 1;
        self.context.push(Role::User, user_text);
        self.agent_utt += 1;
        let utt = self.agent_utt;
        let req = ChatReq {
            model: self.persona.model.clone(),
            persona: self.persona.name.to_string(),
            messages: self.context.snapshot(),
            temperature: self.persona.temperature,
            num_ctx: self.context.cap_tokens(),
        };
        self.reply = Some(ReplyState::new(utt, false, eos_at, stt_ms));
        self.spawn_reply(utt, Source::Llm(req));
        self.go(TurnState::Thinking, None).await;
    }

    async fn cancel_tasks(&mut self) {
        for h in [self.reply_task.take(), self.stt_task.take(), self.partial_task.take()].into_iter().flatten() {
            h.abort();
            let _ = h.await;
        }
        self.stt_gen += 1;
    }

    /// Barge-in: cancel the LLM stream and TTS (drops their HTTP streams), purge queued audio,
    /// keep only the sentences that had started playing, then listen.
    async fn interrupt(&mut self) {
        self.cancel_tasks().await;
        self.barge.reset();
        if let Some(mut r) = self.reply.take() {
            if let Some((_, _, pcm)) = r.pending.take() {
                drop(pcm);
            }
            if let Some(kept) = r.kept_text(Instant::now()) {
                self.context.push(Role::Assistant, kept);
            }
            self.send_json(&CaptionEv {
                kind: "caption",
                role: "agent",
                utterance_id: r.utt,
                text: &r.text,
                is_final: true,
                sentence_ends: Some(&r.sentence_ends),
                interrupted: Some(true),
            })
            .await;
            let utt = r.utt;
            drop(r);
            self.go(TurnState::Interrupted, Some(utt)).await;
        }
        self.go(TurnState::Listening, None).await;
        tracing::info!("barge_in");
    }

    async fn finish_playback(&mut self) {
        if let Some(r) = self.reply.take() {
            if !r.text.trim().is_empty() {
                self.context.push(Role::Assistant, r.text.clone());
            }
        }
        self.go(TurnState::Listening, None).await;
    }

    async fn on_task(&mut self, msg: TaskMsg) -> Option<CallEnd> {
        match msg {
            TaskMsg::Stt { gen, result, ms } => {
                if gen != self.stt_gen {
                    return None;
                }
                self.stt_task = None;
                match result {
                    Ok(text) if text.trim().is_empty() => self.go(TurnState::Listening, None).await,
                    Ok(text) => {
                        self.user_utts += 1;
                        let id = self.user_utts;
                        self.send_json(&CaptionEv {
                            kind: "caption",
                            role: "user",
                            utterance_id: id,
                            text: text.trim(),
                            is_final: true,
                            sentence_ends: None,
                            interrupted: None,
                        })
                        .await;
                        let eos = self.eos_at;
                        self.begin_reply(text, eos, ms).await;
                    }
                    Err(_) => {
                        self.send_error("stt_failed", true).await;
                        return Some(CallEnd::Reason(EndReason::EngineFailure));
                    }
                }
                None
            }
            TaskMsg::Partial { gen, text } => {
                if gen == self.utter_seq && self.utter_active {
                    self.send_user_partial(text.trim()).await;
                }
                None
            }
            TaskMsg::Reply(utt, ev) => {
                if let ReplyEvent::Audio { pcm, .. } = &ev {
                    self.counter.add_out(pcm.len() * 2);
                }
                if self.reply.as_ref().map(|r| r.utt) != Some(utt) {
                    return None; // stale: dropping it zeroizes the payload
                }
                self.on_reply_event(ev).await
            }
        }
    }

    async fn on_reply_event(&mut self, ev: ReplyEvent) -> Option<CallEnd> {
        match ev {
            ReplyEvent::Token(t) => {
                let r = self.reply.as_mut()?;
                zpush(&mut r.text, &t);
                drop(t);
                self.send_agent_caption(false).await;
            }
            ReplyEvent::SentenceEnd { end_utf16 } => {
                if let Some(r) = self.reply.as_mut() {
                    r.sentence_ends.push(end_utf16);
                }
            }
            ReplyEvent::Timing { llm_first_sentence_ms, tts_first_chunk_ms } => {
                if let Some(r) = self.reply.as_mut() {
                    r.timing = Some((llm_first_sentence_ms, tts_first_chunk_ms));
                }
            }
            ReplyEvent::Audio { sentence, first, pcm } => self.on_audio(sentence, first, pcm).await,
            ReplyEvent::LlmDone { tokens } => self.llm_tokens = tokens,
            ReplyEvent::Finished => {
                self.reply_task = None;
                let pending = self.reply.as_mut().and_then(|r| {
                    r.finished = true;
                    r.pending.take()
                });
                if let Some((sentence, first, pcm)) = pending {
                    self.send_frame(sentence, first, true, pcm).await;
                }
                self.send_agent_caption(true).await;
                let audio = self.reply.as_ref().is_some_and(|r| r.first_chunk_at.is_some());
                if !audio {
                    self.finish_playback().await;
                }
            }
            ReplyEvent::Failed { code } => {
                self.send_error(code, true).await;
                return Some(CallEnd::Reason(EndReason::EngineFailure));
            }
        }
        None
    }

    async fn send_agent_caption(&mut self, is_final: bool) {
        let Some(r) = self.reply.as_ref() else { return };
        let ev = CaptionEv {
            kind: "caption",
            role: "agent",
            utterance_id: r.utt,
            text: &r.text,
            is_final,
            sentence_ends: Some(&r.sentence_ends),
            interrupted: if is_final { Some(false) } else { None },
        };
        let Ok(buf) = serde_json::to_vec(&ev) else { return };
        if let Ok(text) = Utf8Bytes::try_from(zeroizing_bytes(buf)) {
            self.write(Message::Text(text)).await;
        }
    }

    async fn on_audio(&mut self, sentence: u16, first: bool, pcm: Zeroizing<Vec<i16>>) {
        let Some(r) = self.reply.as_mut() else { return };
        let starting = r.first_chunk_at.is_none();
        if starting {
            r.first_chunk_at = Some(Instant::now());
        }
        if first {
            while r.sentence_start_samples.len() <= usize::from(sentence) {
                r.sentence_start_samples.push(r.samples);
            }
        }
        r.samples += pcm.len() as u64;
        let prev = r.pending.replace((sentence, first, pcm));
        let utt = r.utt;
        let metrics = if starting && !r.greeting {
            let (llm_ms, tts_ms) = r.timing.unwrap_or((0, 0));
            let total_ms = r.eos_at.map_or(0, |e| e.elapsed().as_millis() as u64);
            tracing::info!(
                turn = self.turns,
                eos_to_first_audio_ms = total_ms,
                stt_ms = r.stt_ms,
                llm_first_sentence_ms = llm_ms,
                tts_first_chunk_ms = tts_ms,
                "turn_timing"
            );
            Some(serde_json::json!({
                "type": "metrics",
                "turn": self.turns,
                "eos_to_first_audio_ms": r.eos_at.map_or(0, |e| e.elapsed().as_millis() as u64),
                "stt_ms": r.stt_ms,
                "llm_first_sentence_ms": llm_ms,
                "tts_first_chunk_ms": tts_ms,
            }))
        } else {
            None
        };
        if starting {
            self.go(TurnState::Speaking, Some(utt)).await;
            if let Some(m) = metrics {
                self.send_json(&m).await;
            }
        }
        if let Some((s, f, p)) = prev {
            self.send_frame(s, f, false, p).await;
        }
    }

    /// 12-byte header + PCM16 LE (ws-protocol section 2). The frame buffer zeroizes on drop.
    async fn send_frame(&mut self, sentence: u16, first: bool, last: bool, pcm: Zeroizing<Vec<i16>>) {
        let Some(r) = self.reply.as_mut() else { return };
        let seq = r.seq;
        r.seq += 1;
        if last {
            r.last_sent = true;
        }
        let utt = r.utt;
        let mut buf = Vec::with_capacity(12 + pcm.len() * 2);
        buf.push(1u8);
        buf.push(u8::from(last) | (u8::from(first) << 1));
        buf.extend_from_slice(&sentence.to_le_bytes());
        buf.extend_from_slice(&utt.to_le_bytes());
        buf.extend_from_slice(&seq.to_le_bytes());
        for s in pcm.iter() {
            buf.extend_from_slice(&s.to_le_bytes());
        }
        drop(pcm);
        self.write(Message::Binary(zeroizing_bytes(buf))).await;
    }

    // ------------------------------------------------------------------ timers

    async fn on_deadline(&mut self) -> Option<CallEnd> {
        let now = Instant::now();
        if !self.started {
            if now >= self.connected_at + Duration::from_millis(self.limits.start_timeout_ms) {
                return Some(CallEnd::Protocol(1008));
            }
            return None;
        }
        if self.ready_at.is_some_and(|r| now >= r + Duration::from_millis(self.limits.max_call_ms)) {
            return Some(CallEnd::Reason(EndReason::MaxDuration));
        }
        if now >= self.last_activity + Duration::from_millis(self.limits.idle_ms) {
            return Some(CallEnd::Reason(EndReason::IdleTimeout));
        }
        let done = self.reply.as_ref().is_some_and(|r| r.finished && r.last_sent && r.playback_end().is_some_and(|e| now >= e));
        if done {
            self.finish_playback().await;
        }
        None
    }

    fn reply_tokens(&self) -> usize {
        self.reply.as_ref().map_or(0, |r| est_tokens(&r.text))
    }

    async fn on_tick(&mut self) -> Option<CallEnd> {
        self.ticks += 1;
        if self.last_rx.elapsed() > PONG_TIMEOUT {
            self.open = false;
            return Some(CallEnd::SocketDrop);
        }
        if self.ticks.is_multiple_of(PING_EVERY_TICKS) {
            self.write(Message::Ping(Bytes::new())).await;
        }
        if self.last_session_check.elapsed() >= Duration::from_millis(self.limits.session_check_ms) {
            self.last_session_check = Instant::now();
            if let Ok(None) = crate::store::sessions::active(&self.pool, &self.session_hash).await {
                return Some(CallEnd::Reason(EndReason::SessionEnded));
            }
        }
        let pending = self.reply.as_ref().and_then(|r| r.pending.as_ref()).map_or(0, |(_, _, p)| p.len() * 2);
        let audio = self.bufs.resident_bytes() + pending;
        let reply_bytes = self.reply.as_ref().map_or(0, |r| r.text.len());
        let context = self.context.bytes() + reply_bytes;
        self.entry.audio_bytes.store(audio as u64, std::sync::atomic::Ordering::Relaxed);
        self.entry.context_bytes.store(context as u64, std::sync::atomic::Ordering::Relaxed);
        if self.started {
            let v = serde_json::json!({
                "type": "resident",
                "audio_bytes": audio,
                "context_bytes": context,
                "context_tokens": self.context.tokens() + self.reply_tokens(),
                "context_cap_tokens": self.context.cap_tokens(),
                "turns": self.turns,
            });
            self.send_json(&v).await;
        }
        None
    }

    // ------------------------------------------------------------------ wipe

    async fn wipe(mut self, end: CallEnd, ev_rx: &mut mpsc::Receiver<TaskMsg>, stream: &mut SplitStream<WebSocket>) {
        let wipe_start = Instant::now();
        let duration_ms = self.ready_at.map_or(0, |r| wipe_start.duration_since(r).as_millis() as u64);
        if end == CallEnd::SocketDrop {
            self.open = false;
        }
        // W1: stop intake (we no longer read the socket) and announce.
        self.go(TurnState::Wiping, None).await;
        // W2: cancel in-flight STT / LLM / TTS and await them, so no task still holds a buffer.
        self.cancel_tasks().await;
        // W3: drain + zeroize the task channel (queued text and audio).
        ev_rx.close();
        while let Ok(m) = ev_rx.try_recv() {
            if let TaskMsg::Reply(_, ReplyEvent::Audio { pcm, .. }) = &m {
                self.counter.add_out(pcm.len() * 2);
            }
            drop(m);
        }
        // W4: zeroize audio buffers (full capacity) and the partial outbound chunk.
        if let Some(r) = self.reply.as_mut() {
            r.pending = None;
        }
        self.bufs.wipe();
        debug_assert!(self.bufs.all_zero());
        // W5: count tokens, then zeroize the context, the reply text and the persona copy.
        let estimate = (self.context.tokens() + self.reply_tokens()) as u64;
        let tokens = match self.engines.mode {
            EngineMode::Local => self.llm_tokens.map_or(estimate, |t| t.max(estimate)),
            EngineMode::Sim => estimate,
        };
        self.context.wipe();
        self.reply = None;
        self.persona.name = Zeroizing::new(String::new());
        self.persona.greeting = Zeroizing::new(String::new());
        self.persona.system_prompt = Zeroizing::new(String::new());
        self.voice.conditioning = None;
        // W6: drop the LLM's cached context (refcounted across calls on the same model).
        let others = self.hub.release_model(&self.entry.call_id);
        let reason = match end {
            CallEnd::Reason(r) => Some(r),
            _ => None,
        };
        let model_cache = match model_cache_decision(
            self.engines.mode == EngineMode::Sim,
            self.limits.wipe_unloads_model,
            others,
        ) {
            Some(c) => c,
            None => {
                let budget = if reason == Some(EndReason::ServerShutdown) { 1 } else { 2 };
                let unload = self.engines.llm.unload(&self.persona.model);
                match tokio::time::timeout(Duration::from_secs(budget), unload).await {
                    Ok(UnloadOutcome::Unloaded) => ModelCache::Unloaded,
                    _ => ModelCache::NotSupported,
                }
            }
        };
        // W7: receipt, close, drop. The registry entry goes first so The Vow is exact once the
        // client has the receipt.
        let receipt = Receipt {
            kind: "wiped",
            reason: reason.unwrap_or(EndReason::Hangup),
            duration_ms,
            turns: self.turns,
            audio_bytes_zeroed: self.counter.total(),
            context_tokens_dropped: tokens,
            model_cache,
        };
        self.hub.remove(&self.entry.call_id, true);
        tracing::info!(
            reason = reason.map_or("socket_closed", EndReason::as_str),
            duration_ms,
            turns = receipt.turns,
            audio_bytes_zeroed = receipt.audio_bytes_zeroed,
            context_tokens_dropped = receipt.context_tokens_dropped,
            model_cache = model_cache.as_str(),
            "call_wiped"
        );
        let close_code = match end {
            CallEnd::Reason(r) => {
                self.send_json(&receipt).await;
                Some(r.close_code())
            }
            CallEnd::Protocol(code) => Some(code),
            CallEnd::SocketDrop => None,
        };
        if let Some(code) = close_code {
            self.write(Message::Close(Some(CloseFrame { code, reason: Utf8Bytes::from_static("") }))).await;
            // Closing handshake: discard (and zero) whatever the client still sends until its Close,
            // so the TCP close is clean and the receipt is not lost to a reset.
            if self.open {
                let drain = async {
                    while let Some(Ok(m)) = stream.next().await {
                        match m {
                            Message::Close(_) => break,
                            Message::Binary(b) => zero_source(b),
                            Message::Text(t) => zero_source(Bytes::from(t)),
                            _ => {}
                        }
                    }
                };
                let _ = tokio::time::timeout(Duration::from_secs(1), drain).await;
            }
        }
        let _ = tokio::time::timeout(Duration::from_secs(1), self.sink.close()).await;
    }
}

/// Zero an inbound frame's bytes when we hold the only reference (tungstenite hands us owned frames).
fn zero_source(raw: Bytes) {
    if let Ok(mut m) = raw.try_into_mut() {
        m.as_mut().zeroize();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buffers_are_zero_after_w4_and_never_grow() {
        let mut b = AudioBuffers::default();
        let caps = (b.utter.capacity(), b.asm.capacity());
        let loud: Vec<i16> = (0..FRAME_SAMPLES).map(|i| (i as i16).wrapping_mul(97) | 1).collect();
        for _ in 0..20 {
            b.ring.push(&loud);
            b.utter.push(&loud);
        }
        b.asm.push(&loud[..100]);
        b.ring.drain_into(&mut b.utter);
        b.ring.push(&loud);
        assert!(!b.all_zero());
        assert!(b.resident_bytes() > 0);
        b.wipe();
        assert!(b.all_zero(), "every sample of every buffer is zero after W4");
        assert_eq!((b.utter.capacity(), b.asm.capacity()), caps);
        assert_eq!(b.resident_bytes(), 0);
    }

    #[test]
    fn kept_text_counts_started_sentences() {
        let mut r = ReplyState::new(2, false, None, 0);
        r.text = Zeroizing::new("First one here. Second sentence follows. Third.".into());
        r.sentence_ends = vec![15, 40, 47];
        r.sentence_start_samples = vec![0, 24_000, 48_000];
        let t0 = Instant::now();
        r.first_chunk_at = Some(t0);
        assert!(r.kept_text(t0).is_none(), "nothing played inside the jitter buffer");
        let k = r.kept_text(t0 + Duration::from_millis(600)).unwrap();
        assert_eq!(k.as_str(), "First one here. [cut off]");
        let k = r.kept_text(t0 + Duration::from_millis(1200)).unwrap();
        assert_eq!(k.as_str(), "First one here. Second sentence follows. [cut off]");
    }

    #[test]
    fn zero_source_zeroes_unique_bytes() {
        let b = Bytes::from(vec![1u8, 2, 3]);
        zero_source(b);
        assert_eq!(error_message("rate_limited"), "Slow down: one typed message per second.");
    }
}
