# Switchyard

Switchyard is a self-hosted journey builder for lifecycle messaging. You draw a journey on a canvas, and while you edit it shows how your real profiles would move through it. It's for lifecycle marketers who want to know what a journey will do before it sends anything. It's an open-source alternative inspired by customer-engagement and lifecycle-messaging platforms and their visual journey builders, and it contains no vendor code, branding or copy.

| Canvas (light) | Canvas (dark) |
|---|---|
| ![Journey canvas, light](docs/screenshots/canvas-light.png) | ![Journey canvas, dark](docs/screenshots/canvas-dark.png) |

## Why

You publish a welcome journey with a couple of splits and a wait-for-event step. A week later someone asks why half the pro users never got the second email, and the only way to answer is to dig through logs and guess. I wanted to see that answer before launch, against real profiles, and to be able to ask any one profile why it went where it went.

## What it does

A journey starts with an entry rule (a segment plus a trigger event), followed by steps: Message (email / SMS / push), Delay, Split (rules on attributes or events), Wait-for-event (with a timeout), Holdout and Exit. Profiles move along as events arrive.

Switchyard covers the rest of the loop too. Segments have a rule builder with a live audience count and sample profiles. Message templates support personalization like `{{ first_name | default: "there" }}`, and the server previews them against a real profile. Frequency caps and quiet hours apply per profile, with quiet hours in each profile's own timezone. A live runner executes published journeys into an outbox, which is where you connect your email, SMS or push provider.

While you edit, the canvas shows how many of your real profiles would enter, take each branch, receive each message or get suppressed. The server replays the last 14 days of real events through your unsaved draft, debounced at 150 ms. For 5k profiles and 61k events that replay takes about 100 ms. If a journey has no data yet, a seeded simulator stands in.

Pick any profile and you get a step-by-step trace of its path. It shows why the profile took a branch (`plan = 'pro' ✓, sessions_7d = 2 < 3 ✗`), why a message was suppressed (frequency cap, no contact address, unsubscribed) and why one was deferred by quiet hours. Simulated and live runs produce the same trace, because one pure Rust step engine drives the simulator, the dry-run and the live runner. What you preview is what production does, and there's no per-profile pricing.

Publishing creates an immutable version. The holdout's uplift is reported with a 95% Newcombe confidence interval instead of a bare percentage.

![Profile detail with journey memberships and outbox (dark)](docs/screenshots/profile-dark.png)

## Running it

```bash
cp .env.example .env
docker compose up --build        # http://localhost:8080  — admin@switchyard.dev / switchyard-demo-2026
```

The first boot seeds the demo data: 5,000 profiles, about 121k events over 30 days, 4 journeys (3 of them live), 6 segments and 10 templates. Seeding takes a few seconds.

### Without Docker

```bash
createdb switchyard && psql switchyard -c 'CREATE EXTENSION IF NOT EXISTS pg_trgm'
cd api && DATABASE_URL=postgres://localhost/switchyard SEED_DEMO=true \
  DEMO_ADMIN_EMAIL=admin@switchyard.dev DEMO_ADMIN_PASSWORD=switchyard-demo-2026 \
  APP_ORIGIN=http://localhost:5173 COOKIE_SECURE=false cargo run --release
cd web && npm install && API_PROXY_TARGET=http://localhost:8080 npm run dev   # http://localhost:5173
```

## How it's built

The API is Rust (Axum 0.8, Tokio, sqlx 0.8) on Postgres 16, with cookie sessions (argon2id, sliding expiry), an Origin-check CSRF guard, a login rate limit and problem+json errors. The OpenAPI spec is `handoff/arch/openapi.yaml`, with 26 operations. The integration tests validate every response they check against it, and a coverage test requires every operation to be checked.

The domain code in `api/src/domain/` is pure and unit-tested. `graph` validates a journey and pins each error to a node and port. `rules` evaluates segments with readable predicates. `template` renders messages, and its parse errors give line and column. `guardrails` and `hash` cover holdout assignment, which always puts a given profile in the same group. `stats` computes the Newcombe CI, `engine` is the single step function, and `replay` and `simulator` build on it.

The live runner (`api/src/runner.rs`) wakes on a 10 s Tokio tick and claims due enrollments with `FOR UPDATE SKIP LOCKED`. A unique key makes the outbox idempotent. Events arrive through `POST /api/events` in batches of up to 1,000, deduplicated by `client_id`.

The web app is Svelte 5 (runes), strict TypeScript and Tailwind 4 on Vite, with a typed client generated from the spec. The canvas posts to the API for every computed result, and it has a full keyboard alternative: a List view, a connect menu, and undo/redo.

`handoff/` holds the design history: the brief, design spec and mockup, the OpenAPI spec, the ADR, the review and the build status notes. It runs locally with docker compose and deploys to AWS ECS Fargate, RDS and CloudFront/S3 (see `DEPLOY_AWS.md`).

## Tests

```bash
cd api && cargo test                 # 49 tests: unit + integration (bodies validated vs openapi.yaml) + contract coverage
cd web && npm run check && npm run lint && npm run test:e2e     # 24 e2e + axe (light & dark) vs Prism mock
SMOKE_BASE_URL=http://localhost:8080 npm run test:smoke          # against the real stack
```

## Known gaps

- The real-events dry-run replays *current* profile attributes, since there's no attribute history. If attributes changed, it can disagree with what the live journey actually did.
- Each dry-run request loads all profiles plus the 14-day event window. That's fine at 5k profiles. Around 50k it needs hash-sampling, which the ADR describes but nobody has built yet. The hourly segment-entry pass has the same scaling limit and holds one long transaction.
- There are no real email, SMS or push providers yet. The dispatcher only marks outbox rows as sent, so you'll need to plug a provider into the outbox.
- Events that arrive while a journey is paused aren't replayed into it after you resume.
- An invalid profile timezone silently falls back to UTC for quiet hours.
- Pausing or resuming twice returns 409, so a double-click shows an error toast.
- On a wide journey, fit-to-screen zooms out far enough that port labels crowd the node titles.
- The Docker images were never built in CI here; only `docker compose config` was validated. The login rate limiter is in memory, per task.
