# Hashmark

Hashmark is a browser-based video-analysis workbench for team analysts. You code match footage live with hotkeys, trim clips on a multi-lane timeline, slice the coding with a stats matrix, and present playlists with drawings on paused frames. It's self-hosted, an open-source alternative inspired by sports performance video analysis tools (the "code window + timeline" kind pro analysts use), with no vendor names, branding or assets.

![Code window and timeline (dark)](docs/screenshots/code-dark.png)

## Why

It's halftime and the coach wants every shot from the right side of the pitch. If the match was coded live, that's a filter and a playlist. If not, it's 45 minutes of scrubbing. The tools that do this well are mostly per-seat desktop apps. I wanted one that any laptop on the team network could open.

## What it does

An analyst opens a session (a match or practice), plays the footage and hits buttons in a code window or their hotkeys. Each press becomes an instance on the timeline: a `[t − lead, t + lag]` window, or a start/stop span for toggle codes like possession. Label buttons (Left / Centre / Right, On target, #9) attach to the latest instance. You trim the bars by dragging or with the keyboard.

**Analyze** turns the coding into a codes × labels matrix. Every cell clicks through to the exact instances behind it. The sorter states its query in plain words, such as "Shot AND Right AND NOT Blocked, 2nd half", computed by the server. **Playlists** turn instances into clips. You can draw arrows, circles and notes on a paused frame, then play it all for the team.

Footage stays on your own disk and is served with Range requests, so seeking is instant.

No footage? A built-in match simulator renders a reproducible 2D match (22 players and a ball) on a canvas, so the whole loop works right away, and the simulator knows what really happened. On a simulated match, *Check my coding* scores your instances against its true events, with precision, recall, mean timing offset and the events you missed. It's a practice mode for training new analysts.

| Code (light) | Analyze |
|---|---|
| ![](docs/screenshots/code-light.png) | ![Analyze: matrix, sorter and mini player](docs/screenshots/analyze-light.png) |

## Running it

```bash
cp .env.example .env
docker compose up --build        # http://localhost:8080 — admin@hashmark.dev / hashmark-demo-2026
```

The demo seed has a football code window, two coded simulated matches (about 250 instances each, deliberately imperfect so *Check my coding* has something to say), an uncoded drill and two playlists.

### Without Docker

```bash
createdb hashmark
cd api && DATABASE_URL=postgres://localhost/hashmark SEED_DEMO=true \
  DEMO_ADMIN_EMAIL=admin@hashmark.dev DEMO_ADMIN_PASSWORD=hashmark-demo-2026 \
  APP_ORIGIN=http://localhost:5173 COOKIE_SECURE=false HASHMARK_MEDIA_DIR=./media cargo run
cd web && npm install && API_PROXY_TARGET=http://localhost:8080 npm run dev   # http://localhost:5173
```

## How it's built

The API is Rust (Axum 0.8, Tokio, sqlx 0.8, Postgres 16). All domain logic is pure, unit-tested code in `api/src/domain/`:

- `windowing.rs`: lead/lag, clamping to the footage, toggle start/stop, exclusive groups and label attachment. A Postgres exclusion constraint backs it, so overlapping toggles can't be stored even under a race.
- `matrix.rs`, `sorter.rs`: aggregation and query evaluation (AND binds tighter than OR), with the plain-words descriptions.
- `sim.rs`: a hand-rolled SplitMix64 match script. Positions for any 60 s window at 10 Hz are computed directly instead of replayed from kick-off, and a golden test pins them.
- `scoring.rs`: matches coded instances to true events within a tolerance.
- `clips.rs`, `codewin.rs`: playlist clips and telestration, and code-window validation.

Video uploads stream to a media directory, with the size cap enforced mid-stream, magic-byte sniffing and generated file names. Auth uses cookie sessions (argon2id, sliding expiry), an Origin check against CSRF, login rate limiting and problem+json errors. Times are integer milliseconds everywhere.

The OpenAPI spec is `handoff/arch/openapi.yaml` (32 operations). Every operation has happy- and error-path integration tests that validate response bodies against it, enforced by a coverage test.

The web app is Svelte 5 (runes), TypeScript strict and Tailwind 4 (Vite), with a typed client generated from the spec. The sim canvas prefetches frame windows ahead of the playhead and only interpolates for drawing. Timeline drags are previews; the normalized instance the server returns after a debounced PATCH is what counts.

It deploys with docker compose locally, or to AWS on ECS Fargate, RDS, EFS (footage) and CloudFront/S3 (see `DEPLOY_AWS.md`). `handoff/` keeps the design history: brief, design spec and mockups, OpenAPI spec and ADR, and the review.

## Tests

```bash
cd api && cargo test                 # unit + integration (Postgres via TEST_DATABASE_URL, bodies validated vs openapi.yaml) + contract coverage
cd web && npm run check && npm run lint && npm run test:e2e     # e2e + axe (light + dark) vs Prism mock
SMOKE_BASE_URL=http://localhost:8080 SMOKE_EMAIL=admin@hashmark.dev SMOKE_PASSWORD=hashmark-demo-2026 npm run test:smoke
```

## Known gaps

- The Docker images and nginx.conf were never built or run, because the build sandbox had no Docker daemon. `docker compose config` validates.
- Video duration comes from the browser once metadata loads (there's no ffmpeg). Nothing is transcoded, so you play what your browser plays (MP4/H.264, WebM).
- One team only, with no per-user ownership of matches or playlists, no import/export (such as XML or CSV) and no multi-angle sync.
- With many label buttons the matrix gets wide and scrolls sideways. The playlist's total duration is summed in the client for display.
- Login rate limiting is in memory, per API task.
