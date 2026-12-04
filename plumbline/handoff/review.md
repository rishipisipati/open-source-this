# Review

## Fixed (mechanical)
None needed. Scans for unwrap/expect/panic/println/dbg/TODO (api/src), console.log/any/@ts-ignore/as unknown as (web/src), hardcoded hex/rgb colors, string-built SQL, and the security checklist (Origin check api/src/http/mod.rs:224, fail-closed limiters api/src/security.rs:80-120, socket-IP default mod.rs:197, sliding cookie re-issue mod.rs:284, password policy in hash_password security.rs:21, HttpOnly/SameSite mod.rs:192, nginx headers web/nginx.conf:20-26, UNNEST bulk inserts) came back clean. Engine formulas (p, corrected r_pb, KR-20, SEM, 27% groups, pop SD) match their documented definitions and hand-computed tests.

## Open findings
### High
- RESOLVED by lead: both now run `npx -y @stoplight/prism-cli@5.14.2` (pinned, no new devDependency); e2e 22/22 green.
- (original) web/playwright.config.ts:23 and web/package.json:13: `npx prism` does not resolve (package is @stoplight/prism-cli, not a devDependency), so `npm run test:e2e` and `npm run mock` fail on a clean checkout. Fix = add @stoplight/prism-cli as pinned devDependency (new dependency, so not applied; the edit was also blocked in this session). e2e NOT re-run by reviewer.
### Medium
- api/src/store.rs:205-215: finalize_expired opens one transaction per expired attempt (up to 1000) and is invoked lazily from the results read path (api/src/http/results.rs:122); a post-exam rush makes the first results GET slow (N+1 style). Batch it or move to a background task.
- api/tests/api.rs:129-647: only 5 integration tests (one per area) cover ~31 endpoints; per-endpoint error paths (403/404/409/422) are asserted only partially. Add per-endpoint error-path tests.
- api/src/http/mod.rs:224-236: Origin check rejects unsafe requests with no Origin header (strict, good) but there is no test for non-browser clients/health; confirm intended for access-code candidate endpoints behind proxies that strip Origin.
### Low
- api/src/security.rs:60-100: rate limiter is in-process; resets on restart and is per-replica (breaks the 10x/multi-replica story unless sticky or moved to Postgres/Redis).
- api/src/engine/analysis.rs:243-262: distractor r_pb uses rest = total - key-hit for non-key options; acceptable but undocumented in the explain trace caveat.
- web/src/screens/items/Items.svelte:152-159, sittings/Sittings.svelte:227-230: fixed px column widths (layout, not colors); no spacing token equivalent, left as is.

## Lead integration fixes
- web/src/lib/ui.svelte.ts: pushOverlay() read+wrote `ui.overlays` inside Drawer/Modal $effect → effect_update_depth_exceeded on every overlay open (tests still passed). Wrapped in untrack(); e2e logs clean.
