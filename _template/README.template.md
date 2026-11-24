<!-- LEAD: rename to README.md and fill every section; delete these comments. -->
# __APP_NAME__

> One sentence: what it is and who it is for.

## What it is
<!-- 3-5 sentences: the problem, the user, the core loop. -->

## Inspiration
Category: <!-- e.g. "dispatch planners", "habit trackers" --> . Inspired by <!-- products in the category -->.

## Better than the usual
<!-- 3-5 concrete, verifiable points (each tied to a screen or endpoint). -->
- 
- 
- 

## Screenshots
<!-- docs/screenshots/<screen>-light.png and -dark.png -->
| Light | Dark |
|---|---|
| ![](docs/screenshots/home-light.png) | ![](docs/screenshots/home-dark.png) |

## Architecture
- **api/**: Rust (Axum 0.8, Tokio, sqlx 0.8 + Postgres 16). Cookie sessions (argon2id, sliding
  expiry), Origin-check CSRF, login rate limit, problem+json errors. Contract: `handoff/arch/openapi.yaml`; every
  response checked in the integration tests is validated against it, and a coverage test requires every operation be checked.
- **web/**: Svelte 5 (runes) + TypeScript strict + Tailwind 4 (Vite). Typed client generated from the contract.
- **Deploy**: docker compose locally; AWS ECS Fargate + RDS + CloudFront/S3 (see `DEPLOY_AWS.md`).
<!-- Domain specifics: main tables, key algorithms, where they live. -->

## Run it
### Docker compose
```bash
cp .env.example .env
docker compose up --build        # http://localhost:8080  (admin@__APP_SLUG__.dev / see .env)
```
### Native
```bash
createdb __APP_SLUG__
cd api && DATABASE_URL=postgres://localhost/__APP_SLUG__ SEED_DEMO=true \
  DEMO_ADMIN_EMAIL=admin@__APP_SLUG__.dev DEMO_ADMIN_PASSWORD=__APP_SLUG__-demo-2026 \
  APP_ORIGIN=http://localhost:5173 COOKIE_SECURE=false cargo run
cd web && npm install && API_PROXY_TARGET=http://localhost:8080 npm run dev   # http://localhost:5173
```

## Tests
```bash
cd api && cargo test                 # unit + integration (Postgres via TEST_DATABASE_URL, bodies validated vs openapi.yaml) + contract coverage
cd web && npm run check && npm run lint && npm run test:e2e     # e2e + axe vs Prism mock
SMOKE_BASE_URL=http://localhost:8080 npm run test:smoke          # against the real stack
```

## What's rough
<!-- Honest list: known gaps, stubs, scaling limits (e.g. in-memory login rate limit per task). -->
- 
