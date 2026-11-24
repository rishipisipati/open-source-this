# Starter template (domain-agnostic plumbing, verified)

Instantiate: `scripts/init.sh <slug> <Name> [dir]` (default `../<slug>`). It copies this tree, replaces
`zeromemory` / `Church of Zero Memory` / `ZEROMEMORY` (uppercase slug) in contents and file names, and copies
`handoff/arch/openapi.base.yaml` -> `openapi.yaml`, `endpoints.base.md` -> `endpoints.md`.
Never run checks inside the template itself (keep it free of target/, node_modules/, dist/).

## What's included (working + tested)
- **api/** Axum 0.8 + sqlx 0.8 (rustls), no OpenAPI codegen. Graceful shutdown (Ctrl-C + SIGTERM), `<slug>-api healthcheck`
  subcommand, problem+json `AppError`, cookie sessions (argon2id, sha256 token hash, 12 h sliding / 7 d absolute,
  cookie re-issued on refresh, rotation on login), Origin-check CSRF on unsafe methods, login rate limiter
  (fails closed; socket IP unless `<ENV>_TRUSTED_PROXY_HOPS`), `CurrentUser` extractor, demo admin seed
  (12-char minimum), empty `seed_demo` hook, hourly session purge, `.sqlx` offline data, distroless Dockerfile.
- **tests**: `tests/common` harness (template DB cloned per test, `TestApp`, `expect` = status + body-vs-YAML
  validation), `tests/auth.rs` (10 tests), `tests/contract_coverage.rs` (fails if any (method, path) in
  `openapi.yaml` has no `expect`/`assert_contract` call in tests/*.rs). ONE contract mechanism: real response
  bodies validated against the YAML; no utoipa annotations to maintain per handler.
- **web/** Svelte 5 + TS strict + Tailwind 4. App shell (nav from `src/routes/index.ts` ROUTES, theme toggle,
  user menu, optional status slot, g-key shortcuts), SignIn (safe `?next=`), NotFound, Home placeholder (gallery),
  openapi-fetch client (credentials, `VITE_API_BASE`, 401 -> sign-in), stores (session, toast, theme, Resource),
  `format.ts`, components: Button Input Select Table(+SortHeader, rowNav) Drawer Modal ConfirmDialog ToastHost
  EmptyState ErrorState Skeleton/SkeletonRows Badge Kbd Tabs Segmented Spinner ThemeToggle TopBar Logo.
  Neutral `tokens.css` (light + dark). nginx.conf (SPA fallback, /api proxy, CSP without hashes), Dockerfile.
- **e2e**: Prism mock auto-started; `expectNoSeriousA11y(page)`; auth, a11y (light+dark per SCREENS), components.
  `tests/integration/smoke.spec.ts` walks ROUTES against a real stack (marked WRITE ACTION slot).
- **root**: docker-compose.yml, .env.example, DEPLOY_AWS.md (VPC, RDS, Secrets, ECR, IAM, ACM, ALB, ECS, S3 +
  CloudFront + headers policy, redeploy, teardown), LICENSE (MIT), README.template.md.

## How each lane extends it (adjust, never rebuild auth/CSRF/sessions/rate limit/components/Docker/nginx/AWS)
- **ARCH**: edit `handoff/arch/openapi.yaml` (from the base): add tags, paths, schemas; reuse `components.responses`
  (Unauthorized, NotFound, Conflict, ValidationFailed...). Add lines to `endpoints.md`. Keep the auth part as is.
- **BACKEND**: migrations `api/migrations/0002_*.sql`+ (index reasons as comments); pure rules in `src/domain/`
  (add `pub mod domain;` to lib.rs); queries in `src/store/<thing>.rs`; DTOs in `src/model.rs`; handlers in
  `src/http/<thing>.rs`, routed in `http/mod.rs` `protected`; every new YAML operation needs an `expect(..)` test;
  demo data in `seed.rs::seed_demo` (UNNEST bulk insert). Tests: `mod common;` + `TestApp::authed()` + `expect(...)`.
  After any `query!` change: `cd api && rm -rf .sqlx && mkdir .sqlx && touch src/lib.rs && SQLX_OFFLINE_DIR=$PWD/.sqlx cargo check -q --all-targets`
  (needs `api/.env` with `DATABASE_URL=postgres://postgres@localhost:5433/<slug>` and migrations applied).
- **FRONTEND**: `npm run gen:api` after ARCH changes (commit `schema.d.ts`; Docker can't reach ../handoff);
  designer replaces `tokens.css` values (keep names); add screens to ROUTES, aliases to `api/types.ts`; replace
  Home (move its component checks to real screens); add each screen to e2e `SCREENS` and smoke `ROUTES`.

## Quiet check commands
```bash
cd api && export CARGO_TARGET_DIR=$PWD/target   # or reuse another project's target dir to save build time
cargo build -q --message-format short 2>&1 | tail -40
SQLX_OFFLINE=true cargo build -q --message-format short 2>&1 | tail -40
cargo clippy -q --all-targets --message-format short -- -D warnings 2>&1 | tail -40
cargo test -q 2>&1 | grep -E 'test result|FAILED|panicked'            # Postgres on :5433 (TEST_DATABASE_URL)
cd web && npm install --no-audit --no-fund 2>&1 | tail -3
npm run gen:api 2>&1 | tail -3; npm run check 2>&1 | tail -15; npm run lint 2>&1 | tail -15; npm run build 2>&1 | tail -10
npm run test:e2e 2>&1 | grep -v '^\s*$' | tail -30                    # Playwright --reporter=line, preinstalled Chromium
# smoke vs real API: run the API with APP_ORIGIN=http://localhost:4173 COOKIE_SECURE=false, then
npm run build && API_PROXY_TARGET=http://localhost:8080 npx vite preview &
SMOKE_BASE_URL=http://localhost:4173 SMOKE_EMAIL=admin@<slug>.dev SMOKE_PASSWORD=<slug>-demo-2026 npm run test:smoke 2>&1 | tail -15
docker compose config -q                                              # validate only; no daemon here
```
Never `playwright install` (tests/browser.ts resolves the preinstalled Chromium). Stop every server you start.

## Postgres in the sandbox (binaries in /usr/lib/postgresql/16/bin, port 5433)
```bash
PG=/usr/lib/postgresql/16/bin
[ -d /tmp/pgdata ] || su postgres -s /bin/bash -c "$PG/initdb -D /tmp/pgdata -U postgres -A trust" >/dev/null
su postgres -s /bin/bash -c "$PG/pg_ctl -D /tmp/pgdata -l /tmp/pg.log -o '-p 5433 -k /tmp' start"
psql -h localhost -p 5433 -U postgres -c "CREATE DATABASE <slug>"    # compile-time DB (api/.env)
su postgres -s /bin/bash -c "$PG/pg_ctl -D /tmp/pgdata stop"          # when done
```
