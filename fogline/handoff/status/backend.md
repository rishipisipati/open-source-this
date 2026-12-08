# backend status
done: api/ workspace (engine + server), all 25 operations, ingest worker, SSE, simulator, seed, auth, tests,
  docker-compose.yml, api/Dockerfile, web/Dockerfile, web/nginx.conf, .env.example, DEPLOY_AWS.md, arch/changes.md
in progress: none
not started: none (docker images never built here: no daemon)
stubbed: none
last green check (final): cargo test = 76 passed (47 engine, 6 server unit, 20 endpoint, 3 contract);
  cargo clippy --all-targets -D warnings clean; SQLX_OFFLINE=true cargo build ok (api/server/.sqlx, 59 queries);
  manual release run: seed 30 matches in 9.8 s, simulator 20x match streamed on /api/live + SSE, finalized into /api/matches

## run locally (Postgres 16 cluster on 5433, run as postgres user)
  su postgres -s /bin/bash -c "/usr/lib/postgresql/16/bin/pg_ctl -D /var/lib/postgresql/fogline -o '-p 5433 -k /tmp' -l /var/lib/postgresql/fogline.log start"
  (first time: initdb -D /var/lib/postgresql/fogline -U postgres --auth=trust; then
   psql -h 127.0.0.1 -p 5433 -U postgres -c "CREATE ROLE fogline LOGIN CREATEDB PASSWORD 'fogline'" -c "CREATE DATABASE fogline OWNER fogline")
  cd api && DATABASE_URL=postgres://fogline:fogline@127.0.0.1:5433/fogline FOGLINE_SEED=1 cargo run --release
  -> 127.0.0.1:7340, demo@fogline.local / fogline-demo, 30 seeded matches (seeding is skipped if the DB has users or matches)

## tests
  cd api && cargo test            # DATABASE_URL default comes from api/.cargo/config.toml (5433); sqlx::test makes temp DBs
  cargo clippy --all-targets -- -D warnings
## changing a query
  SQLX_OFFLINE=false SQLX_OFFLINE_DIR=$PWD/server/.sqlx cargo build   # needs the migrated dev DB; commit server/.sqlx
  (.cargo/config.toml sets SQLX_OFFLINE=true by default; env vars override it)

## layout
  engine/src: gsi (lenient parse), tick (normalize, 1 tick/s), networth, derive (series, deaths, items, aggregates,
    snapshot), moments (moments.md), bench (medians/trends/benchmarks), sim (ChaCha20 simulator + seed_plan), constants
  engine/data/{items,heroes}.json from scripts/gen-constants.mjs (dotaconstants 10.9.0, MIT)
  server/src: routes (handlers), ingest (accept + worker + lifecycle; batch mode for seeding), auth, db (UNNEST writes),
    sim_task, seed, state, contract (route table used by tests/contract.rs)

## deviations / notes
- crates live at api/engine + api/server (task), not crates/* (ADR). FOGLINE_SEED=1 (FOGLINE_DEMO=1 also accepted).
- CSRF 403 is documented globally, not per operation in openapi.yaml: see handoff/arch/changes.md.
- Seeding skips gsi_raw (synthetic data, regenerable from seeds).
- web/Dockerfile assumes npm + package-lock.json and Vite output `dist` (BUILD_DIR build arg); adjust if the frontend differs.
next step: frontend integration; optional: faster seeding (currently ~0.3 s/match in release).
