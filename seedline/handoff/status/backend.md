# backend status (Rust API in api/) — updated 2026-12-01
## Done
- All 30 contract endpoints + GET /healthz (no auth). Layers: src/domain (pure: rules, replay, money, attribution,
  metrics, sim, stage, template, seeddata), src/adapter (ShopAdapter trait + SimShop), src/store (sqlx query! macros),
  src/app (advance, decide, seed, auth), src/http (Axum handlers, DTOs, utoipa ApiDoc, CSRF + session middleware).
- Seed: SEED_DEMO=true on an empty DB -> Glowhaus Beauty, 12 products/3 categories, 400xSEED_SCALE creators, 120 days
  via the real tick code (~890 requests, ~18 pending, live rules v1 with 4 rules, 2 campaigns: 1 done, 1 running). ~2 s.
- Security: argon2id (19456/2/1) behind a 2-permit semaphore + dummy hash; 256-bit tokens, SHA-256 (+optional
  SESSION_SECRET pepper) stored; sliding 7d/30d with cookie re-issue; Origin CSRF check on all unsafe methods (403);
  login limiter 5/email + 20/IP per 15 min, fail-closed, IP from socket unless SEEDLINE_TRUSTED_PROXY_HOPS>0; 415/422
  problem+json; no unwrap/expect outside tests; JIT disabled per connection (it cost 100-400 ms per analytic query).
- Infra: api/Dockerfile (cargo-chef, SQLX_OFFLINE, distroless nonroot, `seedline-api healthcheck` probe, RDS CA bundle),
  web/Dockerfile (node 22 build -> nginx:1.27-alpine), web/nginx.conf (SPA fallback, /api + /healthz proxy, CSP etc.),
  docker-compose.yml (`docker compose config` valid; http://localhost:8080), .env.example, DEPLOY_AWS.md (incl. teardown).
## Checks (last green 2026-12-01)
- cargo build; cargo test = 70 passed (45 unit, 22 endpoint integration w/ DB per test via #[sqlx::test], 2 contract,
  1 determinism advance(2)==advance(1)+advance(1)); cargo clippy --all-targets -D warnings; SQLX_OFFLINE=true cargo build;
  cargo sqlx prepare --check; cargo fmt (rustfmt.toml max_width 130). curl smoke: login, overview, replay, advance OK.
## Run (port 8080)
  createdb + role: postgres://seedline:seedline@localhost:5433/seedline (any PG16; migrations run on startup)
  cd api && DATABASE_URL=postgres://seedline:seedline@localhost:5433/seedline SEED_DEMO=true \
    PUBLIC_ORIGIN=http://localhost:8080 BIND_ADDR=0.0.0.0:8080 cargo run --release
  login: demo@seedline.dev / seedline-demo; unsafe requests need header `Origin: http://localhost:8080`.
  Tests need DATABASE_URL pointing at a role with CREATEDB: `cd api && DATABASE_URL=... cargo test`.
  After changing any SQL: `cargo sqlx prepare -- --all-targets` (sqlx-cli 0.8) and commit api/.sqlx.
  Local PG used here: su postgres -c "/usr/lib/postgresql/16/bin/pg_ctl -D /tmp/pgdata -o '-p 5433 -k /tmp' start"
## Not done / notes
- Docker images never built (no daemon here). web/Dockerfile assumes `npm run build` -> web/dist; frontend lane may
  want a web/.dockerignore (Dockerfile already excludes node_modules/dist via COPY --exclude, dockerfile:1.7-labs).
- Contract clarifications in handoff/arch/changes.md (415 undocumented, proxy env name, SQL ratio_bps range, example rounding).
- Not implemented: replay window cache, creator_stats table (CRM list ~20 ms at 1x; ADR §8 escape hatches untouched).
