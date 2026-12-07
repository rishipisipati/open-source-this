# Plumbline

Plumbline is a self-hosted certification exam platform. It covers the item bank, a form builder that checks your blueprint as you go, sittings, an in-browser candidate player and item analysis. It's an open-source alternative inspired by computer-based certification testing platforms, the exam-development, delivery and psychometrics tools that credentialing bodies rent. It's built for one small credentialing team running one program. Test-center networks and remote proctoring are deliberately out of scope.

![Form builder, light](docs/screenshots/builder-light.png)

## Why

You've assembled next cycle's exam form and you want to know two things: is it reliable enough, and how many people will pass at the cut score you picked. Usually that means sending the form off and waiting weeks for a psychometrician's report. I wanted those numbers on screen while the form is still a draft, with a way to check where each one came from.

## What it does

The form builder evaluates your *unsaved* draft on the server on every change (150 ms debounce). You see blueprint coverage, the difficulty histogram, projected KR-20, the expected mean and the projected pass rate at your cut score, plus enemy-pair, exposure and status violations. **Auto-fill** fills the blueprint and tells you *why* it picked each item, and the same bank and blueprint always give the same picks.

Click any statistic (KR-20, SEM, p, r_pb, pass rate or a flag) and you get the formula, its inputs, the steps and the result. That trace comes from the same Rust engine that computed the number.

The bank is yours. It's self-hosted on a plain, documented Postgres schema with no per-seat delivery fees, and your content never leaves your infrastructure. It's built for the keyboard: `j/k`, `a/x`, `/` search, `Shift+A` auto-fill and `?` for all shortcuts.

| Screen | What you do there |
|---|---|
| **Items** | Filter the 240-item bank. Edit in a drawer. Move items through draft → in review → approved → retired with comments, and manage enemy items. A stats strip explains each number. |
| **Form builder** | Three panes: the bank, the form grouped by domain (drag and drop or keyboard), and live evaluation. Auto-fill, cut-score slider, Publish (blocked by violations; published forms are immutable snapshots). |
| **Sittings** | Upcoming and past windows, seats, roster with access codes, extended-time accommodations, *Simulate N candidates* for demos. |
| **Candidate player** (`/take`) | Redeem an access code, then answer one item per screen. A server-enforced timer, flag for review, a review grid and submit. Survives reloads. |
| **Results** | KPIs (n, mean, SD, KR-20, SEM, pass rate), a score histogram with the cut line, an item-analysis table with automatic flags, distractor analysis (upper vs lower 27%) and *Send to review*. |

![Results, dark](docs/screenshots/results-dark.png)

<details><summary>More screenshots</summary>

![Form builder, dark](docs/screenshots/builder-dark.png)
![Results, light](docs/screenshots/results-light.png)

</details>

## Running it

```bash
cp .env.example .env
docker compose up --build
# open http://localhost:8080
```

- Staff sign-in: `admin@plumbline.dev` / `plumbline-demo-2026`
- Candidate player: http://localhost:8080/take with access code `PLX-DEMO-0001`, or `PLX-DEMO-0002` for 1.5× time. Each code can be submitted once. To get a new one, add a candidate on **Sittings**.

### Without Docker

```bash
# 1. Postgres 16 running locally, with an empty database
export DATABASE_URL=postgres://plumbline:plumbline@localhost:5432/plumbline
export SEED_DEMO=true PLUMBLINE_ADMIN_PASSWORD=plumbline-demo-2026 PLUMBLINE_COOKIE_SECURE=false
export PLUMBLINE_PUBLIC_ORIGIN=http://localhost:5173
(cd api && cargo run)                       # API on :8080, runs migrations + idempotent seed

# 2. Web
cd web && npm ci
VITE_API_PROXY_TARGET=http://localhost:8080 npm run dev   # http://localhost:5173
```

Deploying to AWS (ECS Fargate, RDS and S3/CloudFront, with exact CLI commands and teardown) is covered in [DEPLOY_AWS.md](DEPLOY_AWS.md).

## How it's built

```
Svelte 5 (runes) + TS strict + Tailwind 4 ──/api──▶ Rust (Axum + Tokio + sqlx) ──▶ Postgres 16
   typed client generated from OpenAPI             └─ engine/ (pure, deterministic)
   never recomputes stats                              analysis · evaluate · assemble · simulate · scoring
```

All the domain logic is in `api/src/engine`: p, corrected point-biserial, KR-20, SEM, 27% groups, flags, draft projections with explain traces, greedy assembly with reasons, a seeded ChaCha simulator and scoring. The handlers are thin, and the UI only displays what the API returns.

The OpenAPI spec came first. `handoff/arch/openapi.yaml` (OpenAPI 3.1, 32 operations) defines the API, the web client is generated from it, and `api/tests/contract.rs` checks the utoipa-generated spec against it.

Passwords are argon2id with a 12-character minimum on every path, and sessions are server-side and sliding, in HttpOnly cookies. Unsafe methods require a matching `Origin` (CSRF). Login and access-code rate limits fail closed and use the socket IP unless `PLUMBLINE_TRUSTED_PROXY_HOPS` is set. Candidates get a separate attempt cookie scoped to `/api/delivery`, and answer keys never reach the player. Deadlines are enforced on the server, and nginx sends CSP and security headers.

At 10x (about 500 users and 100k records) it's still one binary plus Postgres, with no queues or caches. `handoff/arch/ADR.md` explains why. `handoff/` also holds the rest of the design history: the brief, design spec and mockup, schema and review notes.

## Tests

```bash
# API: 25 engine unit tests, contract test, integration tests (#[sqlx::test], needs a Postgres DATABASE_URL)
cd api && cargo test && cargo clippy --all-targets -- -D warnings && SQLX_OFFLINE=true cargo check

# Web: types, lint, build, 22 Playwright e2e tests + axe scans against a Prism mock of the contract
cd web && npm run check && npm run lint && npm run build && npm run test:e2e

# Full-stack smoke against a real API: sign in, walk every screen, write, take an exam
cd web && npm run build && VITE_API_PROXY_TARGET=http://localhost:8080 npm run preview &
PLUMBLINE_ADMIN_PASSWORD=plumbline-demo-2026 npm run test:integration   # API needs PLUMBLINE_PUBLIC_ORIGIN=http://localhost:4173
```

## Known gaps

- The Docker images haven't been built in CI yet. The Dockerfiles and `docker compose config` are validated, but `docker compose up --build` hasn't run here.
- Rate limiting is in-process, so it's per replica and resets on restart. It should move to Postgres before you run several API replicas.
- Expired attempts are finalized one transaction at a time on the results read path. That needs batching before very large windows.
- The integration tests are grouped into one scenario per area. Per-endpoint error-path coverage could be finer.
- The form builder needs a window at least 1100 px wide, and forms can't be renamed in the UI yet.
- Only single-best-answer MCQ is supported. There's no IRT/CAT, imports/exports, proctoring, payments or credential issuing, all left out of v1 by design.

## License

MIT. See [LICENSE](LICENSE).
