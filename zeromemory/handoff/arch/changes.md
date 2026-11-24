
## 2026-11-24 (lead, after first real-model runs on a Mac)
- voice-engine loads + warms both models at startup (`VOICE_PRELOAD`), /health never touches torch;
  `ready` = loaded. Ticket admission returns 503 "still loading" until then. Timeouts: TTS first byte 45 s,
  STT 30 s, health 3 s.
- Default TTS is Chatterbox Turbo (`VOICE_TTS_MODEL=turbo|standard`); conditioning blobs carry the model id;
  a clone made with the other model speaks in the default voice (`X-Voice-Fallback: model-mismatch`).
- Render cache: `/tts` accepts `cache: true`, set by the API ONLY for the preview phrase and persona greetings
  (configuration, never conversation; tested). Stored under /models/renders. The API prewarms all previews and
  greetings whenever the voice engine becomes ready and after persona/voice edits (`src/prewarm.rs`).

## 2026-11-24 (lead): speech engine switched to Pocket TTS, cloning off
- Measured on an M-series Mac: Chatterbox Turbo needed 4-12x real time on MPS and 2.7-5x on CPU. Rishi chose
  Kyutai Pocket TTS (CPU, streaming, ~6x faster than real time) and to switch voice cloning off for now.
- voice-engine 0.3.0: `/tts` streams chunks as generated (first chunk awaited so errors stay a clean 500;
  stop event on client hang-up), takes `preset` (built-in voice name -> catalog voice, `VOICE_PRESETS`),
  warms every preset voice at boot; `/voices/condition` answers 501; health reports watermark false, cloning false.
- API: `VoiceSpec.preset` from the voice row; `POST /api/voices` -> 409 `cloning-disabled` unless
  `ZEROMEMORY_VOICE_CLONING=true`; Engines status reports the engine's real watermark flag.
- Web: Voices screen shows a "cloning is off" note instead of the upload zone (`CLONING_ENABLED` const).
