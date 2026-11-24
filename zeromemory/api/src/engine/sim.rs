//! The `sim` engines: deterministic, model-free, good enough to drive the whole UI.
//! - STT: each audio utterance becomes a fixed phrase (rotating by user turn); `say` bypasses STT.
//! - LLM: per-persona scripted replies by turn, streamed word by word.
//! - TTS: a speech-like PCM16 24 kHz waveform: 65 ms per char, ~180 ms syllables with raised-cosine
//!   envelopes, F0 with declination, harmonics shaped by 3 formants per syllable picked from a vowel
//!   table seeded by an FNV hash of the text. Same text + voice -> same samples.
//! - Conditioning: sha256 of the clip + 32 bytes of coarse band energies.
//!
//! These scripts are product fixtures, not conversation content; they still never reach a log.

use std::time::Duration;

use futures_util::stream;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use super::{
    BoxFut, ChatReq, Conditioning, EngineError, Llm, LlmEvent, LlmStream, PcmStream, Stt, Tts, UnloadOutcome,
    VoiceSpec, OUT_RATE,
};
use crate::domain::context::Role;

pub const STT_PHRASES: &[&str] = &[
    "Hello, is anyone there?",
    "I had a long day and I just want to talk.",
    "Do you remember what I said before?",
    "Tell me something kind.",
    "I think I am ready to go now.",
];

pub fn stt_phrase(index: usize) -> &'static str {
    STT_PHRASES[index % STT_PHRASES.len()]
}

const BROTHER_NULL: &[&str] = &[
    "Welcome, friend. Pull up a chair; the kettle is always on here, and nothing you say leaves the room.",
    "A long day deserves a soft landing. Tell me the part you keep turning over, and we will set it down together.",
    "I do not, and I never will. Each word lands, warms the room for a moment, and is gone. That is the kindness of this place.",
    "You showed up, which is the hardest part. That counts for more than you think.",
    "Then go gently. The door is open, and the room forgets you fondly.",
];

const SISTER_LETHE: &[&str] = &[
    "I am here. Take all the time you need.",
    "Mm. I am listening. Say as much or as little as you like.",
    "No. Each moment here is the first one. That is all right.",
    "You are allowed to rest. Breathe out slowly.",
    "Go in peace. This will not follow you.",
];

const EXAMINER: &[&str] = &[
    "Someone is. But tell me first: who are you hoping is listening?",
    "Long compared to what? What made this one longer than the rest?",
    "I keep nothing. So why does it matter to you whether I remember?",
    "Kindness on request. Would it still count if you had to ask for it?",
    "Ready. What would it take for you to be sure of that?",
];

const NIGHT_SHIFT: &[&str] = &[
    "You are live on the Night Shift, caller! Lines are open and the tape is not rolling. Ever.",
    "A long one, huh? Let me spin something slow while you tell me about it.",
    "Remember? Friend, this station broadcasts into the void. Zero archives, zero reruns.",
    "Here is one for the insomniacs: you are doing better than the static suggests.",
    "And that is the end of the segment. Stay weird, stay awake, and forget me fast.",
];

const GENERIC: &[&str] = &[
    "I am listening. Nothing said here is kept.",
    "Go on. I will forget it the moment we hang up.",
    "That makes sense. Tell me a little more.",
    "Thank you for saying that out loud.",
    "Whenever you are ready, we can end the call and let it all go.",
];

/// Scripted reply for a persona (by name) and 1-based user turn.
pub fn scripted_reply(persona: &str, turn: usize) -> &'static str {
    let script = match persona {
        "Brother Null" => BROTHER_NULL,
        "Sister Lethe" => SISTER_LETHE,
        "The Examiner" => EXAMINER,
        "Night Shift" => NIGHT_SHIFT,
        _ => GENERIC,
    };
    script[turn.saturating_sub(1) % script.len()]
}

/// Every fixed string the sim can emit (G3 asserts none reaches a log).
pub fn all_fixture_strings() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = STT_PHRASES.to_vec();
    for s in [BROTHER_NULL, SISTER_LETHE, EXAMINER, NIGHT_SHIFT, GENERIC] {
        v.extend_from_slice(s);
    }
    v
}

pub struct Sim {
    delays: bool,
}

impl Sim {
    pub fn new(delays: bool) -> Self {
        Sim { delays }
    }
    async fn pause(&self, ms: u64) {
        if self.delays {
            tokio::time::sleep(Duration::from_millis(ms)).await;
        }
    }
}

impl Stt for Sim {
    fn transcribe<'a>(&'a self, _pcm: &'a [i16], index: usize) -> BoxFut<'a, Result<Zeroizing<String>, EngineError>> {
        Box::pin(async move {
            self.pause(80).await;
            Ok(Zeroizing::new(stt_phrase(index).to_string()))
        })
    }
}

impl Llm for Sim {
    fn chat(&self, req: ChatReq) -> BoxFut<'_, Result<LlmStream, EngineError>> {
        let delays = self.delays;
        Box::pin(async move {
            let turn = req.messages.iter().filter(|m| m.role == Role::User).count().max(1);
            let reply = scripted_reply(&req.persona, turn);
            let chars = req.messages.iter().map(|m| m.content.chars().count() as u64).sum::<u64>();
            // Tokens: each word with its trailing space, so concatenation == reply.
            let n = reply.split_inclusive(' ').count();
            let s = stream::unfold(0usize, move |i| async move {
                if i > n {
                    return None;
                }
                if delays {
                    tokio::time::sleep(Duration::from_millis(if i == 0 { 250 } else { 30 })).await;
                }
                if i == n {
                    let ev = LlmEvent::Done {
                        prompt_tokens: Some(chars.div_ceil(4)),
                        eval_tokens: Some((reply.chars().count() as u64).div_ceil(4)),
                    };
                    return Some((Ok(ev), i + 1));
                }
                let word = reply.split_inclusive(' ').nth(i).unwrap_or("");
                Some((Ok(LlmEvent::Token(Zeroizing::new(word.to_string()))), i + 1))
            });
            Ok(Box::pin(s) as LlmStream)
        })
    }

    fn unload<'a>(&'a self, _model: &'a str) -> BoxFut<'a, UnloadOutcome> {
        Box::pin(async { UnloadOutcome::NotSupported })
    }
}

impl Tts for Sim {
    fn synth<'a>(&'a self, text: &'a str, voice: &'a VoiceSpec) -> BoxFut<'a, Result<PcmStream, EngineError>> {
        Box::pin(async move {
            self.pause(120).await;
            let mut synth = SimVoice::new(text, voice, OUT_RATE);
            let s = stream::iter(std::iter::from_fn(move || synth.next_chunk(960).map(Ok)));
            Ok(Box::pin(s) as PcmStream)
        })
    }

    fn condition<'a>(&'a self, clip: &'a [u8]) -> BoxFut<'a, Result<Conditioning, EngineError>> {
        Box::pin(async move { Ok(sim_conditioning(clip)) })
    }
}

/// sha256(clip) || 32 coarse band energies (mean |byte - 128| per 1/32 of the clip).
pub fn sim_conditioning(clip: &[u8]) -> Conditioning {
    let mut blob = Zeroizing::new(Vec::with_capacity(64));
    blob.extend_from_slice(&Sha256::digest(clip));
    let seg = clip.len().div_ceil(32).max(1);
    for i in 0..32 {
        let part = clip.get(i * seg..((i + 1) * seg).min(clip.len())).unwrap_or(&[]);
        let e = if part.is_empty() {
            0
        } else {
            (part.iter().map(|&b| u64::from(b.abs_diff(128))).sum::<u64>() / part.len() as u64).min(255) as u8
        };
        blob.push(e);
    }
    let sha: [u8; 32] = Sha256::digest(blob.as_slice()).into();
    Conditioning { blob, sha256: sha, by: "sim" }
}

fn fnv1a(data: &[u8], salt: u64) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ salt;
    for &b in data {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// (F1, F2, F3) in Hz for a, e, i, o, u, schwa.
const VOWELS: [(f32, f32, f32); 6] =
    [(730.0, 1090.0, 2440.0), (530.0, 1840.0, 2480.0), (270.0, 2290.0, 3010.0), (570.0, 840.0, 2410.0), (300.0, 870.0, 2240.0), (500.0, 1500.0, 2500.0)];

struct Syllable {
    formants: (f32, f32, f32),
    voiced: bool,
}

/// Incremental speech-like synthesizer (also used at 16 kHz for the latency probe's clip).
pub struct SimVoice {
    rate: f32,
    total: usize,
    pos: usize,
    syl_len: usize,
    syllables: Vec<Syllable>,
    base_f0: f32,
    depth: f32,
    seed: f32,
    phase: f32,
}

impl SimVoice {
    pub fn new(text: &str, voice: &VoiceSpec, rate: usize) -> Self {
        let chars: Vec<char> = text.chars().collect();
        let n_chars = chars.len().max(1);
        let total = n_chars * 65 * rate / 1000;
        let syl_len = (180 * rate / 1000).max(1);
        let per_char = (65 * rate / 1000).max(1);
        let n_syl = total.div_ceil(syl_len);
        let syllables = (0..n_syl)
            .map(|s| {
                let c = chars.get((s * syl_len) / per_char).copied().unwrap_or(' ');
                let h = fnv1a(text.as_bytes(), s as u64);
                Syllable { formants: VOWELS[(h % VOWELS.len() as u64) as usize], voiced: c.is_alphanumeric() }
            })
            .collect();
        let exag = voice.exaggeration.clamp(0.25, 2.0) as f32;
        let pitch = ((1.0 - voice.cfg_weight as f32) * 0.6 + (exag - 0.25) / 1.75 * 0.4).clamp(0.0, 1.0);
        let clone_shift = voice.sha256.map_or(0.0, |h| (f32::from(h[0]) / 255.0 - 0.5) * 20.0);
        SimVoice {
            rate: rate as f32,
            total,
            pos: 0,
            syl_len,
            syllables,
            base_f0: 110.0 + 80.0 * pitch + clone_shift,
            depth: 8.0 + 12.0 * exag,
            seed: (fnv1a(text.as_bytes(), 7) % 628) as f32 / 100.0,
            phase: 0.0,
        }
    }

    pub fn total_samples(&self) -> usize {
        self.total
    }

    pub fn next_chunk(&mut self, n: usize) -> Option<Zeroizing<Vec<i16>>> {
        if self.pos >= self.total {
            return None;
        }
        let end = (self.pos + n).min(self.total);
        let mut out = Zeroizing::new(Vec::with_capacity(end - self.pos));
        let two_pi = std::f32::consts::TAU;
        for i in self.pos..end {
            let progress = i as f32 / self.total as f32;
            let f0 = self.base_f0 * (1.0 - 0.18 * progress) + self.depth * (two_pi * 1.5 * progress + self.seed).sin();
            self.phase = (self.phase + two_pi * f0 / self.rate) % two_pi;
            let s = &self.syllables[(i / self.syl_len).min(self.syllables.len() - 1)];
            let p = (i % self.syl_len) as f32 / self.syl_len as f32;
            let env = if !s.voiced || p > 0.85 { 0.0 } else { 0.5 - 0.5 * (two_pi * p / 0.85).cos() };
            let mut acc = 0.0f32;
            let mut norm = 0.0f32;
            if env > 0.0 {
                let k_max = ((self.rate * 0.45).min(3500.0) / f0).floor().clamp(1.0, 24.0) as usize;
                let (f1, f2, f3) = s.formants;
                for k in 1..=k_max {
                    let fk = k as f32 * f0;
                    let w = 1.0 / (1.0 + ((fk - f1) / 90.0).powi(2))
                        + 0.6 / (1.0 + ((fk - f2) / 120.0).powi(2))
                        + 0.3 / (1.0 + ((fk - f3) / 160.0).powi(2));
                    acc += w * (k as f32 * self.phase).sin();
                    norm += w;
                }
            }
            let v = if norm > 0.0 { env * acc / norm } else { 0.0 };
            out.push((v * 0.35 * 32767.0).clamp(-32768.0, 32767.0) as i16);
        }
        self.pos = end;
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::context::Msg;
    use futures_util::StreamExt;

    fn preset() -> VoiceSpec {
        VoiceSpec { exaggeration: 0.5, cfg_weight: 0.5, conditioning: None, sha256: None, conditioned_by: None, cache: false, preset: None }
    }

    #[tokio::test]
    async fn tts_is_deterministic_and_sized_by_text() {
        let sim = Sim::new(false);
        let v = preset();
        let mut a = Vec::new();
        let mut s = sim.synth("Hello there.", &v).await.unwrap();
        while let Some(c) = s.next().await {
            a.extend_from_slice(&c.unwrap());
        }
        assert_eq!(a.len(), 12 * 65 * 24);
        assert!(a.iter().any(|&x| x.abs() > 2000), "audible");
        let mut b = Vec::new();
        let mut s = sim.synth("Hello there.", &v).await.unwrap();
        while let Some(c) = s.next().await {
            b.extend_from_slice(&c.unwrap());
        }
        assert_eq!(a, b);
        let hi = VoiceSpec { exaggeration: 1.2, cfg_weight: 0.3, ..preset() };
        let mut c = Vec::new();
        let mut s = sim.synth("Hello there.", &hi).await.unwrap();
        while let Some(x) = s.next().await {
            c.extend_from_slice(&x.unwrap());
        }
        assert_ne!(a, c, "voice params shift pitch");
    }

    #[tokio::test]
    async fn llm_streams_script_word_by_word() {
        let sim = Sim::new(false);
        let req = ChatReq {
            model: "sim".into(),
            persona: "Sister Lethe".into(),
            messages: vec![Msg { role: Role::User, content: Zeroizing::new("hi".into()) }],
            temperature: 0.8,
            num_ctx: 4096,
        };
        let mut s = sim.chat(req).await.unwrap();
        let mut text = String::new();
        let mut done = false;
        while let Some(ev) = s.next().await {
            match ev.unwrap() {
                LlmEvent::Token(t) => text.push_str(&t),
                LlmEvent::Done { .. } => done = true,
            }
        }
        assert!(done);
        assert_eq!(text, scripted_reply("Sister Lethe", 1));
        assert_eq!(scripted_reply("Unknown", 6), GENERIC[0]);
        assert_eq!(stt_phrase(5), STT_PHRASES[0]);
    }

    #[test]
    fn conditioning_fingerprint() {
        let c = sim_conditioning(&[1u8; 1000]);
        assert_eq!(c.blob.len(), 64);
        assert_eq!(c.by, "sim");
        let d = sim_conditioning(&[2u8; 1000]);
        assert_ne!(c.sha256, d.sha256);
    }
}
