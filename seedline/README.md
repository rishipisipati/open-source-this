# Seedline

**Affiliate ops you can explain.** A self-hosted console for running a social-commerce affiliate program
(TikTok Shop-style): triage creator sample requests, tune auto-approve rules against your own history, and see
what each creator actually returned.

An open-source alternative inspired by **social-commerce affiliate automation tools** (creator outreach, sample
requests, creator CRM, GMV tracking). It isn't affiliated with any platform or vendor, and it doesn't scrape or
automate any platform. Shop access sits behind a `ShopAdapter` trait, and the only adapter it ships is a
deterministic shop simulator.

![Rules editor with live 90-day replay (light)](docs/screenshots/rules-light.png)

## What it does

A brand invites creators to promote its products for commission. Creators ask for free samples, the brand
approves or rejects each request and ships the sample, and some of those creators post videos that sell.
Samples cost real money and most creators never post. Seedline is built around making that decision well.

| Screen | What you do there |
|---|---|
| **Overview** | GMV, sample spend, ROI and posted rate against the prior period; a stage funnel; GMV by day; the best and worst creators by ROI. One button advances the simulator a day. |
| **Requests** | A keyboard-first triage inbox (`j/k`, `a/r`, `x`, `e`, `u` to undo). Each request shows the live rule verdict and the creator's actual value for every condition. |
| **Rules** (signature) | An ordered, first-match-wins rule list you edit inline. Each edit replays the **unsaved** draft against the last 90 days of real requests in about 20 ms and shows approved count, spend, GMV, ROI delta and every creator whose verdict would flip. Then you save, publish (versioned) or restore from history. |
| **Creators** | A CRM table with tier, stage, category and ROI filters. The drawer holds an ROI breakdown (COGS, shipping, commission vs attributed GMV, payback days), the stage timeline, requests, videos, orders, tags and notes. |
| **Outreach** | Campaigns with an audience filter and a live count, a template with `{{variables}}` previewed against real matching creators, a daily cap, launch/pause, and an outbox. |

## Where it's better than the paid tools

1. **Explainable rules with replay.** Rules are versioned data, not a black box. Each verdict carries a trace
   (rule matched, and each condition's expected vs actual value). Every request stores a snapshot of the
   creator's stats from the moment it was made, so a replay judges a draft on what you knew then, not on
   hindsight. The flip list separates realised outcomes ("rejected, but sold $2,140 elsewhere") from
   estimates.
2. **Honest per-creator ROI.** Cost is sample COGS + shipping + commission paid. Value is GMV from orders on
   that creator's videos within the attribution window. All money is integer cents and all rates are basis
   points, computed in one place (Rust). The UI never re-derives a number.
3. **Your data, no per-shop pricing.** Self-hosted on Postgres under the MIT license. Platform access is one
   trait, and the simulator makes the whole thing demoable and testable offline.

| Overview (light) | Creator drawer (dark) |
|---|---|
| ![Overview](docs/screenshots/overview-light.png) | ![Creators](docs/screenshots/creators-dark.png) |

| Rules (dark) | Requests triage (light) |
|---|---|
| ![Rules dark](docs/screenshots/rules-dark.png) | ![Requests](docs/screenshots/requests-light.png) |

## Run it

```bash
docker compose up --build
# open http://localhost:8080 and sign in as demo@seedline.dev / seedline-demo
```

On first start against an empty database, `SEED_DEMO=true` loads *Glowhaus Beauty*: 12 products in 3
categories, about 400 creators from nano to macro, and 120 simulated days (about 890 sample requests, plus
videos, orders and 2 campaigns). This takes about 2 s. Every setting is documented in [`.env.example`](.env.example).

### Native (no Docker)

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

To develop the UI against the contract without the API: `npm run mock` (Prism on :4010), then
`VITE_PROXY_MOCK_SESSION=1 npm run dev`.

## Architecture

```
web/  Svelte 5 (runes) + TS strict + Tailwind 4 ──/api/v1──▶ api/  Rust · Axum · Tokio · sqlx ──▶ Postgres 16
      openapi-fetch client generated from                     domain/  pure: rules engine + trace, replay,
      handoff/arch/openapi.yaml                                         money/ROI, attribution, simulator
                                                              adapter/ ShopAdapter trait → SimShop
                                                              store/   compile-checked sqlx queries
                                                              http/    handlers, problem+json, utoipa spec
```

- **One contract.** The 30 endpoints are in `handoff/arch/openapi.yaml` (OpenAPI 3.1). A Rust test compares
  the spec the code emits (utoipa) against it, and the frontend's types are generated from it.
- **Domain logic lives in one place.** The rules engine, replay, ROI and the simulator are pure Rust modules
  with no I/O. The frontend calls the API for every computed number, and debounces replay at 150 ms.
- **Deterministic simulator.** Each simulated day is a ChaCha8 stream keyed by (seed, day), so
  `advance(2) == advance(1) + advance(1)` holds, and a test checks it.
- **Auth.** Users table, argon2id, server-side sessions (256-bit token, stored as a SHA-256 hash) in an
  HttpOnly SameSite=Lax cookie with sliding expiry. Unsafe methods get an Origin CSRF check. The login rate
  limit fails closed and keys on the socket IP unless `SEEDLINE_TRUSTED_PROXY_HOPS` says otherwise.
- **Design history** is kept in `handoff/`: brief, design spec and mockups, the contract and ADR, each build
  lane's status, and the review.

Deploying to AWS (ECS Fargate + ALB, RDS, S3 + CloudFront, Secrets Manager, teardown): see [DEPLOY_AWS.md](DEPLOY_AWS.md).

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

## What's rough

- Docker images were never built in the environment this was made in (it had no Docker daemon). `docker compose
  config` validates and both Dockerfiles follow standard multi-stage patterns, but run the first
  `docker compose up --build` with an eye on it.
- Undo on a request decision returns the request to *pending* and restores stock, but leaves the creator's CRM
  stage where it was (`api/src/app/decide.rs:70`).
- The login rate limiter is in process memory. That's fine for one container, but it resets on restart and
  isn't shared across instances.
- The "would sell" estimate for unshipped requests uses the creator's average over the whole window, so it is
  slightly optimistic. It is always labelled as an estimate.
- Bulk decisions run one short transaction per request, about 800 round trips for 200 ids.
- There are no real platform adapters, imports/exports, user management or multi-shop support. These were
  out of scope on purpose (see `handoff/00-brief.md`).

## License

MIT. See [LICENSE](LICENSE).
