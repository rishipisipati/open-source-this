# Rules for every lane (read once)
- Project root: /home/claude/build/zeromemory. Write ONLY inside your owned paths (given in your prompt).
- Starter template already instantiated: read TEMPLATE.md first (what exists, how to extend, quiet check commands). Adjust, never rebuild auth/CSRF/sessions/rate limit/components/Docker/nginx/AWS.
- Environment: no Docker daemon (never build images; `docker compose config -q` only); 2 CPUs (lean deps, never `cargo clean`, use CARGO_TARGET_DIR=api/target which is pre-warmed); Postgres 16 binaries at /usr/lib/postgresql/16/bin; initdb/pg_ctl refuse root: run as postgres user (`su postgres -s /bin/bash -c "..."`), cluster on port 5433 (see TEMPLATE.md). Playwright + Chromium preinstalled (require('playwright'); NEVER `playwright install`). ML models (Whisper, Chatterbox, Ollama) cannot be downloaded or run here: use the `sim` engine and fakes.
- RESUMABILITY: keep handoff/status/<lane>.md current (<= 40 lines): done / in progress / not started / stubbed, last green check, next step. Update after every milestone. A replacement must continue from it without auditing the code.
- Screenshots you only look at yourself: deviceScaleFactor 1, viewport 1440x900. At most 2 critique->fix rounds.
- Token budget is given in your prompt. If you will clearly exceed it, finish the most valuable part, record the rest in your status file and report.
- Final report <= 25 lines: summary, files written, check results, anything unfinished or stubbed.
- Never use the inspiring company's name, logo or copy. Privacy is the product: never log or persist conversation content (utterances, transcripts, audio), not even in tests' fixtures beyond the sim scripts.
