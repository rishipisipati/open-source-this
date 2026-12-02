# Review (fresh reviewer) — 2026-12-01

## Fixed
- None needed. Every mechanical item and the security checklist checked clean (no unwrap/expect outside tests, no println/dbg/console.log/TODO, no `any`/@ts-ignore, no hardcoded colors, parameterized sqlx only, endpoint happy+error tests present for all 30 operations).
- Security checklist verified: Origin CSRF on all unsafe methods (api/src/http/middleware.rs:35), cookie HttpOnly+SameSite=Lax+Secure flag (middleware.rs:48), SHA-256(+pepper) token hash (api/src/app/auth.rs:60), sliding session + cookie re-issue (middleware.rs:100-117), fail-closed limiter keyed on socket IP (http/auth.rs:56, app/auth.rs:78), min password in hash_password (app/auth.rs:22), nginx headers (web/nginx.conf:14-19), CloudFront headers policy (DEPLOY_AWS.md:274), bulk writes in advance (UNNEST batches).

## Open — substantive (ranked)
### High
- none found.
### Medium
- api/src/app/decide.rs:70 — revert (Undo) returns request to pending and restores stock but leaves creator stage at sample_approved/rejected (no stage rollback, no timeline event); CRM stage/funnel diverges from requests after undo. Needs domain decision (openapi.yaml:363 silent).
- api/src/http/auth.rs:50 / app/auth.rs:78 — limiter is in-process memory: resets on restart and is per-instance (fine for one container; breaks if scaled to >1 task). Also per-email bucket lets an attacker lock a known account for 15 min (accepted trade-off, undocumented).
### Low
- api/src/http/requests.rs:217 — bulk-decision opens one tx and ~4 queries per id (up to 200 ids => ~800 round trips); acceptable for partial-success semantics, revisit for 10x.
- api/migrations/0006_views.sql:19 — SQL ratio_bps does 2*num*10000 in bigint; overflows above ~4.6e14 cents (Rust uses i128). Unreachable at demo scale; cast to numeric if GMV can grow.
- api/src/domain/replay.rs:196 — estimated outcome for unshipped rows uses creator average over the whole window incl. rows after the request (look-ahead); documented as estimate, but flips "would sell" are optimistic.
- web/src/lib/format.ts:30 — bps pct shows 1 decimal only when <10% non-integer (0.05% -> "0.1%"); minor display rounding vs backend format_percent.

## Checks
cargo clippy -D warnings clean; cargo test 70 passed (45 unit, 22 api, 2 contract, 1 determinism); npm run check/lint/build clean. e2e not run (no web changes).
