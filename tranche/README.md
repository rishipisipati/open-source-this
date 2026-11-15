# Tranche

**An open-source, self-hosted cap table, round modeler and exit waterfall** — an open-source alternative inspired by equity-management / cap-table software. Keep your company's ownership record as a dated ledger, model a priced round live, and see who gets what at any exit value — with every number able to show its work.

> Modeling tool — not legal, tax or investment advice.

![Round modeler with the Explain panel](docs/screenshots/round-modeler-light.png)

| Exit waterfall (dark) | Cap table |
|---|---|
| ![Exit waterfall](docs/screenshots/exit-waterfall-dark.png) | ![Cap table](docs/screenshots/cap-table-light.png) |

## Why it's better

1. **Show-your-work math.** Select any computed number — price per share, a holder's fully-diluted %, a waterfall payout, a breakpoint — and the Explain panel shows the derivation step by step with the actual inputs highlighted. The engine computes in exact rationals (no float or 28-digit-decimal drift), and is unit-tested against hand-worked golden examples.
2. **Live, scrubbable modeling.** Drag pre-money, raise, or pool target and the before→after ownership bands update instantly (the engine is mirrored in TypeScript with exact bigint rationals; the Rust API is authoritative on save). The exit chart plots payout per class across the whole exit range with exact breakpoints where preferences clear, options enter the money, or preferred converts.
3. **A ledger, not a spreadsheet — and yours.** The cap table is a projection of an append-only ledger of dated transactions (issue, grant, exercise, transfer, cancel, SAFE, convert, pool increase; edits are void + replace). Scrub to any "as of" date. CSV import (dry-run, all-or-nothing, undo) and export, a documented OpenAPI 3.1 contract, keyboard-first UI (⌘K palette, `g`-sequences, `j/k`), light/dark, axe-clean. Self-host with one `docker compose up`.

## Features

- Company overview, cap table by stakeholder or class, outstanding vs fully diluted, as-of timeline scrubber
- Ledger with 8 transaction types, inline server-side validation (dry run), optimistic concurrency (`If-Match`), void/correct
- Stakeholders with holdings and vesting chart; share classes with seniority, liquidation multiple, participation and caps
- Round modeler: pre-money pool shuffle / post-money pool, multiple investors, post-money SAFE conversion (cap vs discount), save / duplicate / compare scenarios
- Exit waterfall: seniority stacks, non-participating / participating / capped preferred with conversion decisions, options net of strike (all or vested only), transaction expenses, breakpoints
- Auth: users with argon2id hashes, server-side sessions in an HttpOnly cookie, admin/member roles, `tranche user …` CLI

## Architecture

```
browser ── Svelte 5 SPA (nginx) ──/api──▶ Rust API (Axum, Tokio, sqlx) ──▶ Postgres 16
                 │                              │
                 └─ TS engine mirror (live)      └─ engine crate: pure, exact-rational math + explain traces
```

- `api/` — Rust workspace: `crates/engine` (no I/O: ledger replay, vesting, priced round, waterfall, breakpoints, explain) and `crates/server` (HTTP, auth, persistence, CLI). Compile-checked SQL with committed `.sqlx` offline data. utoipa spec checked against the frozen contract in CI tests.
- `web/` — Vite + Svelte 5 (runes) + TypeScript strict + Tailwind 4; typed client generated from `handoff/arch/openapi.yaml` (openapi-typescript + openapi-fetch); hand-built SVG charts.
- Postgres — ledger is the source of truth; cap tables are computed on read as of a date (ETag/304), not materialized. See `handoff/arch/ADR.md` for the decisions and the 10× risk analysis.
- `handoff/` — design history: brief, brand and component specs, UX flows, the API contract, the math spec with worked examples, and the code review.

## Run it

**Docker (recommended)**

```sh
cp .env.example .env          # demo admin: admin / tranche-demo
docker compose up --build
open http://localhost:8080
```

Loads two fictional demo companies (Northwind Robotics, Larkspur Bio) on first start. Replace the admin hash in `.env` before exposing it anywhere (`docker compose run --rm -e TRANCHE_PASSWORD='…' api hash-password`).

**Native**

```sh
# Postgres 16 on :5433, then:
cd api
export DATABASE_URL=postgres://postgres@localhost:5433/tranche TRANCHE_ADMIN_USERNAME=admin \
       TRANCHE_ADMIN_PASSWORD_HASH="$(TRANCHE_PASSWORD=tranche-demo cargo run -q -- hash-password)" \
       TRANCHE_SEED_DEMO=true TRANCHE_EXTRA_ORIGINS=http://localhost:5173
cargo run                      # migrates, seeds, serves :8080

cd ../web && npm ci
TRANCHE_API_PROXY=http://localhost:8080 TRANCHE_API_PROXY_STRIP=false npm run dev   # http://localhost:5173
```

Details: `api/README-dev.md`. AWS (ECS Fargate + RDS + S3/CloudFront): `DEPLOY_AWS.md`.

**Tests**

```sh
cd api && cargo test && cargo clippy --all-targets -- -D warnings   # 79 tests (needs DATABASE_URL)
cd web && npm run check && npm run lint && npm test && npm run test:e2e   # 48 unit + 43 e2e/axe
```

## What's rough

- A scenario-based exit waterfall re-runs the round on the current ledger, so if that round was later recorded in the ledger, it is modelled on top of itself. This is detected and flagged (`basis.scenarioStale` and the Exit page banner) but not prevented. Open the scenario and review it.
- The login throttle is in-process: with N API tasks the effective limit is N×. On AWS, use the WAF rate-based rule in `DEPLOY_AWS.md` §10.
- Compose's nginx sends `X-Frame-Options`, `nosniff` and `Referrer-Policy`, but no CSP or HSTS. Only the CloudFront response-headers policy adds those.
- Round editor: investor name field is cramped, no "change base date" picker; routes aren't lazy-loaded (one ~400 KB bundle).
- No image builds were run in development (no Docker daemon); `docker compose config` validates.
- Out of scope: issuing real securities, e-signatures, payments, 409A, tax.

## License

MIT
