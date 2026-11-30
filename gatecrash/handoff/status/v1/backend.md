# backend status
DONE (2026-11-27). Last green: cargo build, SQLX_OFFLINE=true build, cargo clippy --all-targets -D warnings,
cargo test (24 unit + 10 auth + 9 banks + 6 rides + coverage 2/2: all 16 contract ops covered), `docker compose config -q`.

## Run the API (migrations + demo seed) on :8080 against Postgres :5433
```bash
PG=/usr/lib/postgresql/16/bin   # start cluster if needed (see TEMPLATE.md), then once:
psql -h localhost -p 5433 -U postgres -c "CREATE DATABASE gatecrash_dev"   # empty DB; app migrates + seeds it
cd /home/claude/build/gatecrash/api && CARGO_TARGET_DIR=$PWD/target cargo build -q && \
DATABASE_URL=postgres://postgres@localhost:5433/gatecrash_dev APP_ORIGIN=http://localhost:4173,http://localhost:8080 \
COOKIE_SECURE=false SEED_DEMO=true DEMO_ADMIN_EMAIL=admin@gatecrash.dev DEMO_ADMIN_PASSWORD=gatecrash-demo-2026 \
GATECRASH_BIND=127.0.0.1:8080 ./target/debug/gatecrash-api
```
Login admin@gatecrash.dev / gatecrash-demo-2026. DB `gatecrash` (api/.env) is the compile-time DB (schema applied by psql,
no _sqlx_migrations) - don't run the app against it. Reset demo: drop + recreate gatecrash_dev.

## Layout
- migrations/0002_domain.sql = arch/schema.sql verbatim.
- src/domain/: rasch (p, info, EAP 61 nodes), rng (SplitMix64 per seed+seq stream, no rand dep), ride (select max-info
  randomesque top5 / no repeats / then least-recently-seen, shuffle, speed, distance, label, scoring `apply`), scale,
  calibrate (JMLE + N(0,1) person prior + weak N(prior,4) item regulariser, centring, n<20 shrink, clamp ±4),
  import (hand-rolled RFC4180 CSV + JSON, per-row errors, file errors).
- src/store/{banks,rides}.rs (all query! macros; UNNEST for import, calibration update, seed). src/http/{banks,rides}.rs.
- Answer = one tx: ride FOR UPDATE -> presentation -> replay (200 replayed:true) | 409 not-open | score+EAP+next.
  Starts lock the users row (serialises one-active-ride). Import: BankFile extractor (415 / 413 problem+json,
  DefaultBodyLimit 1 MB on both import routes); commit re-validates, 422 import-rejected `rows.<n>.<field>`.
- Errors added: PayloadTooLarge, UnsupportedFileType, ImportRejected; banks_user_name_uq -> 409 name-taken.
- Seed: api/seed/banks.json (3x40 original items, validated by the import rules in a unit test), api/seed/sample.csv
  (served by GET /api/banks/sample.csv); 6 rides simulated with the real rules (`seed::simulate_ride`), bulk UNNEST.
- Ops: Dockerfile copies seed/; nginx client_max_body_size 2m (API owns the 1 MB 413); DEPLOY_AWS notes; .env.example.

## Notes / decisions (no contract change needed)
- last_ride (GET /banks) = latest ride with >= 1 gate, any status. Bank.last_ride_at = latest finished ride's ended_at.
- Items table sorts/pages in memory (<= 2,000 rows). Invalid query params -> 400 (contract has no 422 there).
- Validate file-level errors -> 422 `validation` with errors.file; commit file-level -> 422 `import-rejected` detail.
Next: none. Frontend can run against the command above.
