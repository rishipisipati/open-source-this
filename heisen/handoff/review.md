# Review (2026-12-06)

## Check results (after fixes)
- cargo fmt --check: clean. cargo clippy --workspace --all-targets -D warnings (SQLX_OFFLINE): clean.
- SQLX_OFFLINE cargo build --workspace: OK. cargo test --workspace (heisen_build DB): 94 passed, 0 failed.
- web: npm run check 0 err/0 warn; lint clean; build OK; test:e2e 50/50.
- redocly lint openapi.yaml: valid, 1 warning (GET /health has no 4xx; accepted).
- Not executable here: Docker builds, compose, GitHub workflow (read carefully; see below).

## Fixed
- openapi.yaml: added `Forbidden` response (403 problem+json, CSRF) and `403` on the 9 cookie-auth mutating ops
  (signIn, signOut, createIngestToken, previewPolicy, applyPolicy, updateTest, createQuarantines, extendQuarantines,
  releaseQuarantines); regenerated web/src/lib/api/schema.d.ts (`npm run gen:api`).
- api/src/ingest.rs:178: quarantine snapshot is a HashSet (was Vec::contains per result, O(results x quarantines)); query text unchanged, no .sqlx change.
- Verified OK, no change needed: parameterized SQL only; CSRF Origin guard on all unsafe routes (incl. sign-in); login limiter
  fails closed, socket IP unless TRUSTED_PROXY_HOPS; sliding session re-issues cookie; password min 10 on seed/ensure_admin/CLI
  `user add` (all go through hash_password); ingest tokens stored as sha256; 1 MB JSON / 10 MB ingest body limits; nginx
  security headers + CSP hashes; CloudFront response-headers policy in DEPLOY_AWS.md section 8; UNNEST bulk inserts; no
  unwrap/expect/any/ts-ignore/console/TODO outside tests; no hardcoded hex colors.

## High
(none)

## Medium
1. 10x story: every ingest runs a full recompute over the 180-day horizon inside the ingest txn, loading all results into memory
   and rewriting test_stats/streaks/KPIs, serialized per project by advisory lock - api/src/recompute.rs:15,34 and
   api/src/ingest.rs:263. At ~1M results (~1k tests) each upload holds the project lock for seconds and CI uploads queue behind it
   (and sharded jobs multiply this). Needs incremental/async recompute (queue + debounce) before the 10x claim holds. Not benchmarked at 1M here.
2. CI `.sqlx` freshness step globs migrations: `psql -f api/migrations/*_init.sql` - ci/github-workflow.yml:70. Breaks as soon as a
   second migration is added (and skips non-init ones); apply all migrations in order (e.g. `heisen migrate` or loop).
3. Docker images / compose / workflow never executed: first build may surface failures (api/Dockerfile:10-18 relies on
   api/Dockerfile.dockerignore re-including .sqlx; rust:1.97-slim-bookworm tag unverified). Run `docker compose up --build` once before release.
4. Demo credentials baked into defaults: HEISEN_ADMIN_PASSWORD defaults to `heisen-demo` when HEISEN_SEED=1 (api/src/config.rs:71) and
   docker-compose.yml:30 ships it with HEISEN_INSECURE_COOKIES=1; fine for the demo, but compose users who expose port 3000
   get a known admin password. Document loudly or require an explicit password outside seed mode.

## Low
5. Component CSS uses raw px for spacing/radius widely (e.g. web/src/App.svelte:186-260) instead of --spacing tokens; one rgb()
   highlight in web/src/app.css:317. Visually consistent but not token-driven.
6. CSRF accepts unsafe requests with neither Origin nor Sec-Fetch-Site (api/src/csrf.rs:88-91) - intentional for curl/CLI; SameSite=Lax
   covers browsers. Auth-logic call, record only.
7. nginx CSP keeps `style-src 'unsafe-inline'` (web/nginx.conf:21; Svelte style attributes) - acceptable, noted.
8. Seed is 277 runs / 456 tests / ~142k results, ~1/7 of the 1M scale target; no load benchmark in CI.
