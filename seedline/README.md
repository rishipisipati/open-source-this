# Seedline

Seedline is a self-hosted console for running a social-commerce affiliate program (TikTok Shop-style). You triage creator sample requests, tune auto-approve rules against your own history, and see what each creator actually returned. It's an open-source alternative inspired by social-commerce affiliate automation tools (creator outreach, sample requests, creator CRM, GMV tracking). It isn't affiliated with any platform or vendor, and it doesn't scrape or automate any platform. Shop access sits behind a `ShopAdapter` trait, and the only adapter it ships is a seeded shop simulator.

![Rules editor with live 90-day replay (light)](docs/screenshots/rules-light.png)

## Why

A brand invites creators to promote its products for commission. Creators ask for free samples, the brand approves or rejects each request and ships the sample, and some of those creators post videos that sell. Samples cost real money and most creators never post. So every morning someone stares at a queue of requests and makes a judgment call on each one. Seedline is built around making that call well, and being able to say afterwards whether it was right.

## What it does

| Screen | What you do there |
|---|---|
| **Overview** | GMV, sample spend, ROI and posted rate against the prior period; a stage funnel; GMV by day; the best and worst creators by ROI. One button advances the simulator a day. |
| **Requests** | A keyboard-first triage inbox (`j/k`, `a/r`, `x`, `e`, `u` to undo). Each request shows the live rule verdict and the creator's actual value for every condition. |
| **Rules** | An ordered, first-match-wins rule list you edit inline. Each edit replays the **unsaved** draft against the last 90 days of real requests in about 20 ms and shows approved count, spend, GMV, ROI delta and every creator whose verdict would flip. Then you save, publish (versioned) or restore from history. |
| **Creators** | A CRM table with tier, stage, category and ROI filters. The drawer holds an ROI breakdown (COGS, shipping, commission vs attributed GMV, payback days), the stage timeline, requests, videos, orders, tags and notes. |
| **Outreach** | Campaigns with an audience filter and a live count, a template with `{{variables}}` previewed against real matching creators, a daily cap, launch/pause, and an outbox. |

Rules are versioned data. Every verdict comes with a trace showing which rule matched and, for each condition, the expected value next to the creator's actual one. Every request stores a snapshot of the creator's stats from the moment it was made, so a replay judges your draft on what you knew at the time instead of on hindsight. The flip list keeps realized outcomes ("rejected, but sold $2,140 elsewhere") apart from estimates.

ROI per creator is spelled out. Cost is sample COGS plus shipping plus commission paid. Value is GMV from orders on that creator's videos within the attribution window. All money is integer cents and all rates are basis points, computed in one place in Rust, and the UI never re-derives a number.

It's self-hosted on Postgres under the MIT license, with no per-shop pricing. Platform access is one trait, and the simulator lets you demo and test the whole thing offline.

| Overview (light) | Creator drawer (dark) |
|---|---|
| ![Overview](docs/screenshots/overview-light.png) | ![Creators](docs/screenshots/creators-dark.png) |

| Rules (dark) | Requests triage (light) |
|---|---|
| ![Rules dark](docs/screenshots/rules-dark.png) | ![Requests](docs/screenshots/requests-light.png) |

## Running it

```bash
docker compose up --build
# open http://localhost:8080 and sign in as demo@seedline.dev / seedline-demo
```

On first start against an empty database, `SEED_DEMO=true` loads *Glowhaus Beauty*: 12 products in 3 categories, about 400 creators from nano to macro, and 120 simulated days (about 890 sample requests, plus videos, orders and 2 campaigns). That takes about 2 s. Every setting is documented in [`.env.example`](.env.example).

### Without Docker

```bash
# Postgres 16 on :5432 with role/db seedline:seedline
cd api
DATABASE_URL=postgres://seedline:seedline@localhost:5432/seedline \
SEED_DEMO=true PUBLIC_ORIGIN=http://localhost:4173 BIND_ADDR=127.0.0.1:8080 \
cargo run --release            # migrations run on startup

cd ../web
npm ci && npm run build
VITE_PROXY_TARGET=http://127.0.0.1:8080 npm run preview   # http://localhost:4173
```

To work on the UI against the OpenAPI spec without the API, run `npm run mock` (Prism on :4010), then `VITE_PROXY_MOCK_SESSION=1 npm run dev`.

## How it's built

```
web/  Svelte 5 (runes) + TS strict + Tailwind 4 ──/api/v1──▶ api/  Rust · Axum · Tokio · sqlx ──▶ Postgres 16
      openapi-fetch client generated from                     domain/  pure: rules engine + trace, replay,
      handoff/arch/openapi.yaml                                         money/ROI, attribution, simulator
                                                              adapter/ ShopAdapter trait → SimShop
                                                              store/   compile-checked sqlx queries
                                                              http/    handlers, problem+json, utoipa spec
```

The 30 endpoints are defined in `handoff/arch/openapi.yaml` (OpenAPI 3.1). A Rust test compares the spec the code emits (utoipa) against that file, and the frontend's types are generated from it.

The rules engine, replay, ROI and the simulator are pure Rust modules with no I/O. The frontend asks the API for every computed number and debounces replay at 150 ms.

The simulator is deterministic: each simulated day is a ChaCha8 stream keyed by (seed, day), so `advance(2) == advance(1) + advance(1)` holds, and a test checks it.

Auth uses a users table, argon2id and server-side sessions (a 256-bit token, stored as a SHA-256 hash) in an HttpOnly SameSite=Lax cookie with sliding expiry. Unsafe methods get an Origin CSRF check. The login rate limit fails closed and keys on the socket IP unless `SEEDLINE_TRUSTED_PROXY_HOPS` says otherwise.

The design history is kept in `handoff/`: the brief, design spec and mockups, the OpenAPI spec and ADR, build status notes, and the review.

Deploying to AWS (ECS Fargate + ALB, RDS, S3 + CloudFront, Secrets Manager, teardown) is covered in [DEPLOY_AWS.md](DEPLOY_AWS.md).

## Tests

```bash
cd api && DATABASE_URL=postgres://…/seedline cargo test   # 70 tests: 45 unit, 22 endpoint (happy + error path per
                                                          # endpoint), 2 contract, 1 simulator determinism
cargo clippy --all-targets -- -D warnings
SQLX_OFFLINE=true cargo build                             # .sqlx offline data is committed

cd web
npm run check && npm run lint && npm run build
npm run test:e2e                                          # 34 Playwright tests vs the Prism mock, incl. axe
                                                          # (no serious/critical) on every screen, light + dark
SMOKE_BASE_URL=http://localhost:4173 npm run test:smoke   # signs in and walks every screen on a REAL API
```

## Known gaps

- The Docker images were never built where this was made (there was no Docker daemon). `docker compose config` validates and both Dockerfiles follow standard multi-stage patterns, but keep an eye on the first `docker compose up --build`.
- Undoing a request decision puts the request back to *pending* and restores stock, but leaves the creator's CRM stage where it was (`api/src/app/decide.rs:70`).
- The login rate limiter lives in process memory. That's fine for one container, but it resets on restart and isn't shared across instances.
- The "would sell" estimate for unshipped requests uses the creator's average over the whole window, so it runs slightly optimistic. It's always labeled as an estimate.
- Bulk decisions run one short transaction per request, which is about 800 round trips for 200 ids.
- There are no real platform adapters, imports/exports, user management or multi-shop support. Those were left out on purpose (see `handoff/00-brief.md`).

## License

MIT. See [LICENSE](LICENSE).
