//! One agent utterance as a child task: LLM token stream (or fixed greeting text) -> sentence
//! chunker -> one TTS request per sentence -> 40 ms PCM frames, all sent to the actor over a
//! bounded channel. Cancellation = abort: every buffer here is `Zeroizing`, so dropping the task
//! zeroes its text and audio, and dropping the HTTP streams makes Ollama / the voice engine stop.

use std::sync::Arc;
use std::time::Instant;

use futures_util::StreamExt;
use tokio::sync::mpsc;
use zeroize::Zeroizing;

use crate::domain::chunker::Chunker;
use crate::engine::{ChatReq, EngineError, Llm, LlmEvent, Tts, VoiceSpec};

/// Samples per outbound frame (40 ms at 24 kHz).
pub const OUT_FRAME: usize = 960;

pub enum Source {
    Llm(ChatReq),
    Fixed(Zeroizing<String>),
}

pub enum ReplyEvent {
    Token(Zeroizing<String>),
    SentenceEnd { end_utf16: usize },
    /// Stage timings, sent once right before the first audio frame.
    Timing { llm_first_sentence_ms: u64, tts_first_chunk_ms: u64 },
    Audio { sentence: u16, first: bool, pcm: Zeroizing<Vec<i16>> },
    LlmDone { tokens: Option<u64> },
    Finished,
    Failed { code: &'static str },
}

/// Everything child tasks send to the actor. Stale messages (old utterance / generation) are
/// dropped by the actor, which zeroizes their payloads.
pub enum TaskMsg {
    Reply(u32, ReplyEvent),
    Stt { gen: u64, result: Result<Zeroizing<String>, EngineError>, ms: u64 },
    Partial { gen: u64, text: Zeroizing<String> },
}

pub fn llm_code(e: &EngineError) -> &'static str {
    match e {
        EngineError::ModelMissing => "model_missing",
        EngineError::Unavailable(_) => "engine_unavailable",
        _ => "llm_failed",
    }
}

fn tts_code(e: &EngineError) -> &'static str {
    match e {
        EngineError::Unavailable(_) => "engine_unavailable",
        _ => "tts_failed",
    }
}

struct Ctx {
    utt: u32,
    tx: mpsc::Sender<TaskMsg>,
}

impl Ctx {
    async fn send(&self, ev: ReplyEvent) -> bool {
        self.tx.send(TaskMsg::Reply(self.utt, ev)).await.is_ok()
    }
}

/// The sentences a fixed text (a persona greeting) is spoken as: exactly what `run` sends to TTS,
/// so the boot-time prewarm renders the same requests the call will make.
pub fn fixed_sentences(text: &str) -> Vec<Zeroizing<String>> {
    let mut chunker = Chunker::new();
    let mut out: Vec<Zeroizing<String>> = Vec::new();
    for w in text.split_inclusive(' ') {
        out.extend(chunker.push(w).into_iter().map(|s| s.text));
    }
    out.extend(chunker.finish().map(|s| s.text));
    out
}

pub async fn run(utt: u32, source: Source, llm: Arc<dyn Llm>, tts: Arc<dyn Tts>, mut voice: VoiceSpec, tx: mpsc::Sender<TaskMsg>) {
    // Greetings are persona configuration: cacheable. Anything the model says never is.
    voice.cache = matches!(source, Source::Fixed(_));
    let ctx = Ctx { utt, tx };
    let started = Instant::now();
    let (stx, mut srx) = mpsc::channel::<(u16, Zeroizing<String>, Instant)>(8);

    let producer = async {
        let mut chunker = Chunker::new();
        let mut emit = |token: Zeroizing<String>| {
            let sentences = chunker.push(&token);
            (token, sentences)
        };
        match source {
            Source::Fixed(text) => {
                for w in text.split_inclusive(' ') {
                    let (tok, sentences) = emit(Zeroizing::new(w.to_string()));
                    if !ctx.send(ReplyEvent::Token(tok)).await {
                        return false;
                    }
                    for s in sentences {
                        if !ctx.send(ReplyEvent::SentenceEnd { end_utf16: s.end_utf16 }).await {
                            return false;
                        }
                        if stx.send((s.index as u16, s.text, Instant::now())).await.is_err() {
                            return false;
                        }
                    }
                }
            }
            Source::Llm(req) => {
                let ChatReq { model, persona, messages, temperature, num_ctx } = req;
                let mut stream = None;
                for attempt in 0..2 {
                    let r = ChatReq {
                        model: model.clone(),
                        persona: persona.clone(),
                        messages: messages.clone(),
                        temperature,
                        num_ctx,
                    };
                    match llm.chat(r).await {
                        Ok(s) => {
                            stream = Some(s);
                            break;
                        }
                        Err(e) if attempt == 1 || e == EngineError::ModelMissing => {
                            ctx.send(ReplyEvent::Failed { code: llm_code(&e) }).await;
                            return false;
                        }
                        Err(_) => {}
                    }
                }
                drop(messages);
                let Some(mut stream) = stream else { return false };
                while let Some(item) = stream.next().await {
                    match item {
                        Ok(LlmEvent::Token(t)) => {
                            let (tok, sentences) = emit(t);
                            if !ctx.send(ReplyEvent::Token(tok)).await {
                                return false;
                            }
                            for s in sentences {
                                if !ctx.send(ReplyEvent::SentenceEnd { end_utf16: s.end_utf16 }).await {
                                    return false;
                                }
                                if stx.send((s.index as u16, s.text, Instant::now())).await.is_err() {
                                    return false;
                                }
                            }
                        }
                        Ok(LlmEvent::Done { prompt_tokens, eval_tokens }) => {
                            let tokens = match (prompt_tokens, eval_tokens) {
                                (Some(a), Some(b)) => Some(a + b),
                                (a, b) => a.or(b),
                            };
                            ctx.send(ReplyEvent::LlmDone { tokens }).await;
                            break;
                        }
                        Err(e) => {
                            ctx.send(ReplyEvent::Failed { code: llm_code(&e) }).await;
                            return false;
                        }
                    }
                }
            }
        }
        if let Some(s) = chunker.finish() {
            if !ctx.send(ReplyEvent::SentenceEnd { end_utf16: s.end_utf16 }).await {
                return false;
            }
            if stx.send((s.index as u16, s.text, Instant::now())).await.is_err() {
                return false;
            }
        }
        drop(stx);
        true
    };

    let consumer = async {
        let mut timing_sent = false;
        while let Some((idx, text, at)) = srx.recv().await {
            let mut ok = false;
            for attempt in 0..2 {
                let t0 = Instant::now();
                match speak_sentence(&ctx, &*tts, &text, &voice, idx, &mut timing_sent, started, at, t0).await {
                    Ok(()) => {
                        ok = true;
                        break;
                    }
                    Err((e, sent_any)) => {
                        if attempt == 1 || sent_any {
                            ctx.send(ReplyEvent::Failed { code: tts_code(&e) }).await;
                            return false;
                        }
                    }
                }
            }
            if !ok {
                return false;
            }
        }
        true
    };

    let (p, c) = tokio::join!(producer, consumer);
    if p && c {
        ctx.send(ReplyEvent::Finished).await;
    }
}

#[allow(clippy::too_many_arguments)]
async fn speak_sentence(
    ctx: &Ctx,
    tts: &dyn Tts,
    text: &str,
    voice: &VoiceSpec,
    idx: u16,
    timing_sent: &mut bool,
    started: Instant,
    sentence_at: Instant,
    t0: Instant,
) -> Result<(), (EngineError, bool)> {
    let mut stream = tts.synth(text, voice).await.map_err(|e| (e, false))?;
    let mut frame: Zeroizing<Vec<i16>> = Zeroizing::new(Vec::with_capacity(OUT_FRAME));
    let mut first = true;
    let mut sent_any = false;
    let flush = |frame: &mut Zeroizing<Vec<i16>>| std::mem::replace(frame, Zeroizing::new(Vec::with_capacity(OUT_FRAME)));
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| (e, sent_any))?;
        let mut rest: &[i16] = &chunk;
        while !rest.is_empty() {
            let take = (OUT_FRAME - frame.len()).min(rest.len());
            frame.extend_from_slice(&rest[..take]);
            rest = &rest[take..];
            if frame.len() == OUT_FRAME {
                if !*timing_sent {
                    *timing_sent = true;
                    let ev = ReplyEvent::Timing {
                        llm_first_sentence_ms: sentence_at.duration_since(started).as_millis() as u64,
                        tts_first_chunk_ms: t0.elapsed().as_millis() as u64,
                    };
                    if !ctx.send(ev).await {
                        return Ok(());
                    }
                }
                let pcm = flush(&mut frame);
                if !ctx.send(ReplyEvent::Audio { sentence: idx, first, pcm }).await {
                    return Ok(());
                }
                first = false;
                sent_any = true;
            }
        }
    }
    if !frame.is_empty() {
        if !*timing_sent {
            *timing_sent = true;
            let ev = ReplyEvent::Timing {
                llm_first_sentence_ms: sentence_at.duration_since(started).as_millis() as u64,
                tts_first_chunk_ms: t0.elapsed().as_millis() as u64,
            };
            ctx.send(ev).await;
        }
        let pcm = flush(&mut frame);
        ctx.send(ReplyEvent::Audio { sentence: idx, first, pcm }).await;
    }
    Ok(())
}

#[cfg(test)]
mod prewarm_tests {
    use super::fixed_sentences;

    #[test]
    fn greeting_splits_into_the_sentences_tts_will_be_asked_for() {
        let s = fixed_sentences("Welcome. Pull up a chair; nothing you say here leaves the room.");
        let texts: Vec<&str> = s.iter().map(|t| t.trim()).collect();
        assert_eq!(texts, vec!["Welcome.", "Pull up a chair; nothing you say here leaves the room."]);
    }
}
