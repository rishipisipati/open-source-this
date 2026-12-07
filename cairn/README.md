# Cairn

Cairn is a math screener and progress monitor for kindergarten through grade 6. Students take a short adaptive test, and teachers see who needs support and, once an intervention starts, whether it's working. It's self-hosted and MIT-licensed, an open-source alternative inspired by computer-adaptive K-12 assessment suites.

![Adaptive test with the ability trace panel open](docs/screenshots/test-trace-light.png)

## Why

It's January, and a third grader has been in a math intervention group since October. The screener still flags her for support. Compared with whom, and how sure is it? Is the intervention helping? If the tool can't show its work, the meeting becomes an argument about the number instead of the kid.

I wanted every number Cairn shows to trace back to the answers behind it.

## What it does

The engine uses an open Rasch (1PL IRT) model with EAP estimation, and every test has a replayable ability trace. For each item it shows why that item was chosen (max Fisher information near the current θ, a randomesque top-5 pick, domain round-robin), the θ estimate and SE after each answer, and why the test stopped.

The item bank is generated from code. About 800 items come from 15 parameterized templates covering number sense, operations, fractions, measurement and ratio, and each template has a documented difficulty model. You can read and extend them, or generate more from the UI. Nothing is licensed.

Percentiles come from your own district's data, which never leaves the district. Tier cut scores are editable, with a live preview of how many students would change tier. The progress-monitoring decision (the 4-point rule, then a comparison of the trend slope against the aim line) always says which rule fired.
| Class overview | Student growth (dark) |
|---|---|
| ![Class overview](docs/screenshots/overview-light.png) | ![Student growth chart and decision rule](docs/screenshots/student-dark.png) |

- Class overview: the roster with each student's latest Cairn Scale (CS) score, local percentile, tier and growth sparkline, plus a tier distribution bar and a window switcher. `j`/`k` or arrow keys move, `Enter` opens a student.
- Student: a growth chart with screenings ± SE, weekly probes, the aim line, the OLS trend and intervention bands. Plus the decision-rule card, a goal editor, intervention start and stop, and test history with trace replay.
- Test session (the screenshot at the top): the child sees a calm view with one item at a time (keys `1`–`4`, then `Enter`). `t` opens the teacher's **Ability trace**. **Simulate** answers as a virtual student with a chosen true θ, one item at a time (`s`) or all at once (`r`).
- Item bank: filters, a difficulty histogram stacked by domain, an item preview with stats, and "Generate more" from a template (admin only).
- Settings: screening windows, tier cuts with a live preview of students who would move, and decision-rule parameters (admin only).

## Running it

### Docker Compose

```bash
cp .env.example .env
docker compose up --build
# open http://localhost:8080
```

Sign in as `teacher@cairn.test` or `admin@cairn.test` with password `cairn-demo-2026`. The demo district loads automatically: 2 schools, 6 classes and 140 students, with fall and winter screenings, the spring window open, and weekly probes.

### Without Docker

You need Postgres 16, Rust (stable) and Node 22.

```bash
createdb cairn
cd api && DATABASE_URL=postgres://postgres@localhost:5432/cairn CAIRN_SEED=1 \
  CAIRN_COOKIE_SECURE=false CAIRN_ALLOWED_ORIGINS=http://localhost:5173 cargo run   # :8080
cd web && npm ci && CAIRN_API_PROXY=http://localhost:8080 npm run dev                # :5173
```

For AWS (ECS Fargate, RDS, S3 and CloudFront, with exact CLI and teardown), see [DEPLOY_AWS.md](DEPLOY_AWS.md).

## How it's built

```
Svelte 5 SPA ──/api──▶ Axum API (Rust) ──sqlx──▶ Postgres 16
                       └─ engine/: cat (EAP, selection, stop), scale, norms, rule, sim, items
```

All the domain logic lives in `api/src/engine`, which is pure and unit-tested. The web app only renders numbers from the API.

The model is Rasch, P(correct) = 1/(1+e^-(θ-b)). EAP uses 61-point quadrature on [-4, 4] with a grade prior, and probes use the last screening as their prior. The Cairn Scale is CS = 500 + 100·θ, clamped to 100–900.

A screening runs 10–30 items and stops once SE < 0.38. A probe runs 6–12 items and stops once SE < 0.50. Each Rasch item adds at most 0.25 information, so getting SE below 0.30 would take about 40 items.

Tiers are computed on read from SQL window functions per grade and window, so changing the cut scores re-tiers past results right away. Simulated tests never count toward norms, tiers or decisions.

Auth is argon2id with server-side sessions in an HttpOnly cookie that slides on use. An Origin check on unsafe methods blocks CSRF, and login is rate-limited and fails closed. The child's session state never contains the key, b, θ or SE.

[`handoff/`](handoff/) has the design history: brief, design spec and mockups, the OpenAPI 3.1 spec (22 endpoints), the ADR, the schema and the review.

## Tests

```bash
# API: 28 engine unit tests, 40 integration tests (each endpoint happy + error path, real Postgres),
# and a contract test comparing the utoipa spec with handoff/arch/openapi.yaml
cd api && DATABASE_URL=postgres://postgres@localhost:5432/cairn_build cargo test
cargo clippy --all-targets -- -D warnings

# Web: type check, lint, then the e2e + axe suite against a Prism mock of the contract
cd web && npm run check && npm run lint && npm run test:e2e
# Smoke test against a real API (vite preview proxying /api)
CAIRN_API_PROXY=http://localhost:8080 npx vite preview --port 4173 &
SMOKE_BASE_URL=http://localhost:4173 npm run test:smoke
```

## Known gaps

- Item difficulties come from the template models and haven't been field-calibrated. A recalibration job (joint MLE over real responses) is the obvious next step.
- The seeded windows are placed relative to today, so "Fall" can land in an odd month. Adjust them in Settings.
- Each live answer reloads the eligible item pool and re-scores earlier responses. Fine at district scale; an in-memory pool cache is listed in `handoff/review.md`.
- The login limiter is per process, so it needs a shared store before you run several API replicas.
- The child's test runs in the teacher's signed-in browser. A per-session kiosk token is the planned fix (see `handoff/arch/ADR.md`).
- Not built yet: SIS/rostering import, exports, reading assessments and parent reports.
- The Docker images weren't built in the authoring environment, though `docker compose config` validates.

## License

MIT. See [LICENSE](LICENSE).
