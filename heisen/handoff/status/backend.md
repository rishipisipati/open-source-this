SLICE READY: `cd /home/claude/build/heisen && DATABASE_URL=postgres://postgres@127.0.0.1:5433/heisen HEISEN_SEED=1 HEISEN_INSECURE_COOKIES=1 HEISEN_BIND=0.0.0.0:8080 HEISEN_ALLOWED_ORIGINS=http://localhost:5173,http://127.0.0.1:5173,http://localhost:4173,http://127.0.0.1:4173 nohup ./target/stable/heisen > /tmp/heisen-8080.log 2>&1 &`, port 8080, demo login admin@heisen.local/heisen-demo

# backend status (updated 2026-12-06 17:02 UTC) - DONE, full API live
Stable 8080: FULL API (all 25 ops), release build copied to target/stable/heisen, restarted 16:56 (milestone 2).
  DB `heisen`, seeded 16:33 UTC (seed is anchored to seed time; "expires tomorrow" = 16:33 + ~22h).
  Stop: `pkill -f target/stable/heisen`. Log: /tmp/heisen-8080.log. Health: `curl localhost:8080/api/v1/health`.
  Reseed: stop, `psql -h 127.0.0.1 -p 5433 -U postgres -c 'drop database heisen' -c 'create database heisen'`, start.
Postgres 16: port 5433, socket /tmp, user postgres (trust). Start if down:
  `su postgres -s /bin/bash -c "/usr/lib/postgresql/16/bin/pg_ctl -D /var/lib/postgresql/heisen -o '-p 5433 -k /tmp' -l /tmp/pg-heisen.log start"`
DBs: heisen (stable), heisen_dev (my 8090 dev runs), heisen_build (schema only; DATABASE_URL for sqlx compile + sqlx::test).
Vite proxy uses changeOrigin, so CSRF Origin check needs HEISEN_ALLOWED_ORIGINS (set above).

## Done (last green check 17:00: fmt --check, clippy -D warnings (SQLX_OFFLINE), 94 tests, SQLX_OFFLINE build, release build)
- engine/: classify, flip+Wilson, evidence pairs, broken streaks, KPIs+series, normalize, simulate, cell (30 unit tests)
- api/: all 25 endpoints, session auth (sliding re-issue), CSRF Origin guard, login rate limit (IP+email, fail-closed,
  TRUSTED_PROXY_HOPS), problem+json + X-Request-Id, JUnit parser (JUnit/Jest/pytest/Playwright/cargo2junit),
  ingest (UNNEST, recompute in txn under advisory lock), seed (HEISEN_SEED=1), CLI: serve|migrate|seed|healthcheck|
  recompute --project <slug>|user add
- tests: api/tests/routes.rs (route coverage vs openapi.yaml), api/tests/api.rs (happy+error per endpoint, Playwright fixture)
- .sqlx/ at workspace root (regenerate: rm -rf .sqlx; mkdir .sqlx; touch api/src/lib.rs api/src/main.rs;
  SQLX_OFFLINE_DIR=$PWD/.sqlx DATABASE_URL=postgres://postgres@127.0.0.1:5433/heisen_build cargo check -p heisen-api)
- api/Dockerfile (+ .dockerignore), web/Dockerfile (+ .dockerignore, CSP script hashes at build), web/nginx.conf,
  docker-compose.yml (web on http://localhost:3000), .env.example, DEPLOY_AWS.md, ci/github-workflow.yml (action-validator OK)

## Not done / caveats
- Docker images never built (no daemon here); Dockerfiles/compose unverified beyond YAML parse.
- Seed: 277 runs / 456 tests / 141,778 results (brief said ~300 / ~450 / ~130k).

## Notes for frontend
- KPI series: flaky/broken series end at today's value; reruns/ci_ms series are daily buckets that sum to `value`.
- Run.tests = tests in the latest attempt; seeded retries re-run only failed suites ("re-run failed jobs").

## CONTRACT ISSUES
(none; implemented as written. 403 problem+json (forbidden) is returned for CSRF-blocked requests, not listed in openapi.)
