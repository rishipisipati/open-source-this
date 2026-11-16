# backend status (lane: BACKEND)
Updated: 2026-11-15 (milestone 3: DONE; all checks green)

## Done
- api/ crate (Axum 0.8, sqlx 0.8 query! macros, utoipa 5, argon2 0.5). All 34 endpoints per openapi.yaml.
- migrations/0001_init.sql = handoff/arch/schema.sql minus BEGIN/COMMIT. api/.sqlx offline data (138 queries).
- auth (argon2id, sha256-hashed sessions, 12 h sliding + 7 d cap, cookie re-issued on slide, Origin CSRF on all
  cookie routes incl. login, limiter: per-email DB lock 5/60 s + in-memory email/IP counters, fails closed;
  IP from socket unless MUSTER_TRUSTED_PROXY_HOPS), min password length 12 (config + hash_password).
- ingest (one tx; hysteresis N/M with saturating counters; evidence copied; bulk UNNEST writes; jobs out),
  ticker (offline 3x interval, stale runs, rollout release/breaker/advance, coalesced fleet.delta, hourly prune),
  SSE (broadcast 1024, lag/Last-Event-ID gap -> resync, 15 s ping), simulator (2 s ticks, 15 slots; incidents:
  nw-app-02 CPU peg min 1-8 of each 20, nw-db-01 disk filling, NW-WH2-* offline min 10-14, CCU-TELLER-04 mem leak;
  deterministic script/patch outcomes; LSA-2026-0398 fails 16% to trip breakers), seed (~8.5 s incl. 24 h samples).
- tests: 14 unit + 28 integration (sqlx::test; every endpoint happy+error) + 2 contract (utoipa vs openapi.yaml:
  paths, methods, status codes, operationIds).
- api/Dockerfile (distroless nonroot; `muster-api healthcheck`), web/Dockerfile, web/nginx.conf, docker-compose.yml,
  .env.example, DEPLOY_AWS.md. `docker compose config -q` OK. Images never built (no daemon use allowed).
- handoff/arch/changes.md: "Proposed (backend)" (/healthz, undocumented 422s, 409 when no device needs a patch).

## Not done / notes
- web smoke test reads a *DEMO*PASSWORD* line from .env.example; ours is MUSTER_ADMIN_PASSWORD (use SMOKE_PASSWORD).
- Images not built/tested; first `docker compose up --build` is unverified.

## How to run (local)
- Postgres: `su postgres -s /bin/bash -c "/usr/lib/postgresql/16/bin/pg_ctl -D /tmp/pgdata-muster -o '-p 5433' -l /tmp/pgdata-muster/log.txt start"`
- Build/test: DATABASE_URL=postgres://postgres@localhost:5433/muster_build (schema applied via psql);
  cargo test; cargo clippy --all-targets -- -D warnings. Offline: SQLX_OFFLINE=true cargo build.
- Regenerate .sqlx (no sqlx-cli installed): DATABASE_URL=... SQLX_OFFLINE_DIR=$PWD/.sqlx; touch src/*.rs; cargo check --all-targets
- Run: DATABASE_URL=postgres://postgres@localhost:5433/muster MUSTER_SEED=true MUSTER_SIMULATOR=on
  MUSTER_ADMIN_PASSWORD='Muster-Demo-2026!' MUSTER_COOKIE_SECURE=false MUSTER_BIND=127.0.0.1:8080 cargo run
- Unsafe requests need Origin == MUSTER_PUBLIC_ORIGIN (default http://localhost:8080).

## Last green check
- 2026-11-15: cargo build, cargo test (44 passed), clippy --all-targets -D warnings (online + SQLX_OFFLINE), fresh-DB
  run with seed + simulator: healthcheck OK, login OK, SSE hello + fleet.delta, live alerts open. Postgres stopped.
