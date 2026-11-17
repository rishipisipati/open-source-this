# Cairn

**An open-source, self-hosted K–6 math screener and progress monitor.** It is an open-source alternative inspired by
computer-adaptive K-12 assessment suites. Students take a short adaptive test, teachers see who needs
support, and progress monitoring tells them whether an intervention is working. Every number can be explained.

![Adaptive test with the ability trace panel open](docs/screenshots/test-trace-light.png)

## Why it's different

1. **The adaptive engine explains itself.** It uses an open Rasch (1PL IRT) model with EAP estimation. Every test has a
   replayable *ability trace*. For each item it shows why the item was chosen (max Fisher information near the current θ,
   randomesque top-5 pick, domain round-robin), the θ estimate and SE after each answer, and why the test stopped.
2. **An open item bank built from code.** About 800 items come from 15 parameterised templates (number sense, operations,
   fractions, measurement, ratio), and each template has a documented difficulty model. You can read it, extend it and
   generate more from the UI. Nothing is licensed.
3. **Local norms and visible rules.** Percentiles come from your own district's data. Tier cut scores are editable,
   and a live preview shows how many students would change tier. The progress-monitoring decision (4-point rule,
   then a trend-vs-aim slope comparison) always states which rule fired.
4. **Self-hosted.** Student data never leaves the district.

| Class overview | Student growth (dark) |
|---|---|
| ![Class overview](docs/screenshots/overview-light.png) | ![Student growth chart and decision rule](docs/screenshots/student-dark.png) |

## Screens

- **Class overview:** the roster with the latest Cairn Scale (CS) score, local percentile, tier and growth sparkline,
  plus a tier distribution bar and a window switcher. Keyboard navigation: `j`/`k` or arrow keys, `Enter` opens a student.
- **Student:** a growth chart with screenings ± SE, weekly probes, the aim line, the OLS trend and intervention
  bands. It also has the decision-rule card, a goal editor, intervention start and stop, and test history with trace replay.
- **Test session:** the signature screen, shown above. The child sees a calm view with one item at a time
  (keys `1`–`4`, then `Enter`). `t` opens the teacher's **Ability trace**. **Simulate** answers as a virtual student
  with a chosen true θ, one item at a time (`s`) or all at once (`r`).
- **Item bank:** filters, a difficulty histogram stacked by domain, an item preview with stats, and
  "Generate more" from a template (admin only).
- **Settings:** screening windows, tier cuts with a live preview of students who would move, and decision-rule parameters (admin only).

## How it works

```
Svelte 5 SPA ──/api──▶ Axum API (Rust) ──sqlx──▶ Postgres 16
                       └─ engine/: cat (EAP, selection, stop), scale, norms, rule, sim, items
```

- **All domain logic lives in `api/src/engine`**, which is pure and unit-tested. The web app only renders numbers from the API.
- **Rasch model:** P(correct) = 1/(1+e^-(θ-b)). EAP uses 61-point quadrature on [-4, 4] with a grade prior
  (probes use the last screening as the prior). CS = 500 + 100·θ, clamped to 100–900.
- **Stop rules:**
  - Screening: 10–30 items, stopping when SE < 0.38.
  - Probe: 6–12 items, stopping when SE < 0.50.
  - Each Rasch item adds at most 0.25 information, so SE < 0.30 would need about 40 items.
- **Tiers on read:** percentile ranks are computed with SQL window functions per grade and window, so changing cut scores
  re-tiers past results right away. Simulated tests never count toward norms, tiers or decisions.
- **Auth:** argon2id with server-side sessions in an HttpOnly cookie that slides on use. CSRF is blocked by an Origin check on
  unsafe methods. Login is rate-limited and fails closed. The child-facing session state never contains the key, b, θ or SE.
- **Design history:** the brief, design spec and mockups, the OpenAPI 3.1 contract (22 endpoints), the ADR, the schema and the
  review are in [`handoff/`](handoff/).

## Run it

### Docker Compose

```bash
cp .env.example .env
docker compose up --build
# open http://localhost:8080
```

Sign in as `teacher@cairn.test` or `admin@cairn.test` with password `cairn-demo-2026`. The demo district loads
automatically: 2 schools, 6 classes, 140 students, fall and winter screenings, spring open, and weekly probes.

### Natively

You need Postgres 16, Rust (stable) and Node 22.

```bash
createdb cairn
cd api && DATABASE_URL=postgres://postgres@localhost:5432/cairn CAIRN_SEED=1 \
  CAIRN_COOKIE_SECURE=false CAIRN_ALLOWED_ORIGINS=http://localhost:5173 cargo run   # :8080
cd web && npm ci && CAIRN_API_PROXY=http://localhost:8080 npm run dev                # :5173
```

To deploy on AWS (ECS Fargate, RDS, S3 + CloudFront, with exact CLI and teardown), see [DEPLOY_AWS.md](DEPLOY_AWS.md).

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

## What's rough / next

- **Item calibration:** item difficulties come from template models, not field calibration. A recalibration job
  (joint MLE over real responses) is the obvious next step.
- **Demo calendar:** the seeded windows are placed relative to today, so "Fall" can land in an odd month.
  Adjust the windows in Settings.
- **Hot path:** each live answer reloads the eligible item pool and re-scores prior responses. That is fine at district scale.
  An in-memory pool cache is listed in `handoff/review.md`.
- **Rate limiting:** the login limiter is per process, so it needs a shared store before you run several API replicas.
- **Kiosk mode:** the child's test runs in the teacher's signed-in browser. A per-session kiosk token is the planned
  hardening (see `handoff/arch/ADR.md`).
- **Not built yet:** SIS/rostering import, exports, reading assessments and parent reports.
- **Images:** the Docker images were not built in the authoring environment (`docker compose config` validates).

## License

MIT. See [LICENSE](LICENSE).
