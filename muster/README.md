# Muster

Muster is a self-hosted console for MSPs and IT teams: watch a fleet of endpoints live, see why an alert fired, run scripts and roll out patches in stages. It's an open-source alternative inspired by remote monitoring and management (RMM) consoles. It ships with a fleet simulator that drives 240 devices across 6 client organizations, so the demo always has something going on: a database server running out of disk, a CPU-pegged app server, a warehouse site dropping offline, a memory leak on a teller PC.

![Fleet, dark](docs/screenshots/fleet-dark.png)

## Why

It's 2 a.m. and a disk alert keeps opening and closing. Last night's patch went to every machine at once, and you're learning which ones broke one ticket at a time. I wanted alerts that show their evidence and rollouts that stop themselves.

## What it does

Every alert shows the monitor rule, the exact samples that tripped it and the hysteresis behind it. It opens after *N* consecutive breaches and resolves itself after *M* healthy samples, which stops flapping and alert storms.

An approved patch goes out in rings: Canary (5 %), then Early (25 %), then Broad. Each ring has a failure-rate limit. If a ring goes over, the rollout halts and tells you why ("5 of 42 devices failed (11.9 %), over the 10 % limit").

Triage alerts with j / k / a / r, press ⌘K to jump to any device, and use `g f`, `g a`, `g r`, `g p` to switch screens. There's no per-endpoint license, and one `docker compose up` starts it.

The simulator calls the same ingest service as `POST /api/agent/checkin`, with a per-device bearer token stored hashed. A real agent only has to speak that one endpoint.

| Alerts triage | Staged rollout, halted by the breaker |
|---|---|
| ![Alerts](docs/screenshots/alerts-dark.png) | ![Rollout](docs/screenshots/rollout-light.png) |

Light theme: [fleet-light.png](docs/screenshots/fleet-light.png)

### Screens

- **Fleet** is a live health grid with one tile per device, grouped by client and colored by its worst metric. Tiles pulse when an alert opens. Arrow keys move around it, and device details open in a side drawer.
- **Device** has 24 h CPU, memory and disk charts with threshold lines, plus the device's open alerts, recent script runs and pending patches.
- **Alerts** is an inbox you can work entirely from the keyboard. A "why" pane shows the evidence chart and the alert's timeline.
- **Automation** holds the script library and runs a script on a set of devices, with each device's result arriving live. Monitors are edited here too.
- **Patches** has the patch catalog and the rollouts. Each rollout shows its rings filling in real time, with start, pause, resume and cancel controls.

## Running it

### Docker

```bash
cp .env.example .env
docker compose up --build
# open http://localhost:8080 — sign in as admin@muster.local / Muster-Demo-2026!
```

### Without Docker

```bash
# Postgres 16 running locally, then:
cd api
DATABASE_URL=postgres://postgres@localhost:5432/muster MUSTER_SEED=true MUSTER_SIMULATOR=on \
MUSTER_ADMIN_PASSWORD='Muster-Demo-2026!' MUSTER_COOKIE_SECURE=false MUSTER_PUBLIC_ORIGIN=http://localhost:5173 \
MUSTER_BIND=127.0.0.1:8080 cargo run
cd ../web && npm install && MUSTER_API_TARGET=http://127.0.0.1:8080 npm run dev   # http://localhost:5173
```

Deploying to AWS (ECS Fargate, RDS, S3 and CloudFront) is covered in [DEPLOY_AWS.md](DEPLOY_AWS.md).

## How it's built

```
browser ── nginx (SPA + /api proxy, SSE unbuffered, security headers)
              └── muster-api (Rust · Axum · Tokio · sqlx)
                    ├── HTTP API (34 endpoints, OpenAPI 3.1 in handoff/arch/openapi.yaml)
                    ├── ingest service  ← agent check-ins & the built-in simulator
                    │     └── monitor evaluation with N/M hysteresis
                    ├── ticker: offline detection, run timeouts, rollout rings + circuit breaker, sample pruning
                    └── SSE fan-out (tokio broadcast) → /api/fleet/stream
                 Postgres 16 (24 h sample retention, BRIN-indexed)
```

All the domain logic lives in the Rust API. The Svelte 5 frontend (runes, strict TypeScript, Tailwind 4) only renders what the API computes, via a typed client generated from the OpenAPI file.

Auth uses argon2id passwords and server-side sessions in an HttpOnly cookie with a sliding expiry. State-changing requests have to pass an Origin check (CSRF), and logins are rate-limited by a limiter that fails closed.

`handoff/` holds the design history: the brief, design spec and mockups, the OpenAPI spec, the ADR and the review.

## Tests

```bash
cd api && cargo test            # unit + integration (every endpoint: happy + error path) + contract test vs openapi.yaml
cd api && cargo clippy --all-targets -- -D warnings
cd web && npm run check && npm run lint && npm run build
cd web && npm run test:e2e      # Playwright flows + axe accessibility scans, against the Prism mock
cd web && SMOKE_BASE_URL=http://localhost:8080 SMOKE_PASSWORD='Muster-Demo-2026!' npm run test:smoke   # against a real stack
```

## Known gaps

- The Docker images haven't been built yet. The API, the web app and the tests were all run natively, and `docker compose config` passes.
- The open-alerts panel on the Fleet screen can show fewer rows than the "Open alerts" count in the summary.
- Login lockout behaves slightly differently for unknown and real accounts. The rate limiter is per process. Run-result SSE events re-count statuses for every result. `handoff/review.md` lists these and the other review notes.
- There's no real agent yet. The protocol is documented and tested, and a small cross-platform agent is the next step.

## License

MIT
