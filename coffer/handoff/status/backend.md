# backend status (2026-11-20)
- done: api/ crate (Axum 0.8, sqlx 0.8 compile-checked macros + committed .sqlx, utoipa 5, object_store 0.12);
  migrations 0001 (= schema.sql) + 0002 (audit action link.open); reach engine (src/engine); 35 endpoints (src/routes);
  scan; Storage trait (local default, S3 via `--features s3`, in-memory for tests); auth (argon2id, sessions, CSRF,
  login rate limit, view-as); seed (src/seed.rs); C1 added to handoff/arch/openapi.yaml + endpoints.md (copy in
  api/tests/fixtures/openapi.yaml, test asserts they are identical); api/Dockerfile, web/Dockerfile, web/nginx.conf,
  docker-compose.yml, .env.example
- in progress: none (DEPLOY_AWS.md done)
- stubbed / notes: folder share links return 409 folder_link_unsupported (per C1); scan lists the bucket into memory
  and sorts (fine to ~1M keys); web/.dockerignore would speed the web image build (web lane owns it)
- last green (Postgres 16 on 127.0.0.1:5433, role coffer/coffer):
  cargo test (19 unit + 70 integration incl. 5 contract, every endpoint happy+error) ok; cargo clippy --all-targets -- -D warnings ok;
  SQLX_OFFLINE=true cargo build ok; SQLX_OFFLINE=true cargo check --features s3 ok; docker compose config -q ok
## api README (run from /home/claude/build/coffer/api)
- start PG: mkdir -p /tmp/pg && chown postgres /tmp/pg && su postgres -s /bin/bash -c "/usr/lib/postgresql/16/bin/initdb -D /tmp/pg/data -A trust && /usr/lib/postgresql/16/bin/pg_ctl -D /tmp/pg/data -o '-p 5433 -k /tmp/pg -c listen_addresses=127.0.0.1' -l /tmp/pg/log start"
  then: psql -h /tmp/pg -p 5433 -U postgres -c "CREATE ROLE coffer LOGIN SUPERUSER PASSWORD 'coffer'" -c "CREATE DATABASE coffer OWNER coffer"
- export DATABASE_URL=postgres://coffer:coffer@127.0.0.1:5433/coffer   (tests create their own DBs: role needs CREATEDB)
- cargo build && cargo test && cargo clippy --all-targets -- -D warnings
- SQLX_OFFLINE=true cargo build ; SQLX_OFFLINE=true cargo check --features s3 ; contract only: cargo test --test api contract
- refresh offline data after SQL changes: cargo sqlx prepare -- --all-targets (sqlx-cli 0.8.6)
- run + seed: DATABASE_URL=... COFFER_SOURCES="Fernhill bucket=local:/tmp/coffer-bucket" COFFER_SEED=fernhill
  COFFER_PUBLIC_ORIGIN=http://localhost:8080 COFFER_BIND=127.0.0.1:8081 cargo run  -> admin@fernhill.example / fernhill-demo-2026
- compose: docker compose up --build -> http://localhost:8080
- next: lead runs the commands above; Postgres was stopped (restart: su postgres -s /bin/bash -c "/usr/lib/postgresql/16/bin/pg_ctl -D /tmp/pg/data -o '-p 5433 -k /tmp/pg -c listen_addresses=127.0.0.1' -l /tmp/pg/log start")
