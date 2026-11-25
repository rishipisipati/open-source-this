# ENV — this machine (overrides RULES.md "Environment" where they differ)
Host: macOS (arm64), 10 CPUs to Docker, Node 22 on the host. **No Rust or Postgres on the host.** Docker works.
- **Postgres 16**: container `winnow-pg` (network `winnow-dev`), host `localhost:5433`, trust auth, user `postgres`.
  DBs `winnow` (compile-time) and `winnow_scratch` (ARCH freeze gate). From the host: `docker exec -i winnow-pg psql -U postgres -d <db>`.
- **Rust 1.88** (+clippy, rustfmt, psql client): container `winnow-rust`, repo mounted at `/work`, target dir `/target`
  (named volume, never `cargo clean`), cargo registry cached. Run every cargo/sqlx command through
  `handoff/rx.sh '<cmd>'` from your host cwd (it maps the cwd and sets DATABASE_URL / TEST_DATABASE_URL to
  `winnow-pg:5432`). Inside the container Postgres is `winnow-pg:5432`, NOT localhost:5433.
  Write `api/.env` as `DATABASE_URL=postgres://postgres@winnow-pg:5432/winnow`.
- **Running the API for smoke/e2e**: start it inside `winnow-rust` bound to `0.0.0.0:8080`; the host reaches it at
  `http://localhost:8081` (host port 8080 is taken by another project). Use `API_PROXY_TARGET=http://localhost:8081`.
  Run long-lived servers with `docker exec -d` and stop them when done (`docker exec winnow-rust pkill winnow-api`).
- **Docker images**: you may run `docker compose config -q`; do not `docker compose up` or build images (lead decides).
- **Playwright**: Chromium is NOT preinstalled here. FRONTEND may run `npx playwright install chromium` once
  (user approved package downloads). npm/crates.io downloads are allowed; datasets never.
