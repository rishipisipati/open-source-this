# Review (fresh reviewer)

Checks (after fixes): `cargo clippy --all-targets -D warnings` clean; `cargo test` 77 tests pass (47 engine, 6 unit,
21 endpoint, 3 contract); `SQLX_OFFLINE=true cargo build` ok (no query changed, .sqlx untouched); redocly lint valid (1 warning:
/api/health has no 4xx, pre-existing); web `gen:api`, `check`, `lint`, `build` clean; `test:e2e` 39 passed.

## Fixed
- openapi.yaml: added `403 Forbidden` ref to deleteMatch, rotateGsiToken, putThresholds, setSimulatorSpeed, startSimulator,
  stopSimulator (changes.md item 1); regenerated web/src/lib/api/schema.d.ts (no diff in types the app uses).
- contract drift: api/server/src/contract.rs lists 403 on those six; tests/contract.rs no longer strips 403 (contract is exact).
- tests: new `csrf_guard_covers_mutating_routes` (foreign Origin -> 403 problem+json on all six, nothing mutated).
- cleanup: engine/src/networth.rs (let-then-return and a comment that described no code); server/src/ingest.rs:~262 (match with two
  identical arms).
- Security checklist verified, no gaps found: parameterized SQL only (no string-built SQL, no QueryBuilder), UNNEST bulk writes,
  CSRF guard (Origin + JSON content type) on all private mutating routes, login throttle fails closed and uses the socket IP unless
  FOGLINE_TRUSTED_PROXY_HOPS, sliding session re-issues cookie, password min 10 on set_password/CLI/env paths, /api/gsi token
  compared via SHA-256 + ct_eq with 512 KiB limit, default bind 127.0.0.1, nginx headers + unbuffered SSE, CloudFront
  response-headers policy in DEPLOY_AWS.md, no unwrap/expect (clippy deny), no console/TODO/any/hardcoded colors in web.

## Substantive findings (not fixed)

### High
- none.

### Medium
- api/server/src/ingest.rs:401,427: `self.current.take()` runs before `write_finalization`; if that write fails the match stays
  `live` in the DB with no in-memory state until the next restart (`resume`), and live view shows nothing. Re-insert `current` on
  error or let the sweeper pick up orphaned live rows.
- api/server/src/lib.rs:56: `/api/auth/login` sets a cookie but is outside `csrf_guard` (login CSRF: a foreign site can sign the
  victim into the attacker's account). Fix needs a 403 on login in openapi.yaml (contract change beyond changes.md).
- api/server/src/auth.rs:65 `dummy_hash`: `unwrap_or_default()` yields an empty hash if hashing ever fails, making unknown-email
  logins fast (timing oracle for existing emails). Fail startup instead.

### Low
- docker-compose.yml:36,45: api published on 127.0.0.1:7340 while TRUSTED_PROXY_HOPS=1; a local client talking to :7340 can spoof
  X-Forwarded-For and bypass the login throttle. Drop the host port mapping (GSI can go via web :3000 -> /api/gsi) or accept it.
- api/server/src/auth.rs:25,30 + main.rs:93: demo user `demo@fogline.local / fogline-demo` is a published credential when
  FOGLINE_SEED=1; fine on loopback, dangerous if bound wider (a warning is logged only for the bind, not the seed).
- api/server/src/auth.rs:78-87: password minimum counts chars, maximum counts bytes (1024); harmless inconsistency.
- api/server/src/auth.rs:266 login limiter is per process and in memory (resets on restart; no global cap). Acceptable for
  single-user local use.
- web/nginx.conf:15 and DEPLOY_AWS.md CSP use `style-src 'unsafe-inline'`; tighten if Svelte/Tailwind output allows.
- Domain spot-check vs moments.md: all seven rules, bridging, thresholds ranges, farm-stall baseline, death gold, bench >= 3 match.
  Only addition: `no_tp` skips when `inventory_known` is false (engine/src/moments.rs:~393), not in moments.md; document it.
- Net worth (engine/src/networth.rs): slots+backpack, stash, TP counted, neutral excluded; charges ignored by design.
- Match lifecycle (ingest.rs): start/reopen (live or timeout-incomplete)/supersede/discard (<120 s, not post-game)/post-game result
  match spec; late packets for a completed key are ignored.
