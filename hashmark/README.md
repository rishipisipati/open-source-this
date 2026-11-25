# Hashmark

> A self-hosted, browser-based video-analysis workbench for team analysts: code match footage live with
> hotkeys, trim on a multi-lane timeline, slice it with a stats matrix, and present playlists with telestration.

## What it is
An analyst opens a **session** (a match or practice), plays the footage and hits buttons in a **code window**
(or their hotkeys). Each press becomes an **instance** on the timeline — a `[t − lead, t + lag]` window, or a
start/stop span for toggle codes like possession — and label buttons (Left / Centre / Right, On target, #9)
attach to the latest instance. Bars can be trimmed by dragging or with the keyboard. **Analyze** turns the coding
into a codes × labels matrix and a **sorter** query, and **Playlists** turn instances into clips with arrows,
circles and notes drawn on a paused frame, ready to play for the team.

No footage? A built-in **match simulator** renders a deterministic 2D match (22 players and a ball) on a canvas,
so the whole loop works out of the box — and the simulator knows what *really* happened.

## Inspiration
Category: sports performance video analysis (the "code window + timeline" tools pro analysts use).
An open-source alternative inspired by that category; no vendor names, branding or assets are used.

## Better than the usual
- **Yours, in the browser.** Self-hosted; footage stays on your own disk (Range-served, so seeking is instant);
  no per-seat desktop licence — any laptop on the team network can code or review.
- **Explainable numbers.** Every matrix cell clicks through to the exact instances behind it, and the sorter
  states its query in plain words ("Shot AND Right AND NOT Blocked, 2nd half"), computed by the server.
- **Practice mode with ground truth.** On simulated matches, *Check my coding* scores your instances against the
  simulator's true events (precision, recall, mean timing offset, and the events you missed) — a way to train
  new analysts.

## Screenshots
| Code (dark) | Code (light) |
|---|---|
| ![](docs/screenshots/code-dark.png) | ![](docs/screenshots/code-light.png) |

![Analyze: matrix, sorter and mini player](docs/screenshots/analyze-light.png)

## Architecture
- **api/**: Rust (Axum 0.8, Tokio, sqlx 0.8 + Postgres 16). All domain logic lives in `api/src/domain/`, pure and
  unit-tested:
  - `windowing.rs` — lead/lag, clamping to footage, toggle start/stop, exclusive groups, label attachment
    (backed by a Postgres exclusion constraint, so overlapping toggles can't be stored even under a race);
  - `matrix.rs`, `sorter.rs` — aggregation and query evaluation (AND binds tighter than OR) with plain-words
    descriptions;
  - `sim.rs` — a hand-rolled SplitMix64 match script; positions for any 60 s window at 10 Hz are computed
    directly (no replay from kick-off), pinned by a golden test;
  - `scoring.rs` — matches coded instances to true events within a tolerance;
  - `clips.rs`, `codewin.rs` — playlist clips/telestration and code-window validation.
  Video upload streams to a media directory (size cap enforced while streaming, magic-byte sniffing, generated
  file names) and is served with Range support. Auth is cookie sessions (argon2id, sliding expiry), Origin-check
  CSRF, login rate limiting and problem+json errors. Times are integer milliseconds everywhere.
- **Contract:** `handoff/arch/openapi.yaml` (32 operations). Every operation has happy- and error-path
  integration tests whose response bodies are validated against it, and a coverage test enforces that.
- **web/**: Svelte 5 (runes) + TypeScript strict + Tailwind 4 (Vite), typed client generated from the contract.
  The sim canvas prefetches frame windows ahead of the playhead and only interpolates for drawing; timeline drags
  are previews, and the server's normalised instance (debounced PATCH) is authoritative.
- **Deploy:** docker compose locally; AWS ECS Fargate + RDS + EFS (footage) + CloudFront/S3 (see `DEPLOY_AWS.md`).
- **handoff/** keeps the design history: brief, design spec and mockups, contract and ADR, review.

## Run it
### Docker compose
```bash
cp .env.example .env
docker compose up --build        # http://localhost:8080 — admin@hashmark.dev / hashmark-demo-2026
```
### Native
```bash
createdb hashmark
cd api && DATABASE_URL=postgres://localhost/hashmark SEED_DEMO=true \
  DEMO_ADMIN_EMAIL=admin@hashmark.dev DEMO_ADMIN_PASSWORD=hashmark-demo-2026 \
  APP_ORIGIN=http://localhost:5173 COOKIE_SECURE=false HASHMARK_MEDIA_DIR=./media cargo run
cd web && npm install && API_PROXY_TARGET=http://localhost:8080 npm run dev   # http://localhost:5173
```
The demo seed has a football code window, two coded simulated matches (~250 instances each, deliberately
imperfect so *Check my coding* has something to say), an uncoded drill and two playlists.

## Tests
```bash
cd api && cargo test                 # unit + integration (Postgres via TEST_DATABASE_URL, bodies validated vs openapi.yaml) + contract coverage
cd web && npm run check && npm run lint && npm run test:e2e     # e2e + axe (light + dark) vs Prism mock
SMOKE_BASE_URL=http://localhost:8080 SMOKE_EMAIL=admin@hashmark.dev SMOKE_PASSWORD=hashmark-demo-2026 npm run test:smoke
```

## What's rough
- Docker images and nginx.conf were not built/run in the build sandbox (no Docker daemon); `docker compose config` validates.
- Video duration comes from the browser after metadata loads (no ffmpeg); no transcoding, so play what your browser plays (MP4/H.264, WebM).
- Single team, no per-user ownership of matches/playlists; no import/export (e.g. XML/CSV), no multi-angle sync.
- The matrix gets wide with many label buttons (scrolls horizontally); the playlist total duration is summed in the client for display.
- Login rate limiting is in memory per API task.
