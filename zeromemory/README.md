# Church of Zero Memory

> Talk out loud to an AI persona that runs entirely on your own machine and forgets you the moment you hang up.

![Mid-call, dark theme](docs/screenshots/call-dark.png)

## What it is
Church of Zero Memory is a self-hosted, real-time voice agent. You pick a persona (a "vessel"), press
**Call** and talk. Whisper transcribes you, a local Ollama model thinks, Kyutai's Pocket TTS answers out loud in the
persona's voice (streamed as it is generated), and an animated avatar listens, thinks and speaks with you. You can interrupt it
mid-sentence. When the call ends for any reason (hang-up, closed tab, dropped network, idle timeout or
server shutdown), the server zeroes the audio buffers and the context window, tells Ollama to drop its
cached context, and sends a **wipe receipt** that contains counts only. The next call starts from nothing.

## Inspiration
Category: real-time AI voice-agent apps (consumer AI personas you talk to by voice, with expressive
avatars and a catalog of voices). This is an open-source alternative inspired by that category. It shares
no code, branding or assets with any product in it.

## Better than the usual
- **Amnesia by construction, and it is tested.** There is no table, file or log line that could hold a
  conversation. A test asserts the exact table *and* column allowlist (G1). Another runs a full call with
  TRACE logging captured and fails if any utterance, reply, greeting or ticket shows up (G3). Every call
  buffer is `Zeroizing`, every way a call can end runs the same wipe steps W1–W7 (G8), and the receipt's
  "audio zeroed" figure is checked against bytes in plus bytes out (G4). Core dumps and ptrace are
  disabled in the API process.
- **Fully local.** It uses any model you've pulled into Ollama, faster-whisper for speech-to-text and
  Pocket TTS (MIT code, ~100M parameters, built for CPUs) for speech. There is no cloud account and no telemetry. A **sim engine** runs the
  whole product with no models at all: scripted persona replies and a speech-like synthetic voice.
- **Open personas and voices.** System prompt, model, temperature and voice are all on screen and
  editable. Four built-in voices map to Pocket TTS catalog voices (`VOICE_PRESETS` changes the mapping).
- **The Vow screen shows what the server holds right now**: open calls and the bytes each one keeps in
  RAM (never content), the table allowlist check, and how many wipes have run since boot.

## Screenshots
| Light | Dark |
|---|---|
| ![Call, light](docs/screenshots/call-light.png) | ![Call, dark](docs/screenshots/call-dark.png) |
| ![Personas](docs/screenshots/personas-dark.png) | ![The Vow](docs/screenshots/vow-dark.png) |

After hang-up, the vessel collapses while the call is wiped:
![Wiping](docs/screenshots/absolution-dark.png)

## Architecture
```
browser ──WS (PCM16 16 kHz up / 24 kHz down + JSON events)──► api (Rust) ──► Ollama  (/api/chat, keep_alive:0 on wipe)
   │                                                            │
   └── REST (personas, voices, engines, vow, tickets) ─────────►├──► voice-engine (Python: faster-whisper STT, Pocket TTS)
                                                                └──► Postgres (users, sessions, personas, voices — nothing else)
```
- **api/** is Rust (Axum 0.8, Tokio, sqlx 0.8, Postgres 16), and all domain logic lives here.
  - `src/domain/` holds the pure logic: energy VAD and endpointing, the turn manager, barge-in, the
    sentence chunker, the token-capped context window and the wipe plan.
  - `src/call/` runs one actor per WebSocket, holding all conversation state in RAM.
  - `src/engine/` defines the `Stt`/`Llm`/`Tts` traits with `local` and `sim` implementations.
  - Auth uses argon2id and server-side sessions in an HttpOnly cookie. CSRF is blocked by an Origin
    check, which also runs on the WebSocket upgrade, and the login rate limit fails closed. Calls open
    with single-use 30-second tickets.
- **voice-engine/** is a thin FastAPI sidecar (`/stt`, `/tts` streaming, `/health`). It loads and warms
  everything at startup, turns access logs off and holds no conversation state.
- **web/** is Svelte 5 (runes), TypeScript strict and Tailwind 4.
  - It captures the mic with an AudioWorklet and plays audio through a Web Audio scheduler that drops
    stale chunks on barge-in.
  - The SVG avatar has 7 states and a reduced-motion fallback.
  - Captions live only in component state.
- **Contracts:**
  - REST: `handoff/arch/openapi.yaml`. It has 18 endpoints, every response is validated in tests, and a
    coverage test requires every operation to be tested.
  - Call socket: `handoff/arch/ws-protocol.md`.
  - Design notes: `handoff/arch/ADR.md`.
- **Design history:** `handoff/` (brief, design spec and mockups, contract, lane status files, review).

## Run it
### 1. Run the LLM natively, outside Docker
Ollama runs on your machine, not in a container, so it can use the GPU (Metal on Apple Silicon, CUDA
on Linux and Windows). Inside Docker on a Mac it is CPU-only and replies are several times slower.
```bash
# macOS / Windows: install and open the Ollama app (ollama.com/download)
# Linux: curl -fsSL https://ollama.com/install.sh | sh
ollama pull llama3.2:3b
curl -s http://localhost:11434/api/version      # prints a version when Ollama is up
```
- **Linux only:** the containers reach the host through the Docker bridge, so Ollama has to listen on
  more than 127.0.0.1. Run `sudo systemctl edit ollama`, add `[Service]` and
  `Environment="OLLAMA_HOST=0.0.0.0:11434"`, then run `sudo systemctl restart ollama`. Ollama has no
  authentication, so keep port 11434 closed to other machines with your firewall. Docker Desktop on Mac
  and Windows needs no change.
- Keep `OLLAMA_DEBUG` unset, because it logs prompts.

### 2. Start everything else with Docker compose
```bash
cp .env.example .env
docker compose up --build        # http://localhost:8080 · admin@zeromemory.dev / zeromemory-demo-2026
```
Compose runs Postgres, the API, nginx serving the web app and the voice-engine. The API reaches your
native Ollama at `http://host.docker.internal:11434` (change it with `ZEROMEMORY_COMPOSE_OLLAMA_URL`
in `.env`). The first start downloads the speech models (about 3 GB). Set
`ZEROMEMORY_ENGINE_MODE=sim` in `.env` to try the app with no models, or switch modes at runtime on the
**Engines** screen. For a GPU, build the voice-engine with the CUDA build argument (see `.env.example`).
If calls can't reach the model, check that `curl http://localhost:11434/api/version` works on the
host, that the model is pulled (`ollama list`), and on Linux the `OLLAMA_HOST` setting above.

**Ollama in Docker instead.** For example, on a GPU server with the NVIDIA Container Toolkit, or for a
fully containerised setup:
```bash
ZEROMEMORY_COMPOSE_OLLAMA_URL=http://ollama:11434 docker compose --profile ollama up --build
```
This also starts a one-shot service that pulls `llama3.2:3b`. On a Mac this path is CPU-only.

**Everything is loaded before you need it.** At startup the voice-engine downloads (first start only),
loads and warms up Whisper, Pocket TTS and every preset voice, then the API renders every voice preview and every
persona greeting once and the voice-engine keeps them on disk. After that, previews play instantly and a
call's greeting starts at once; on later boots it is all cache hits. Until the models are ready,
**Call** answers "The voice engine is still loading its models". Watch it with
`docker compose logs -f voice-engine` ("warm-up done") and `docker compose logs -f api` (`prewarm_done`).

Only configuration audio is cached (the fixed preview phrase and persona greetings, flagged by the API
and tested); nothing said in a call is ever written. Live replies are streamed: Pocket TTS sends the first
audio of a sentence after roughly 0.2 s instead of synthesizing the whole sentence first.

### On a Mac: run the voice-engine natively too (fastest)
With Ollama already running natively (step 1), you can also run the voice-engine natively on the CPU.
Pocket TTS is built for CPUs, and Whisper int8 is faster there than on the experimental Metal backend.
Keep only Postgres, the API and the web app in Docker:
```bash
# voice-engine (Python 3.11 or 3.12) on CPU; VOICE_STT_DEVICE=mps opts Whisper into the GPU
cd voice-engine && python3.11 -m venv .venv && source .venv/bin/activate
pip install -r requirements.txt
VOICE_HOST=0.0.0.0 python app.py              # first start downloads the models; wait for "warm-up done on cpu"
# 0.0.0.0 so the API container can reach it via host.docker.internal; it is unauthenticated, so keep the
# macOS firewall on (or use a trusted network). Each request logs timing lines (numbers only).
# then, from the project root, everything else pointed at the native voice-engine:
docker compose -f docker-compose.yml -f docker-compose.mac.yml up --build db api web
```

### Native
```bash
createdb zeromemory
cd api && DATABASE_URL=postgres://localhost/zeromemory ZEROMEMORY_SEED_DEMO=true \
  DEMO_ADMIN_EMAIL=admin@zeromemory.dev DEMO_ADMIN_PASSWORD=zeromemory-demo-2026 \
  APP_ORIGIN=http://localhost:5173 COOKIE_SECURE=false ZEROMEMORY_ENGINE_MODE=sim cargo run
cd web && npm install && API_PROXY_TARGET=http://localhost:8080 npm run dev   # http://localhost:5173
# local mode: run `ollama serve` and voice-engine (`pip install -r requirements.txt && uvicorn app:app --port 8000`)
```

## Tests
```bash
cd api && cargo test                 # unit + integration + privacy G1–G8 + WS sim calls + contract coverage (Postgres via TEST_DATABASE_URL)
cd voice-engine && python -m pytest -q                       # fakes for the models
cd web && npm run check && npm run lint && npm run test:e2e  # Playwright e2e + axe (light & dark) vs Prism mock + a fake call socket
SMOKE_BASE_URL=http://localhost:8080 npm run test:smoke      # against the real stack: every screen, a write, a sim call
```

## Where the guarantee stops
The app never writes conversation content anywhere, and the tests above enforce that. It cannot
control these:
- **OS swap and hibernation files.** Use encrypted swap, or turn swap off.
- **Ollama run with `OLLAMA_DEBUG`.** That mode logs prompts, so leave it off.
- **Your browser's own memory and any OS-level audio or accessibility tools.**
- **Anyone with root on the host** while a call is live.

Setting `ZEROMEMORY_WIPE_UNLOADS_MODEL=false` keeps the model loaded for speed. The receipt then says
`kept`. When another call uses the same model, the unload waits for the last one and the receipt says
`deferred`.

## What's rough
- **Speech model.** Pocket TTS was chosen for speed on CPUs; an earlier, larger model needed 3–12 s of
  work per second of speech on an M-series Mac. Pocket TTS sounds somewhat less rich and has no
  expressiveness knob (the slider has no audible effect).
- **Verified on a Mac, natively.** Ollama, Whisper and Pocket TTS run against real models on Apple
  Silicon with Ollama native (step 1) and the setup under "On a Mac". Ollama in Docker
  (`--profile ollama`) is CPU-only there and slower. Pinned:
  pocket-tts 4.0.1, torch 2.6.0, faster-whisper 1.2.1. The `ollama/ollama` tag is unverified (override
  with `OLLAMA_IMAGE_TAG`).
- **Review findings still open** (see `handoff/review.md`):
  - A pause longer than 600 ms while STT is still running is treated as barge-in and drops the first
    half of the sentence.
  - If the call actor panics, it skips the Ollama unload and the wipe counter. RAM is still freed and
    zeroed on drop.
  - The Vow's "logs" panel states the log policy; it does not measure it.
  - Plus 8 Low items.
- **Rough edges:**
  - At 390 px the top nav scrolls sideways.
  - The API must run as a single process, because tickets and live calls are held in memory.
    `ZEROMEMORY_MAX_CALLS` defaults to 2.
- **Next:**
  - Real-model latency measurements.
  - Streaming TTS.
  - Wipe bookkeeping that still runs when the actor panics.
  - An opt-in "no swap" (`mlockall`) mode.

## License
MIT. See [LICENSE](LICENSE).
