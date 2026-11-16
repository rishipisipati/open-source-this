# Backend status (api lane) — DONE 2026-11-16
Done: all 37 endpoints per openapi.yaml; policy crate api/crates/policy (validate/evaluate/impact/diff, zone + UA helpers);
OIDC (EdDSA key sealed XChaCha20-Poly1305/HKDF, PKCE S256, single-use 60 s codes, amr pwd/mfa); seed; utoipa ApiDoc;
Dockerfiles, web/nginx.conf, docker-compose.yml (`docker compose config` OK), .env.example, DEPLOY_AWS.md.
Stubbed: none. Not started: none.
Last green check: cargo test --workspace (31 engine + 5 unit + 26 api + 7 oidc + 3 contract), clippy --workspace
--all-targets -D warnings, `cargo sqlx prepare --check`, SQLX_OFFLINE=true cargo build. Images not built (no daemon).
Deviations: env LINTEL_TRUSTED_PROXY_HOPS (count) replaces ADR's LINTEL_TRUSTED_PROXIES; SPA served by nginx (web), not api.
Next step (others): web lane uses LINTEL_DEV_ORIGIN or LINTEL_PUBLIC_URL=http://localhost:5173 with the Vite proxy.

## Run the api natively (port 8080)
    createdb lintel   # any Postgres 16
    cd api
    export DATABASE_URL=postgres://USER@127.0.0.1:5432/lintel
    export LINTEL_SECRET_KEY=$(openssl rand -base64 48)   # keep it: it decrypts the stored OIDC key
    export LINTEL_PUBLIC_URL=http://localhost:5173        # origin the browser uses (Vite dev) or :8080
    export LINTEL_COOKIE_SECURE=false LINTEL_SEED=true    # demo admin admin@lintel.dev / lintel-demo-admin
    cargo run --release          # migrations run at start; seed is idempotent; others: lintel-demo-user
Optional env: LINTEL_BIND (0.0.0.0:8080), LINTEL_DEV_ORIGIN (extra allowed Origin + CORS), LINTEL_TRUSTED_PROXY_HOPS (0),
LINTEL_COUNTRY_HEADER / LINTEL_RISK_HEADER, LINTEL_SEED_ADMIN_PASSWORD (>=12), RUST_LOG.
Build without a DB: SQLX_OFFLINE=true cargo build (uses api/.sqlx). After changing a query: cargo sqlx prepare --workspace -- --all-targets.
Tests need a DB (sqlx::test makes one per test): DATABASE_URL=postgres://postgres@127.0.0.1:5433/lintel cargo test --workspace
Spec dump: cargo run -- --print-openapi. Health: GET /healthz (also `lintel-api --healthcheck` for containers).
Dev DB used here: pg16 on 127.0.0.1:5433, data dir /tmp/pg-lintel (stopped).
