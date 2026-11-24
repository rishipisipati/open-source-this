# BACKEND lane status: DONE 2026-11-24
Postgres for checks: /tmp/pgdata on :5433 (start per TEMPLATE.md; stopped after the last run); compile DB
`zeromemory` (api/.env), migrations applied with psql. .sqlx regenerated after the last query! change.
DONE:
- api/migrations/0002_personas_voices.sql (= schema.sql); config.rs (ZEROMEMORY_* engine mode, URLs, limits,
  sim delays, ZEROMEMORY_SEED_DEMO with SEED_DEMO fallback, default model)
- api/src/domain/: vad, bargein, turn, chunker, context, pcm (fixed-size zeroizing buffers), wipe (receipt),
  voice, vow (allowlists), clip (magic-byte sniff + symphonia demux duration)
- api/src/engine/: Stt/Llm/Tts traits; sim (scripts per seed persona, formant waveform, fingerprint);
  local (Ollama /api/chat NDJSON, keep_alive 0 unload, tags/version; voice-engine stt/tts/condition/health)
- api/src/call/: hub (tickets sha256 single-use 30 s, registry, model refcount, wipes), reply task, actor (W1-W7)
- api/src/http/: health, personas, voices (multipart, 11 MB route limit), engines, calls (ticket + WS), vow;
  logout ends the user's call (4003); 60 s timeout on uploads, 30 s elsewhere
- logging.rs (payload-capable targets clamped to info; span = method + route only); main.rs (no core dumps,
  PR_SET_DUMPABLE 0, SIGTERM wipes all calls within 5 s)
- tests: calls.rs (full call + barge-in, exact audio count, tickets, upgrade order, G5, G8 every cause),
  privacy.rs (G1 vs schema.sql header, G2 hashes, G6 nginx, G7), privacy_logs.rs (G3), personas, voices, engines
- voice-engine/ (app.py, tests, requirements*.txt, Dockerfile CPU/CUDA arg, .dockerignore, pytest.ini)
- docker-compose.yml (db, api, web, voice-engine, ollama, ollama-pull; local default; localhost defaults so
  `docker compose config -q` passes without .env), web/nginx.conf, web/Dockerfile (stock access_log off),
  .env.example, DEPLOY_AWS.md (1 task + why, GPU host 8b, ALB idle 120 s, CloudFront WS + headers, teardown)
Last green (all): cargo build, SQLX_OFFLINE build, cargo test, clippy -D warnings, pytest (9), compose config.
Interpretations (no contract change): 1008/1009 wipe without receipt; `hangup` before `start` honoured;
barge-in after a reply finished generating sends a 2nd final agent caption with interrupted:true;
G5 idle case uses a short ZEROMEMORY_IDLE_MS instead of tokio::time::pause (real sockets + DB).
Not done: nothing blocking. voice-engine never run against real models (cannot download here).
