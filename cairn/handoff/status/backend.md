# backend status (2026-11-16)
## Done (all green)
- api/ Rust crate (Axum 0.8, sqlx 0.8 compile-checked macros, utoipa 5, argon2id, tower-http trace/CORS)
- Engine (api/src/engine, pure): cat (EAP 61 nodes, round-robin + randomesque top-5, stop rules, RNG streams),
  scale, norms, rule (aim/OLS/decision), sim (simulator + in-memory runner), items (15 templates, b from params)
- All 22 endpoints (api/src/routes/*), problem+json errors, Origin CSRF check, sliding sessions, login limiter
- Seed (api/src/seed.rs, CAIRN_SEED=1, idempotent, ~2.5 s debug): 140 students, 793 items, 779 sessions,
  33 progress-monitored students with goals/interventions/weekly probes (verdicts vary), spring window open
- Migrations: 0001_init.sql (= handoff schema.sql), 0002_defaults.sql (settings row + 21 tier cuts)
- api/.sqlx via `cargo sqlx prepare -- --all-targets` (sqlx-cli 0.8.6 installed in ~/.cargo/bin)
- docker-compose.yml, api/Dockerfile (distroless, `cairn healthcheck`), web/Dockerfile, web/nginx.conf, .env.example, DEPLOY_AWS.md
## Last green check
- cargo build; SQLX_OFFLINE=true cargo build; cargo clippy --all-targets -D warnings; cargo test:
  28 unit + 40 integration (tests/api.rs, every endpoint happy+error) + 2 contract (tests/contract.rs) pass
## Not done / notes
- Docker images never built (no daemon here). Contract notes for the lead in handoff/arch/changes.md
  (env var names, `bad-request` slug, SE<0.30 unreachable within 30 Rasch items).
## How to run
- Postgres: su postgres -s /bin/bash -c "/usr/lib/postgresql/16/bin/pg_ctl -D /tmp/cairn-pg -o '-p 5433 -k /tmp -c listen_addresses=localhost' -l /tmp/cairn-pg.log start"
- Compile-time/test DB: cairn_build (schema via psql). Tests: cd api && DATABASE_URL=postgres://postgres@localhost:5433/cairn_build cargo test
- API: cd api && DATABASE_URL=postgres://postgres@localhost:5433/cairn CAIRN_SEED=1 CAIRN_COOKIE_SECURE=false cargo run
  (DB `cairn` must exist: createdb -h localhost -p 5433 -U postgres cairn). Web dev proxy: CAIRN_API_PROXY=http://localhost:8080 npm run dev
- Demo users: teacher@cairn.test / admin@cairn.test, password cairn-demo-2026
- After changing SQL: cargo sqlx prepare -- --all-targets (needs DATABASE_URL=.../cairn_build with current schema)
