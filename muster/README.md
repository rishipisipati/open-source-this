# Muster

**A self-hosted RMM console: watch a whole fleet of endpoints live, find out why an alert fired, run scripts and roll out patches in stages.**

Muster is an open-source alternative inspired by the remote monitoring & management (RMM) consoles that MSPs and IT teams use.
It comes with a fleet simulator that drives 240 devices across 6 client organisations, so the demo always has something happening:
a database server running out of disk, a CPU-pegged app server, a warehouse site dropping offline, a memory leak on a teller PC.

![Fleet, dark](docs/screenshots/fleet-dark.png)

## What makes it different

1. **Alerts explain themselves.** Every alert shows the monitor rule, the exact samples that tripped it and the hysteresis behind it:
   it opens after *N* consecutive breaches and resolves itself after *M* healthy samples. That stops alerts flapping and alert storms.
2. **Patch rings with a circuit breaker.** An approved patch goes out Canary (5 %) → Early (25 %) → Broad. Each ring has a failure-rate limit.
   If a ring goes over its limit, the rollout halts on its own and tells you why ("5 of 42 devices failed (11.9 %), over the 10 % limit").
3. **Self-hosted and keyboard-first, with no per-endpoint licence.** Start it with one `docker compose up`.
   Triage alerts with j / k / a / r, press ⌘K to jump to any device, and use `g f`, `g a`, `g r`, `g p` to move between screens.
4. **Open agent protocol.** The simulator calls the same ingest service as `POST /api/agent/checkin`, using a per-device bearer token stored hashed.
   A real agent only has to speak that one endpoint.

| Alerts triage | Staged rollout, halted by the breaker |
|---|---|
| ![Alerts](docs/screenshots/alerts-dark.png) | ![Rollout](docs/screenshots/rollout-light.png) |

Light theme: [fleet-light.png](docs/screenshots/fleet-light.png)

## Screens

- **Fleet** shows a live health grid with one tile per device, grouped by client and coloured by its worst metric.
  Tiles pulse when an alert opens. You can move around the grid with the arrow keys and open a device's details in a side drawer.
- **Device** shows 24 h CPU, memory and disk charts with threshold lines, plus the device's open alerts, recent script runs and pending patches.
- **Alerts** is an inbox you can work entirely from the keyboard. A "why" pane shows the evidence chart and the alert's timeline.
- **Automation** holds the script library and lets you run a script on a set of devices, with each device's results arriving live.
  You also edit monitors here.
- **Patches** has the patch catalogue and the rollouts. Each rollout shows its ring lanes filling in real time, with start, pause, resume and cancel controls.

## Architecture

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

- All domain logic lives in the Rust API. The Svelte 5 frontend (runes, TS strict, Tailwind 4) only renders what the API computes.
  Its typed client is generated from the OpenAPI file.
- Auth uses argon2id passwords and server-side sessions in an HttpOnly cookie that slides its expiry.
  State-changing requests must pass an Origin check (CSRF), and logins are rate-limited; the limiter fails closed.
- Design history is kept in `handoff/`: the brief, design spec and mockups, the API contract, the ADR and the review.

## Run it

**Docker (recommended)**

```bash
cp .env.example .env
docker compose up --build
# open http://localhost:8080 — sign in as admin@muster.local / Muster-Demo-2026!
```

**Native**

```bash
# Postgres 16 running locally, then:
cd api
DATABASE_URL=postgres://postgres@localhost:5432/muster MUSTER_SEED=true MUSTER_SIMULATOR=on \
MUSTER_ADMIN_PASSWORD='Muster-Demo-2026!' MUSTER_COOKIE_SECURE=false MUSTER_PUBLIC_ORIGIN=http://localhost:5173 \
MUSTER_BIND=127.0.0.1:8080 cargo run
cd ../web && npm install && MUSTER_API_TARGET=http://127.0.0.1:8080 npm run dev   # http://localhost:5173
```

Deploying to AWS (ECS Fargate, RDS, S3 + CloudFront) is covered step by step in [DEPLOY_AWS.md](DEPLOY_AWS.md).

## Tests

```bash
cd api && cargo test            # unit + integration (every endpoint: happy + error path) + contract test vs openapi.yaml
cd api && cargo clippy --all-targets -- -D warnings
cd web && npm run check && npm run lint && npm run build
cd web && npm run test:e2e      # Playwright flows + axe accessibility scans, against the Prism mock
cd web && SMOKE_BASE_URL=http://localhost:8080 SMOKE_PASSWORD='Muster-Demo-2026!' npm run test:smoke   # against a real stack
```

## What's rough / next

- The Docker images haven't been built yet; the API, the web app and the tests were all run natively. `docker compose config` passes.
- The open-alerts panel on the Fleet screen can show fewer rows than the summary's "Open alerts" count.
- Login lockout behaves slightly differently for unknown and real accounts. The rate limiter is per process. Run-result SSE events re-count statuses per result.
  `handoff/review.md` lists these and the other review notes.
- There is no real agent yet: the protocol is documented and tested, and a small cross-platform agent is the obvious next step.

## License

MIT
