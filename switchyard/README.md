
# Switchyard

> A self-hosted journey builder for lifecycle messaging. Draw a journey on a canvas and watch, live as you
> edit, how your real profiles would flow through it. Every outcome comes with its own explanation.

## What it is
Lifecycle marketers draw **journeys**: an entry rule (a segment plus a trigger event), followed by steps.
The steps are Message (email / SMS / push), Delay, Split (rules on attributes or events), Wait-for-event
(with a timeout), Holdout and Exit. Profiles move along as events arrive. Switchyard covers the whole loop:

- **Segments**: a rule builder with a live audience count and sample profiles.
- **Message templates**: `{{ first_name | default: "there" }}` personalisation, previewed by the server against a real profile.
- **Delivery guardrails**: frequency caps, and quiet hours in each profile's own timezone.
- **Live runner**: executes published journeys into an **outbox**, which is the integration point for your email/SMS/push provider.

## Inspiration
An open-source alternative inspired by **customer-engagement / lifecycle-messaging platforms** and their
visual journey builders. It contains no vendor code, branding or copy.

## Better than the usual
1. **Dry-run before you launch.** While you edit, the canvas shows how many of your *real* profiles would
   enter, take each branch, receive each message or be suppressed. The server replays the last 14 days of
   real events through your unsaved draft, debounced at 150 ms; the 14-day replay of 5k profiles / 61k
   events takes about 100 ms. A seeded simulator covers journeys you have no data for yet.
2. **Every outcome explains itself.** Pick any profile to get a step-by-step trace:
   - why it took a branch (`plan = 'pro' ✓, sessions_7d = 2 < 3 ✗`)
   - why a message was suppressed (frequency cap, no contact address, unsubscribed)
   - why a message was deferred by quiet hours

   Simulated and live runs produce the same trace.
3. **One honest engine, no per-profile pricing.** A single pure Rust step engine powers the simulator, the
   dry-run and the live runner, so the preview matches production. Publishing creates an immutable version.
   The holdout's uplift is reported with a 95% Newcombe confidence interval, not as a bare percentage.

## Screenshots
| Canvas (light) | Canvas (dark) |
|---|---|
| ![Journey canvas, light](docs/screenshots/canvas-light.png) | ![Journey canvas, dark](docs/screenshots/canvas-dark.png) |

![Profile detail with journey memberships and outbox (dark)](docs/screenshots/profile-dark.png)

## Architecture
- **api/**: Rust (Axum 0.8, Tokio, sqlx 0.8 + Postgres 16).
  - Cookie sessions (argon2id, sliding expiry), Origin-check CSRF, login rate limit, problem+json errors.
  - The contract is `handoff/arch/openapi.yaml`, with 26 operations. Every response checked in the integration tests is validated against it, and a coverage test requires every operation to be checked.
- **Domain** (`api/src/domain/`): pure, unit-tested code.
  - `graph`: validation pinned to node and port.
  - `rules`: segment evaluation with readable predicates.
  - `template`: a render step whose parse errors give line and column.
  - `guardrails`, `hash`: deterministic holdout assignment.
  - `stats`: the Newcombe CI.
  - `engine`: the single step function.
  - `replay` and `simulator`.
- **Live runner** (`api/src/runner.rs`): a 10 s Tokio tick claims due enrollments with
  `FOR UPDATE SKIP LOCKED`. The outbox is idempotent through a unique key. Events arrive through
  `POST /api/events` in batches of up to 1,000, deduplicated by `client_id`.
- **web/**: Svelte 5 (runes) + TypeScript strict + Tailwind 4 (Vite), with a typed client generated from the contract. The canvas has a full keyboard alternative (List view, connect menu, undo/redo) and posts every computed result to the API.
- **Design history**: `handoff/` holds the brief, design spec and mockup, the contract, the ADR, the review, and each lane's status notes.
- **Deploy**: docker compose locally; AWS ECS Fargate + RDS + CloudFront/S3 (see `DEPLOY_AWS.md`).

## Run it
### Docker compose
```bash
cp .env.example .env
docker compose up --build        # http://localhost:8080  — admin@switchyard.dev / switchyard-demo-2026
```
The first boot seeds the demo data: 5,000 profiles, about 121k events over 30 days, 4 journeys (3 of them live),
6 segments and 10 templates. Seeding takes a few seconds.

### Native
```bash
createdb switchyard && psql switchyard -c 'CREATE EXTENSION IF NOT EXISTS pg_trgm'
cd api && DATABASE_URL=postgres://localhost/switchyard SEED_DEMO=true \
  DEMO_ADMIN_EMAIL=admin@switchyard.dev DEMO_ADMIN_PASSWORD=switchyard-demo-2026 \
  APP_ORIGIN=http://localhost:5173 COOKIE_SECURE=false cargo run --release
cd web && npm install && API_PROXY_TARGET=http://localhost:8080 npm run dev   # http://localhost:5173
```

## Tests
```bash
cd api && cargo test                 # 49 tests: unit + integration (bodies validated vs openapi.yaml) + contract coverage
cd web && npm run check && npm run lint && npm run test:e2e     # 24 e2e + axe (light & dark) vs Prism mock
SMOKE_BASE_URL=http://localhost:8080 npm run test:smoke          # against the real stack
```

## What's rough
- Real-events dry-run replays **current** profile attributes (there is no attribute history), so it can disagree with what live actually did when attributes changed.
- Dry-run loads all profiles plus the 14-day event window per request. That is fine at 5k profiles; at around 50k, hash-sampling (described in the ADR, not yet built) is needed. The hourly segment-entry pass has the same scaling limit and holds one long transaction.
- No real email/SMS/push providers yet: the dispatcher marks outbox rows sent. Plug a provider into the outbox.
- Events that arrive while a journey is paused are not replayed into it after resume.
- An invalid profile timezone silently falls back to UTC for quiet hours.
- Repeating Pause/Resume returns 409, which shows as an error toast on a double-click.
- On a wide journey, the fit-to-screen view zooms out far enough that port labels crowd node titles.
- Docker images were not built in CI here, only `docker compose config` was validated. The login rate limiter is in-memory per task.
