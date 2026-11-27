# Review (fresh reviewer)

Checks (all green): cargo clippy --all-targets -D warnings, cargo test (22 unit + 10 auth + 10 api + 2 coverage),
SQLX_OFFLINE=true cargo build, npm run check (0 errors), npm run lint, npm run build. E2E not run (no web behaviour changed).

## Mechanical fixes made
None needed. Audited: no unwrap/expect outside tests (auth.rs/solve.rs hits are inside #[cfg(test)]); no any/ts-ignore/console/TODO
in web/src; no hardcoded colours (only arbitrary px sizes in Tailwind classes, tokens used for colour); no string-built SQL
(all sqlx query!); bulk UNNEST inserts for hours/stops/seed; trip-scoped queries carry owner_id (store/trips.rs:36,52,108) and
members are deleted by (id, trip_id); template security intact (Origin CSRF, sliding cookie re-issue auth.rs:214-230, 12-char
min, nginx headers + CloudFront policy in DEPLOY_AWS.md); contract_coverage green; Loading/Empty/Error states on all 5 screens;
no scoring/timing/conflict logic in TS (Planner/Discover call /evaluate, /solve, /rank).

## Substantive findings (not fixed)
- Medium  api/src/http/plan.rs:327  ADR risk 1 promises "503 after a 2 s wait" on the solver semaphore; code awaits the permit
  unbounded, so a solve burst queues indefinitely behind the request TimeoutLayer. Needs an error variant / contract decision.
- Low  api/src/http/plan.rs:404  /rank scores the whole catalog in memory per request (accepted in ADR risk 3, fine to ~10k places).
- Low  ADR/store: conflict_count goes stale on place edits (documented, ADR risk 3); card shows last-saved state.
- Low  api/src/http/plan.rs:53  load_ctx fetches the stay with a separate by_ids/hours pair (2 extra queries per evaluate on top
  of the 4 in ADR); not N+1, but could be merged with the stop-place load for the debounced hot path.
- Low  No e2e re-run here; a real-stack smoke (test:smoke) was not exercised by this review.
