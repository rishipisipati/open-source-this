# backend status (Rust API, api/)
Updated: 2026-12-03 (milestone 4: feature-complete; all checks green)

DONE
- api/: Axum 0.8 + sqlx 0.8 (compile-checked query!), 32/32 operations, Problem errors with stable codes
- engine (pure): analysis (p, corrected r_pb, KR-20, SD, SEM, 27% groups, distractors, flags), evaluate
  (projections + traces + violations), assemble (greedy, reasons), simulate (ChaCha8), scoring; 25 lib unit tests
- Security: Origin CSRF (PLUMBLINE_PUBLIC_ORIGIN + PLUMBLINE_ALLOWED_ORIGINS), sliding staff sessions (cookie
  re-issued), argon2id, login 5/60s per email+IP and code 10/60s per IP (fail closed, XFF only if TRUSTED_PROXY_HOPS>0),
  pw min 12 everywhere, cookies HttpOnly/Lax|Strict/Secure-configurable, keys never on /api/delivery
- Delivery timing server-side (deadline=start+ceil(dur*pct/100); saves rejected after deadline+5s; lazy+60s sweeper)
- Bank stats refresh after simulate (sync) and after submit/timeout (background), per changes.md #5
- Seed (SEED_DEMO=true, idempotent): 240 items (60 templates x4), 10 enemy pairs, Forms A/B published (400 sim each,
  planted flags), Form C draft (37 items, enemy+not_approved), Dec sitting open now..+14d, 12 candidates,
  codes PLX-DEMO-0001 / PLX-DEMO-0002 (1.5x). Admin admin@plumbline.dev / PLUMBLINE_ADMIN_PASSWORD
- tests/contract.rs (paths/methods/codes/schema names/required/properties/request bodies) + tests/api.rs (5 scenario
  tests, every endpoint happy+error path, fresh DB each via #[sqlx::test])
- api/.sqlx offline data; api/Dockerfile (distroless nonroot), web/Dockerfile, web/nginx.conf (CSP w/ sha256 of the
  inline theme script in web/index.html), docker-compose.yml, .env.example, DEPLOY_AWS.md, api/README.md
NOT DONE / NOTES
- Docker images never built here (no daemon). Rust image pinned rust:1.91-slim-bookworm (deps MSRV 1.88).
- Interpretation: duplicate form name -> 422 validation (field name), not a new 409 code.
- If web/index.html inline script changes, update CSP hash in web/nginx.conf and DEPLOY_AWS.md.
Dev env: PG16 on 127.0.0.1:5433 (plumbline/plumbline superuser); compile DB plumbline_dev (schema via psql);
  start: su postgres -s /bin/bash -c "/usr/lib/postgresql/16/bin/pg_ctl -D /var/lib/postgresql/plumbline -o '-p 5433 -k /tmp' -l /tmp/pg-plumbline.log start"
  export DATABASE_URL=postgres://plumbline:plumbline@127.0.0.1:5433/plumbline_dev
Last green: see bottom line.
Last green (2026-12-03): cargo build OK; cargo test: 25 unit + 3 contract + 5 integration passed; cargo clippy --all-targets -D warnings clean; SQLX_OFFLINE=true cargo check --all-targets OK. API + Postgres stopped.
