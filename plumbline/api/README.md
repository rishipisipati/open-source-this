# Plumbline API (Rust)

Axum 0.8 + Tokio + sqlx 0.8 (Postgres 16). One binary; modules: `http` (routes, auth, Origin check, Problem
errors, 4-dp rounding), `store` (shared queries, attempt finalisation, analysis cache), `engine` (pure
psychometrics: analysis, evaluate, assemble, simulate, scoring), `seed` (idempotent demo data).
Contract: `openapi.yaml` (copy of handoff/arch/openapi.yaml); `tests/contract.rs` checks the generated spec against it.

## Run locally (snippet for the root README)

```bash
# Postgres 16 reachable at $DATABASE_URL; migrations run at start-up.
export DATABASE_URL=postgres://plumbline:plumbline@localhost:5432/plumbline
export SEED_DEMO=true PLUMBLINE_ADMIN_PASSWORD=plumbline-demo-2026 PLUMBLINE_COOKIE_SECURE=false
export PLUMBLINE_PUBLIC_ORIGIN=http://localhost:8080 PLUMBLINE_ALLOWED_ORIGINS=http://localhost:5173
cargo run            # API on :8080 (PLUMBLINE_BIND)
```
Or `docker compose up --build` from the repo root, then open http://localhost:8080
(sign in `admin@plumbline.dev` / `plumbline-demo-2026`; candidate player codes `PLX-DEMO-0001`, `PLX-DEMO-0002` (1.5x time)).

## Develop

```bash
export DATABASE_URL=postgres://...      # a migrated DB for compile-time query checks; tests create their own DBs
cargo test                              # engine unit tests, contract test, integration tests (#[sqlx::test])
cargo clippy --all-targets -- -D warnings
SQLX_OFFLINE=true cargo check           # uses the committed .sqlx query data
# After changing any query!: regenerate .sqlx (equivalent of `cargo sqlx prepare`, no sqlx-cli needed)
rm -rf .sqlx && mkdir .sqlx && touch src/lib.rs && SQLX_OFFLINE_DIR=$PWD/.sqlx cargo check --all-targets
```
The container health probe is `plumbline-api healthcheck` (GET /api/health on the local port; no curl in distroless).
