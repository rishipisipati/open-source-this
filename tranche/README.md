# Tranche

Tranche is a self-hosted cap table, round modeler and exit waterfall. It keeps your company's ownership as a dated ledger, models a priced round live and shows who gets what at any exit value. It's an open-source alternative inspired by equity-management and cap-table software.

> Modeling tool only. Not legal, tax or investment advice.

![Round modeler with the Explain panel](docs/screenshots/round-modeler-light.png)

| Exit waterfall (dark) | Cap table |
|---|---|
| ![Exit waterfall](docs/screenshots/exit-waterfall-dark.png) | ![Cap table](docs/screenshots/cap-table-light.png) |

## Why

A term sheet arrives and the answer to "what does this do to my stake?" lives in a spreadsheet someone built two rounds ago. I wanted the math in the open and a record you can rewind to any date.

## What it does

Pick any computed number (price per share, fully diluted %, a payout, a breakpoint) and the Explain panel walks through the derivation with the actual inputs highlighted. The engine uses exact rationals (no float or 28-digit-decimal drift), unit-tested against hand-worked golden examples.

In the round modeler, drag pre-money, raise or pool target and the before→after ownership bands update instantly, since the engine is mirrored in TypeScript with exact bigint rationals (the Rust API is authoritative on save). It handles a pre-money pool shuffle or post-money pool, multiple investors and post-money SAFE conversion (cap vs discount). Scenarios can be saved, duplicated and compared.

The exit chart plots payout per class over the whole exit range with exact breakpoints where preferences clear, options enter the money, or preferred converts. The waterfall covers seniority stacks, non-participating, participating and capped preferred with conversion decisions, options net of strike (all or vested only), and transaction expenses.

The cap table is a projection of an append-only ledger of dated transactions, scrubbable to any "as of" date. The 8 transaction types are issue, grant, exercise, transfer, cancel, SAFE, convert and pool increase, and an edit is a void plus a replacement. The server validates entries inline (dry run), with optimistic concurrency (`If-Match`). Besides the company overview there's a cap table by stakeholder or class (outstanding or fully diluted), stakeholders with holdings and a vesting chart, and share classes with seniority, liquidation multiple, participation and caps. Also:

- CSV import (dry run, all-or-nothing, undo) and export
- A documented OpenAPI 3.1 spec
- Keyboard navigation (⌘K palette, `g`-sequences, `j/k`), light/dark, axe-clean
- Users with argon2id hashes, server-side sessions in an HttpOnly cookie, admin/member roles, a `tranche user …` CLI

## Running it

### Docker

```sh
cp .env.example .env          # demo admin: admin / tranche-demo
docker compose up --build
open http://localhost:8080
```

First start loads two fictional companies (Northwind Robotics, Larkspur Bio). Replace the admin hash in `.env` before exposing it anywhere (`docker compose run --rm -e TRANCHE_PASSWORD='…' api hash-password`).

### Without Docker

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

Details: `api/README-dev.md`. AWS (ECS Fargate, RDS, S3 and CloudFront): `DEPLOY_AWS.md`.

## How it's built

```
browser ── Svelte 5 SPA (nginx) ──/api──▶ Rust API (Axum, Tokio, sqlx) ──▶ Postgres 16
                 │                              │
                 └─ TS engine mirror (live)      └─ engine crate: pure, exact-rational math + explain traces
```

`api/` is a Rust workspace. `crates/engine` has no I/O (ledger replay, vesting, priced round, waterfall, breakpoints, explain) and `crates/server` does HTTP, auth, persistence and the CLI. SQL is compile-checked (committed `.sqlx` offline data), and CI tests check the utoipa spec against the frozen OpenAPI spec.

`web/` is Vite, Svelte 5 (runes), strict TypeScript and Tailwind 4, with hand-built SVG charts and a typed client generated from `handoff/arch/openapi.yaml` (openapi-typescript + openapi-fetch).

In Postgres the ledger is the record; cap tables are computed on read as of a date (ETag/304). `handoff/arch/ADR.md` has the decisions and the 10× risk analysis. The rest of `handoff/` is design history (brief, brand and component specs, UX flows, the OpenAPI spec, the math spec with worked examples, the code review).

## Tests

```sh
cd api && cargo test && cargo clippy --all-targets -- -D warnings   # 79 tests (needs DATABASE_URL)
cd web && npm run check && npm run lint && npm test && npm run test:e2e   # 48 unit + 43 e2e/axe
```

## Known gaps

- A scenario-based exit waterfall re-runs the round on the current ledger, so if that round was later recorded, it's modeled on top of itself. This is flagged (`basis.scenarioStale` and the Exit page banner) but not prevented. Open and check the scenario.
- The login throttle is in-process, so with N API tasks the effective limit is N×. On AWS, use the WAF rate-based rule in `DEPLOY_AWS.md` §10.
- Compose's nginx sends `X-Frame-Options`, `nosniff` and `Referrer-Policy`, but no CSP or HSTS. Only the CloudFront response-headers policy adds those.
- The round editor's investor name field is cramped, and there's no "change base date" picker. Routes aren't lazy-loaded (one bundle of about 400 KB).
- No images were built during development (no Docker daemon). `docker compose config` validates.
- Out of scope: issuing real securities, e-signatures, payments, 409A and tax.

## License

MIT
