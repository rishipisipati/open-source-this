# 00 — Brief: Church of Zero Memory (slug `zeromemory`)

An open-source, fully local alternative inspired by **real-time AI voice-agent apps** (talk to an AI
persona by voice, with an expressive avatar and many voices). Never use the inspiring company's name,
logo, branding or copy anywhere in the project.

## Core experience
You pick a persona ("vessel"), press Call, and talk. The agent listens, thinks (local LLM via Ollama),
and answers out loud in its voice (Chatterbox TTS, including voices cloned from an uploaded clip),
while an avatar reacts in real time (listening / thinking / speaking, mouth/amplitude-driven).
You can interrupt it mid-sentence (barge-in). The moment the call ends, for any reason (hang-up,
tab closed, network drop, server idle timeout), **every trace of that conversation is wiped**: audio
buffers and the context window are zeroed in RAM, the LLM's cached context is dropped, and the next
call starts from nothing. The server sends a **wipe receipt** (counts only, never content) as the last
WebSocket message; the UI shows it in a short "Absolution" moment, then forgets it too.

## What users pay for (in the inspiring product)
Natural low-latency voice conversation; a reactive avatar; a large voice catalog / custom voices;
personas with personality.

## Why ours is BETTER (the three promises)
1. **Amnesia by construction, and provable.** No table, file or log line can hold conversation content:
   the schema has no place for it (a test asserts the table allowlist), tracing emits event counts
   only (a test runs a simulated call and asserts no utterance text reaches any log), buffers use
   `zeroize`, and each call returns a wipe receipt. The Vow screen shows live what the server holds.
2. **Runs entirely on your machine.** Ollama (any model you have pulled) + faster-whisper STT +
   Chatterbox TTS (MIT, watermarked output). No cloud account, no telemetry.
3. **Open personas and voices.** System prompt, model, temperature, voice and expressiveness are
   all visible and editable. Clone a voice from any uploaded clip (user's choice: no consent gate;
   Chatterbox's Perth watermark stays ON and cannot be disabled — say so in the UI and README).

## Architecture (domain logic in ONE place: the Rust API)
- **web/** Svelte 5: mic capture via AudioWorklet → PCM16 mono 16 kHz binary WS frames (20 ms);
  plays agent audio (PCM16 24 kHz chunks) with Web Audio; avatar driven by server state events +
  local output amplitude. Captions live only in component state and are cleared on hang-up. The UI
  never re-implements turn-taking/VAD logic beyond capture.
- **api/** Rust (Axum/Tokio/sqlx/Postgres): auth, personas, voices, engine status, and the **call
  actor** per WebSocket: energy-based VAD + endpointing, turn manager, barge-in (cancel LLM + TTS),
  sentence chunker (stream TTS per sentence), in-RAM context window with token cap, wipe + receipt.
  Engines behind traits `Stt`, `Llm`, `Tts`:
  - `local`: Ollama HTTP (`/api/chat` streaming; on wipe send `keep_alive: 0` when
    `ZEROMEMORY_WIPE_UNLOADS_MODEL=true`, default true, so the KV cache is freed) and the voice-engine.
  - `sim` (default in dev/tests/demo): deterministic STT (a text "say" control message, or audio →
    fixed phrases), scripted LLM persona replies streamed token by token, and TTS that synthesizes a
    speech-like waveform (formant-ish tones with syllable envelopes). Lets the whole UI work with no models.
- **voice-engine/** thin Python (FastAPI) sidecar, owned by Backend: `POST /stt` (faster-whisper),
  `POST /tts` (Chatterbox, streams PCM), `POST /voices/condition` (audio clip → conditioning blob),
  `GET /health`. No logging of content, no disk writes except model cache. Tested with fakes only
  (models can't be downloaded here).
- **Postgres** stores only: users, sessions, personas, voices (name, kind, conditioning blob, params).
  **No calls/messages/transcripts table exists.** Active calls live only in an in-memory registry.

## SCOPE BOX (hard caps)
- ≤ 40 REST endpoints (expect ~20; only what screens need) + ONE WebSocket `/api/calls/ws`
  documented in `handoff/arch/ws-protocol.md` (message types, binary frame format, close codes).
- 5 screens + sign-in:
  1. **Call** (main, signature): persona picker, big avatar, call controls (call / mute / hang up,
     Space = push-to-talk optional, Esc = hang up), live captions, latency chip, wipe receipt moment.
  2. **Personas**: list + editor drawer (name, greeting, system prompt, model from Ollama tags,
     temperature, voice, expressiveness 0–1). Test-call button.
  3. **Voices**: built-in presets + cloned voices; drag-and-drop upload (wav/mp3/m4a/ogg/webm,
     5–60 s, ≤ 10 MB), preview a sentence, rename, delete.
  4. **The Vow** (privacy proof): live active-call count and bytes resident per call (no content),
     the table allowlist check, log policy, the last wipe-receipts *count* since boot (not receipts).
  5. **Engines**: mode (local/sim), Ollama reachable + model list, voice-engine health, latency probe.
- Signature interaction: the **live call** (reactive avatar + barge-in + the wipe ritual on hang-up).
- Seed (env `ZEROMEMORY_SEED_DEMO=true`): demo admin; 4 personas (e.g. "Brother Null" — warm host;
  "Sister Lethe" — calm listener; "The Examiner" — Socratic questioner; "Night Shift" — playful
  late-night radio host); 4 built-in voice presets (Chatterbox default voice with different
  exaggeration / cfg_weight: Hushed, Warm, Bright, Fervent) — no bundled third-party audio.
- OUT of scope: call history/recordings/transcripts (by design, forever), video, multi-tenancy,
  admin/user management, imports/exports, phone/SIP, tool use/function calling, RAG/long-term memory,
  mobile apps, multiple languages beyond what Whisper does automatically.

## Quality bar
Distinctive, keyboard-first, dark-first UI with a full light theme; good empty states ("No vessels
yet" etc.); a11y (axe clean), visible focus, reduced-motion respected by the avatar.
Latency target (local mode, GPU): first audio < 1.2 s after end of speech; document honestly.
Security checklist per lead prompt; WS auth via the session cookie + Origin check on upgrade.
Upload size/duration limits enforced server-side; uploaded raw audio is never stored, only the
conditioning blob returned by the voice-engine (sim mode: a derived fingerprint of the clip).
