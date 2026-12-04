# Plumbline

**A self-hosted certification exam platform: item bank, live blueprint form builder, sittings,
an in-browser candidate player and explainable item analysis.**

Plumbline is an open-source alternative inspired by **computer-based certification testing platforms**,
the exam-development, delivery and psychometrics tools that credentialing bodies rent. It is built for one
small credentialing team running one program. Test-centre networks and remote proctoring are deliberately
out of scope.

![Form builder, light](docs/screenshots/builder-light.png)

## Why it's better

1. **Live, explainable form assembly.** The *unsaved* form draft is evaluated server-side on every change
   (150 ms debounce). You see blueprint coverage, the difficulty histogram, projected KR-20, the expected mean
   and the projected pass rate at your cut score, plus enemy-pair, exposure and status violations.
   Deterministic **Auto-fill** fills the blueprint and says *why* it picked each item. You don't wait weeks
   for a psychometrician's report.
2. **Every number has a receipt.** Click any statistic (KR-20, SEM, p, r_pb, pass rate or a flag) to see
   the formula, its inputs, the steps and the result. These explain traces come from the same Rust engine
   that computed the number.
3. **You own the bank.** It is self-hosted on a plain, documented Postgres schema, with no per-seat delivery
   fees, and your content never leaves your infrastructure. It is keyboard-first: `j/k`, `a/x`, `/` search,
   `Shift+A` auto-fill and `?` for all shortcuts.

## Screens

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

## Architecture

```
Svelte 5 (runes) + TS strict + Tailwind 4 ──/api──▶ Rust (Axum + Tokio + sqlx) ──▶ Postgres 16
   typed client generated from OpenAPI             └─ engine/ (pure, deterministic)
   never recomputes stats                              analysis · evaluate · assemble · simulate · scoring
```

- **One place for domain logic.** `api/src/engine` holds p, corrected point-biserial, KR-20, SEM,
  27% groups, flags, draft projections with explain traces, greedy assembly with reasons, a seeded
  ChaCha simulator and scoring. The handlers are thin, and the UI only displays what the API returns.
- **The contract comes first.** `handoff/arch/openapi.yaml` (OpenAPI 3.1, 32 operations) is the source of
  truth. The web client is generated from it, and `api/tests/contract.rs` checks the utoipa-generated spec
  against it.
- **Security.** argon2id passwords (12-character minimum on every path) and server-side sliding sessions
  in HttpOnly cookies. Unsafe methods require a matching `Origin` (CSRF). Login and access-code rate limits
  fail closed and use the socket IP unless `PLUMBLINE_TRUSTED_PROXY_HOPS` is set. Candidates get a separate
  attempt cookie scoped to `/api/delivery`, and answer keys never reach the player. Deadlines are enforced
  on the server. nginx sends CSP and security headers.
- **The 10x story** (about 500 users and 100k records): one binary plus Postgres, with no queues or caches.
  See `handoff/arch/ADR.md`.

`handoff/` holds the design history: brief, design spec and mockup, ADR, schema, review notes.

## Run it

### Docker Compose

```bash
cp .env.example .env
docker compose up --build
# open http://localhost:8080
```

- Staff sign-in: `admin@plumbline.dev` / `plumbline-demo-2026`
- Candidate player: http://localhost:8080/take with access code `PLX-DEMO-0001`, or `PLX-DEMO-0002`
  for 1.5× time. Each code can be submitted once; add a candidate on **Sittings** to get a new one.

### Native (no Docker)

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

Deploying to AWS (ECS Fargate + RDS + S3/CloudFront, with exact CLI and teardown) is covered in
[DEPLOY_AWS.md](DEPLOY_AWS.md).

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

## What's rough / next

- The Docker images have not been built in CI yet. The Dockerfiles and `docker compose config` are
  validated, but `docker compose up --build` has not run here.
- Rate limiting is in-process, so it is per replica and resets on restart. Move it to Postgres before
  running several API replicas.
- Expired attempts are finalised one transaction each on the results read path. Batch this before very
  large windows.
- The integration tests are grouped into one scenario per area. The per-endpoint error-path coverage
  could be finer.
- The form builder needs a window at least 1100 px wide, and forms can't be renamed in the UI yet.
- Only single-best-answer MCQ is supported. There is no IRT/CAT, imports/exports, proctoring, payments
  or credential issuing, all by design for v1.

## License

MIT. See [LICENSE](LICENSE).
