# Tranche API — local development

Rust workspace with two crates:

| Crate | What |
|---|---|
| `crates/engine` (`tranche-engine`) | Pure math, no I/O: exact rationals (`num-rational`), ledger replay + as-of projection, vesting, priced round with post-money SAFE conversion and pool shuffle, exit waterfall + exact breakpoints, explain traces. Unit-tested against every golden example in `handoff/arch/domain-math.md`. |
| `crates/server` (`tranche` binary, `tranche_server` lib) | Axum + Tokio + sqlx (compile-checked queries), auth, the 40 contract operations under `/api`, utoipa annotations, CLI. |

Migrations live in `migrations/` (copied verbatim from `handoff/arch/schema.sql`) and are embedded in the binary (`sqlx::migrate!`); `tranche serve` applies them at start-up.

## Prerequisites

- Rust 1.97+ (`rustup`), Postgres 16 (local binaries or a container).
- Nothing else: `sqlx-cli` is optional (see "Offline query data" below).

## 1. Start Postgres

Any Postgres 16 works. Without Docker, run a throwaway cluster on port 5433:

```sh
mkdir -p ~/.tranche-pg && initdb -D ~/.tranche-pg/data -U postgres --auth=trust
pg_ctl -D ~/.tranche-pg/data -o "-p 5433 -k /tmp" -l ~/.tranche-pg/log start
createdb -h localhost -p 5433 -U postgres tranche
# … later: pg_ctl -D ~/.tranche-pg/data stop
```

(`initdb` refuses to run as root; use a normal user, or `su postgres -s /bin/bash -c "…"`.)

Or with Docker: `docker compose up -d db` and use `postgres://tranche:tranche-dev-only@localhost:5432/tranche` after publishing the port.

## 2. Environment

| Variable | Default | Meaning |
|---|---|---|
| `DATABASE_URL` | — (required) | e.g. `postgres://postgres@localhost:5433/tranche`. Add `?sslmode=require` for RDS. |
| `TRANCHE_BIND` | `0.0.0.0:8080` | Listen address. |
| `TRANCHE_PUBLIC_URL` | `http://localhost:8080` | Origin users browse to. Mutating requests must send this `Origin` (CSRF); `https://` adds `Secure` to the cookie. |
| `TRANCHE_EXTRA_ORIGINS` | — | Comma list of extra accepted origins (dev: `http://localhost:5173` for Vite). |
| `TRANCHE_CORS_ORIGINS` | — | Comma list for CORS with credentials (normally empty; the app is same-origin). |
| `TRANCHE_ADMIN_USERNAME` / `TRANCHE_ADMIN_PASSWORD_HASH` | — | First admin, created at start-up only when `users` is empty. The hash is an argon2 PHC string (`tranche hash-password`). With neither set and no users, `/api/auth/status` reports `setupRequired: true` and login returns `503`. |
| `TRANCHE_ADMIN_DISPLAY_NAME` | username | Display name of that admin. |
| `TRANCHE_SEED_DEMO` | `false` | Load the demo companies at start-up when there are none. |
| `TRANCHE_LOGIN_PER_MINUTE` / `TRANCHE_STATUS_PER_MINUTE` | `5` / `120` | Throttles (per ip+username / per ip). |
| `TRANCHE_LOG_FORMAT` | `pretty` | `json` for structured logs. `RUST_LOG` filters (`info,tower_http=info,sqlx=warn`). |
| `TRANCHE_DB_MAX_CONNECTIONS` | `20` | Pool size. |

Demo credentials (also in `/.env.example`): **admin / tranche-demo**.

```sh
export DATABASE_URL=postgres://postgres@localhost:5433/tranche
export TRANCHE_ADMIN_USERNAME=admin
export TRANCHE_ADMIN_PASSWORD_HASH="$(TRANCHE_PASSWORD=tranche-demo cargo run -q -- hash-password)"
export TRANCHE_EXTRA_ORIGINS=http://localhost:5173
```

## 3. Migrate, seed, run on :8080

```sh
cargo run -- migrate          # apply migrations
cargo run -- seed             # create the env admin (if needed) and load Northwind Robotics + Larkspur Bio
cargo run                     # = `tranche serve` on $TRANCHE_BIND (default 0.0.0.0:8080)
curl localhost:8080/healthz   # → ok
```

Web app in dev: in `web/`, `TRANCHE_API_PROXY=http://localhost:8080 TRANCHE_API_PROXY_STRIP=false npm run dev`, then open http://localhost:5173 (keep `TRANCHE_EXTRA_ORIGINS=http://localhost:5173` on the API).

### CLI

```text
tranche [serve]                       migrations + first admin + optional seed + HTTP server
tranche migrate                       apply migrations
tranche seed                          load demo companies if the workspace is empty
tranche user add <name> [--display-name N] [--role admin|member]
tranche user set-password <name>      (signs that user out everywhere)
tranche user set-role <name> admin|member
tranche user disable|enable <name>
tranche user list
tranche hash-password                 argon2id PHC string (TRANCHE_PASSWORD or stdin)
tranche healthcheck                   GET /healthz on the local server (container health check)
tranche openapi                       print the utoipa-generated OpenAPI JSON
```

Passwords for `user add` / `set-password` come from `TRANCHE_PASSWORD` or stdin. In compose: `docker compose exec -e TRANCHE_PASSWORD='…' api tranche user add maya --role member`.

## 4. Tests, lints

```sh
export DATABASE_URL=postgres://postgres@localhost:5433/tranche   # needs CREATEDB: sqlx::test makes a DB per test
cargo test                                   # engine goldens + contract test + integration tests
cargo clippy --all-targets -- -D warnings
```

- `crates/engine` unit tests: every worked example of domain-math (`captable_os_fd_01`, `vesting_01`, `round_pre_caps_01`, `round_pre_discount_iter_01`, `round_decimal_trap_01`, `round_post_pool_01`, `waterfall_mixed_01..07` incl. cents, `breakpoints_mixed_01` incl. tail slopes, `waterfall_safe_exit_01..03`) plus the two property tests (closed-form vs iterative waterfall on 325 random cases; round invariants on 200 random rounds).
- `crates/server/tests/contract.rs`: the utoipa spec vs the frozen `../handoff/arch/openapi.yaml` (paths, methods, operationIds, status codes, component schema property names). It reads the handoff file, so run it from the full repo checkout.
- `crates/server/tests/api.rs`: every operation with a happy path and an error path against real Postgres.

## Offline query data (`.sqlx/`)

`sqlx::query!` macros are checked against a live database at compile time when `DATABASE_URL` is set, and against the committed `.sqlx/` files when `SQLX_OFFLINE=true` (Docker builds). After changing any query, refresh it:

```sh
cargo sqlx prepare --workspace        # if sqlx-cli is installed, or equivalently:
rm -f .sqlx/*.json && cargo clean -p tranche && SQLX_OFFLINE_DIR=$PWD/.sqlx cargo build --all-targets
SQLX_OFFLINE=true cargo build          # verify
```

## Containers

`api/Dockerfile` (context `./api`): `rust:1.97-slim-bookworm` builder with `SQLX_OFFLINE=true`, distroless `cc-debian12:nonroot` runtime, health check via `tranche healthcheck`. The root `docker-compose.yml` runs `db`, `api` and `web` (nginx serving the SPA and proxying `/api`). See `/DEPLOY_AWS.md` for AWS.
