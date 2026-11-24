# backend status
- DONE: api/ crate (axum 0.8, sqlx 0.8 rustls, utoipa 5). All 24 contract endpoints + /healthz (api/src/http/api.rs, auth.rs);
  pure domain in api/src/domain (unit-tested); store/ (queries + flows: loads.rs create/patch/advance/evaluate/suggest);
  seed.rs (deterministic demo: 24 sites/58 tanks, 5 terminals, 4 suppliers, 36 contracts, 6 trucks, 48 h readings,
  8 days prices, 5 delivered + 1 loaded + 2 placed + 2 tray loads); store/sim.rs (step: bulk readings/prices/events).
  Tests: 36 unit, 20 integration (api/tests/api.rs: every endpoint happy+error, all bodies validated vs openapi.yaml),
  3 contract (api/tests/contract.rs: utoipa spec vs openapi.yaml paths/methods/codes/shared schemas). .sqlx committed.
  api/Dockerfile (distroless, `ullage-api healthcheck`), web/Dockerfile + web/nginx.conf (CSP etc.), docker-compose.yml,
  .env.example, DEPLOY_AWS.md. Interpretations noted in handoff/arch/changes.md (backend notes).
- STUBBED / NOT DONE: none. Docker images never built here (no daemon) - first `docker compose up --build` is untested.
- Last green 2026-11-23: cargo build, cargo test, cargo clippy --all-targets -- -D warnings, SQLX_OFFLINE=true cargo build.

## Run the API locally (port 8080)
  createdb ullage   # any Postgres 16; the API runs migrations on start
  cd api && DATABASE_URL=postgres://USER@localhost:5432/ullage SEED_DEMO=true \
    DEMO_ADMIN_EMAIL=admin@ullage.dev DEMO_ADMIN_PASSWORD=ullage-demo-2026 \
    APP_ORIGIN=http://localhost:5173 COOKIE_SECURE=false cargo run
  Sign in: admin@ullage.dev / ullage-demo-2026. Vite dev: API_PROXY_TARGET=http://localhost:8080 API_PROXY_ORIGIN=http://localhost:5173.
  Other env: ULLAGE_BIND (0.0.0.0:8080), ULLAGE_TRUSTED_PROXY_HOPS (0), SIM_SEED (42), SIM_START (2026-11-23T06:00:00Z),
  LOG_FORMAT=json, RUST_LOG. Full list: /.env.example. Compose: cp .env.example .env && docker compose up --build -> http://localhost:8080.

## Dev/test DB (this sandbox)
- Postgres 16 cluster /tmp/pgdata, port 5433: su postgres -s /bin/bash -c "/usr/lib/postgresql/16/bin/pg_ctl -D /tmp/pgdata -l /tmp/pg.log -o '-p 5433 -k /tmp' start"
- Compile-time DB `ullage` (api/.env, gitignored). Tests clone a seeded template DB per test (TEST_DATABASE_URL,
  default postgres://postgres@localhost:5433/postgres).
- After changing any query!: rm -rf .sqlx && mkdir .sqlx && touch src/lib.rs && SQLX_OFFLINE_DIR=$PWD/.sqlx cargo check --all-targets
- Next (optional): per-task rate limit is in-memory (N tasks => N x limit); CSP hash in nginx.conf/DEPLOY_AWS.md must track
  the inline theme <script> in web/index.html (frontend could move it to a file to drop the hash).
