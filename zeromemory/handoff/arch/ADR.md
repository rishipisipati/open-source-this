# ADR: Church of Zero Memory architecture (ARCH, FROZEN 2026-11-24)
Status: accepted. Scale target: one household or small team (~500 users, ~100k records, a few concurrent calls on
one GPU). That scale buys no queues, caches, brokers or extra services. Contract: openapi.yaml, ws-protocol.md, schema.sql.

## 1. Boundaries
- **web/** (Svelte): capture (AudioWorklet -> PCM16 16 kHz, 20 ms), playback (24 kHz chunks, Web Audio), Vessel driven by
  `state` events + local amplitude. No turn-taking, VAD, chunking or context logic in the browser.
- **api/** (Rust, Axum): the ONLY place with domain logic. `src/domain/` (pure, unit-tested): `vad` (energy VAD +
  endpointing), `turn` (turn manager state machine: connecting/listening/thinking/speaking/interrupted/wiping), `bargein`,
  `chunker` (sentence chunking), `context` (window with token cap, oldest turns dropped first, system prompt kept),
  `wipe` (receipt counting), `voice` (expressiveness -> exaggeration), `vow` (allowlists). `src/call/`: the per-socket actor
  (one tokio task owning all call state; engine I/O in child tasks talking over bounded channels). `src/engine/`: traits + impls.
- **voice-engine/** (Python FastAPI sidecar): stateless model host for STT/TTS/conditioning. No domain logic.
- **Ollama**: LLM over HTTP (`/api/chat` streaming, `/api/tags`, `/api/generate` for unload). Not ours; see section 7.
- **Postgres**: users, sessions, personas, voices. Nothing from a call, ever.

## 2. Engines
`Arc<dyn Stt>`, `Arc<dyn Llm>`, `Arc<dyn Tts>` (boxed futures/streams, so they are object-safe), chosen per call from the
mode at ticket time (`EngineSet::for_mode`); an open call keeps its set if the mode is switched.
- `Stt::transcribe(&[i16] 16 kHz) -> Zeroizing<String>`; `Llm::chat(ChatReq{model, messages, temperature, num_ctx})
  -> Stream<Token>`, `Llm::unload(model) -> UnloadOutcome`; `Tts::synth(text, &VoiceSpec) -> Stream<PcmChunk 24 kHz>`,
  `Tts::condition(clip bytes) -> Conditioning{blob, sha256, duration_ms}`; each impl has `health()`.
- **local**: Ollama (`stream: true`, `keep_alive: "5m"` during a call, `options.num_ctx` = context cap) + voice-engine.
- **sim** (default in dev, tests, demo; no models): STT maps `say` text through and each audio utterance to a fixed phrase
  (list index = user turn); LLM replies from a per-persona script (the 4 seed personas have their own, others a generic one)
  selected by turn, streamed word by word; TTS synthesizes a speech-like waveform: 65 ms per char, ~180 ms syllables with
  raised-cosine envelopes, F0 110-190 Hz with declination, harmonics shaped by 3 formants picked per syllable from a vowel
  table seeded by an FNV hash of the text (same text -> same samples, so tests can assert lengths). Conditioning = sha256
  of the clip + 32 bytes of coarse band energies. Realistic delays (STT 80 ms, first token 250 ms, 30 ms/token, TTS 120 ms)
  unless `ZEROMEMORY_SIM_DELAYS=false` (tests). The probe, previews, clones and full calls all work in sim.

## 3. voice-engine HTTP API (internal network only, no published port, no auth)
- `POST /stt`: body `application/octet-stream` PCM16 LE mono 16 kHz, <= 30 s (960,000 B) -> `{text, language, duration_ms, proc_ms}`.
- `POST /tts`: `{text <= 400 chars, exaggeration, cfg_weight, voice: null | {sha256, conditioning_b64?}}` -> chunked
  `application/octet-stream` PCM16 LE mono 24 kHz (`X-Sample-Rate: 24000`), streamed as generated. If `sha256` is not in
  its RAM LRU (8 voices) and no blob was sent: 409 `voice_not_loaded`; the API resends once with the blob.
- `POST /voices/condition`: raw clip bytes (<= 10 MB) -> `application/octet-stream` blob + `X-Clip-Duration-Ms`, `X-Sha256`;
  422 unreadable or outside 5-60 s. `GET /health` -> `{stt{ready,model,device}, tts{ready,model,device,watermark: true}, version}`.
- Rules: uvicorn `access_log=False`, log level warning, never log bodies; read-only root fs (model cache volume only);
  one `asyncio.Semaphore(1)` per model (one GPU); API timeouts: STT 10 s, TTS first byte 5 s, condition 30 s, health 1.5 s.

## 4. Auth (template, unchanged)
users + argon2id; server-side sessions (sha256 token hash) in an HttpOnly SameSite=Lax cookie; Origin-check CSRF on unsafe
methods; login rate limiter. Additions: the WS upgrade checks Origin explicitly (it is a GET, so CSRF middleware skips it:
cross-site WebSocket hijacking), the cookie, and a single-use ticket bound to the session token hash. The actor re-checks
its session every 60 s; logout closes that user's call with 4003. No roles: every user may switch the engine mode.

## 5. State ownership
| Where | What | Lifetime |
|---|---|---|
| Postgres | users, sessions, personas, voices (presets + clone blobs <= 2 MiB) | until deleted (hard delete) |
| API RAM, global | ticket store (sha256(ticket) -> user, session hash, persona, expiry), call registry (call_id -> user, model, atomic byte counters, cancel token), engine mode, wipes_since_boot, booted_at, probe mutex | process |
| Call actor RAM only | persona + voice blob copies, mic ring + utterance + pre-roll buffers, context window, in-flight STT/LLM/TTS text and audio, outbound queue | the call; wiped W1-W7 |
| voice-engine RAM | weights; LRU of decoded conditionals (voice identity, not call content); per-request audio/text | request / LRU |
| Ollama RAM/VRAM | weights + KV cache | unloaded at wipe (keep_alive 0) |
| Browser | captions (component state), playback/worklet buffers, receipt during Absolution | cleared on wipe / hold end |

## 6. Amnesia guarantees and their tests (Backend writes these; each must stay green)
| # | Guarantee | Test |
|---|---|---|
| G1 | No table/column can hold a conversation | `tests/privacy.rs`: information_schema tables and columns equal the allowlists in schema.sql exactly |
| G2 | A call writes nothing to Postgres | same file: content hash of every table (sessions minus last_seen_at) equal before/after a full sim call |
| G3 | No utterance text reaches any log | `tests/privacy_logs.rs` (own binary): global TRACE subscriber for all targets (tower_http, hyper, reqwest, sqlx, tungstenite) captures to a buffer; a sim call over a real socket with a `say` canary + audio frames; assert canary, sim STT phrases, scripted replies, greeting and the ticket never appear |
| G4 | Buffers are zeroized, without stray copies | unit tests in `call/`: `Zeroizing<Vec<i16>>` preallocated to max size (never grows, so no realloc copies); a test hook reads buffers after W4 and asserts all zero; `audio_bytes_zeroed` = bytes in + out |
| G5 | LLM cache dropped | fake Ollama (axum on a random port): `POST /api/generate {model, keep_alive: 0}` arrives after hangup, socket drop, idle timeout (`tokio::time::pause`); `deferred` with two calls on one model |
| G6 | No bodies or query strings logged | TraceLayer `make_span_with` = method + matched path (no URI, query, headers), no body hooks; filter directives for hyper, h2, reqwest, tungstenite, tower_http, sqlx clamped to info at startup (reported in Vow `logs`); a test reads `web/nginx.conf` and asserts `access_log off` in the WS location and no `$request`, `$request_uri`, `$args`, `$query_string` in any log_format |
| G7 | No files written | API and voice-engine read-only root fs in compose; a test greps api/src for `fs::write`, `File::create`, `OpenOptions` |
| G8 | Every end cause wipes and reports | `tests/calls.rs`: per cause in ws-protocol section 6, `wiped` is last, counts right, registry empty, wipes_since_boot + 1 |
Upload clips: streamed into a `Zeroizing<Vec<u8>>` capped at 10 MB, sniffed + demuxed for duration (symphonia: wav, mp3,
isomp4/aac, ogg, mkv/webm; demux only, no decode), conditioned, zeroized; never touch disk (nginx: see section 9).

## 7. Where the guarantee stops (document in README and on The Vow)
- **Swap**: pages may be swapped before a wipe. Mitigate: swap off or encrypted swap; compose `mem_swappiness: 0`.
- **Core dumps**: API sets `RLIMIT_CORE=0` and `PR_SET_DUMPABLE=0` at start (also blocks same-uid ptrace); compose `ulimits: core: 0`.
- **Copies we do not own**: hyper/reqwest/serde/tungstenite internal buffers, Python strings in the voice-engine (immutable),
  CUDA tensors and VRAM, kernel socket buffers: freed, not zeroed. Zeroize narrows exposure; it is not forensics-proof.
- **Ollama**: `OLLAMA_DEBUG=1` logs prompts and the API cannot detect it; unload frees but does not zero VRAM. Say so on Engines.
- **Browser**: JS heap, extensions, OS audio stack. Frontend clears state, stops tracks, closes the AudioContext; GC is not ours.
- **Postgres** (voices only, never calls): deleted blobs persist in dead tuples/WAL until vacuum and WAL recycling.

## 8. Numeric representation
Audio: PCM16 LE signed i16 everywhere on the wire and in buffers; 16 kHz mono in (STT native), 24 kHz mono out (Chatterbox
native), no server-side resampling; f32 only transiently inside VAD math. Durations: integer ms (`u64`, monotonic `Instant`
in the actor); timestamps RFC3339 / timestamptz. Byte and token counts: integers. dB/levels: f32. temperature, expressiveness,
exaggeration, cfg_weight: f64 rounded to 2 dp on write. Effective exaggeration = clamp(voice x (0.5 + expressiveness), 0.25, 2.0).
Caption offsets: UTF-16 code units (what JS `slice` uses).

## 9. Template adjustments (adjust, never rebuild)
- nginx: `location = /api/calls/ws` (Upgrade/Connection headers, `proxy_read_timeout 60s`, `proxy_buffering off`, `access_log off`);
  `location = /api/voices` (`client_max_body_size 11m`, `client_body_buffer_size 11m`, `proxy_request_buffering off`, so clips
  never land in client_body_temp); global `log_format privacy '$remote_addr [$time_local] "$request_method $uri" $status $body_bytes_sent $request_time'`;
  Permissions-Policy `microphone=(self)`. CSP `connect-src 'self'` covers same-origin ws(s); load the AudioWorklet from a file, not a blob URL.
- API: `DefaultBodyLimit` 11 MB on POST /api/voices only; 60 s timeout there; AppError gains 413 and 503 (`slug`) variants.
  Env: `ZEROMEMORY_ENGINE_MODE` (sim), `_OLLAMA_URL`, `_VOICE_ENGINE_URL`, `_WIPE_UNLOADS_MODEL` (true), `_MAX_CALLS` (2),
  `_CONTEXT_TOKENS` (4096), `_IDLE_MS` (300000), `_MAX_CALL_MS` (3600000), `_STT_PARTIALS` (false), `_SIM_DELAYS` (true).

## 10. Top 3 risks at 10x
1. **GPU contention**: one GPU holds roughly 2 real-time calls inside the 1.2 s target. Hard cap `ZEROMEMORY_MAX_CALLS` (503
   at-capacity at ticket time), per-engine semaphores, no queue; the probe measures it. Honest latency numbers in README.
2. **Unload thrash**: keep_alive 0 per wipe makes every call cold-load the model (2-10 s spent in `connecting`) and would evict
   a model another call is using. Refcounted unload (`deferred`), and the documented `kept` setting for people who prefer speed.
3. **Singleton RAM state**: tickets, registry, one-call-per-user and Vow counts live in one process; two API replicas break
   admission and The Vow. Run exactly one API task (compose 1 replica, ECS desiredCount 1). Not a reason for Redis.
Storage is not a risk: 100k rows are trivial; blob caps bound clones to 40 MiB/user (realistically ~1 GB total).

## 11. Flow -> endpoint (gate: every screen flow has an endpoint, every endpoint has a screen)
| Screen / flow | Endpoint(s) |
|---|---|
| Sign-in; app boot; sign out | POST /api/auth/login; GET /api/auth/me; POST /api/auth/logout |
| Top bar engine-mode chip (all screens) | GET /api/health |
| Call: persona picker, empty state, "This call" facts (voice, model) | GET /api/personas |
| Call: start (mic denied is client-only; server down / engine down / other tab / busy) | POST /api/calls/tickets -> WS /api/calls/ws |
| Call: live states, captions, latency chip, resident bytes, mute, PTT, typed `say`, hang up, Absolution | WS (state, caption, metrics, resident, mute/ptt/say/hangup, wiped) |
| Personas: list; create; edit; delete | GET /api/personas; POST /api/personas; PATCH /api/personas/{id}; DELETE /api/personas/{id} |
| Personas: Model select; Voice select + Preview; Test call | GET /api/engines; GET /api/voices + GET /api/voices/{id}/preview; POST /api/calls/tickets |
| Voices: list; upload; rename; delete; preview | GET /api/voices; POST /api/voices; PATCH /api/voices/{id}; DELETE /api/voices/{id}; GET /api/voices/{id}/preview |
| The Vow: four panels, 2 s poll, refresh | GET /api/vow |
| Engines: status cards; mode Segmented; latency probe | GET /api/engines; PUT /api/engines/mode; POST /api/engines/probe |
Gate check (done): all 18 REST endpoints + the WS appear above; all 5 screens + sign-in have every flow mapped. PASS.
