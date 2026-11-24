# Review (2026-11-23)

## Mechanical fixes made
- api/src/main.rs: graceful shutdown now also handles SIGTERM (docker stop / ECS), not only Ctrl-C.
- Everything else on the rubric checked and already clean: no unwrap/expect/dbg/TODO outside tests; no any/ts-ignore/eslint-disable/console.*;
  no hardcoded colors in svelte/ts (only px font sizes/sizes); parameterized sqlx macros only; Origin check on all unsafe methods;
  login limiter fails closed and uses the socket IP unless ULLAGE_TRUSTED_PROXY_HOPS; sliding session re-issues cookie; password policy on
  hash_new_password, config and seed; nginx security headers + CloudFront response-headers policy present; CSP hash matches web/index.html;
  bulk UNNEST inserts in seed/sim/loads; every endpoint has happy+error integration tests; contract test passes.

## Domain spot-checks (verified by hand, all correct)
- cents = round_half_up(micros x gal / 10_000): 2.3417 $/gal x 3600 = 8430.12 $ (money.rs:25).
- freight_micros = round(road_m x rate/1000); landed = rack+freight+tax; total = sum of rounded components (geo.rs:27, money.rs:30).
- Runout curve: r gal/h drains r/60-gal units per minute, deliveries added at ceil-minute and capped (projection.rs:56-92); window opens at level <= capacity - target_drop.

## Substantive findings
- Medium: evaluate runout is None (so severity Green) when a drop arrives beyond the 24 h projection horizon, e.g. late-window start or multi-drop trip near now+24h; project() clamps runout_at to the horizon. api/src/domain/projection.rs:164-170 and evaluate.rs:~151 (use extend_until to arrival and keep runout unbounded for evaluate).
- Medium: sales rates are indexed by UTC hour (t.hour()), not site-local time; fine for the demo region but wrong for real multi-timezone use. api/src/domain/projection.rs:76.
- Low: login limiter is per process memory (N tasks => N x limit) and counts successful logins too. api/src/http/auth.rs:100-140.
- Low: small N+1s bounded by drops (<=8) / products (few): per-drop site+tank lookup api/src/store/loads.rs:448; per-product candidates api/src/store/loads.rs:1168. Batch with ANY($1) if drops grow.
- Low: inline theme script forces a CSP hash that must be recomputed in nginx.conf and DEPLOY_AWS.md on any edit; moving it to a file removes the coupling. web/index.html, web/nginx.conf:14.
- Low: Docker images and compose never built here (no daemon); first run untested.

## Checks (all green)
api: clippy -D warnings clean; cargo test 36 unit + 20 integration + 3 contract pass (before SIGTERM edit; clippy re-run after).
web: svelte-check 0/0, eslint clean, build OK, e2e 28/28.
