# Cairn code review

## 1. Mechanical fixes made
None needed. Verified the predecessor's two edits: api/src/bootstrap.rs compiles and passes clippy -D warnings; the openapi.yaml example reasons containing " #" (lines 471, 533, 611) are quoted and the file parses as YAML.

Rubric sweeps came back clean: no unwrap/expect outside tests, no dbg!/debug logs (the one println! in api/src/main.rs:16 emits the spec on purpose), no string-built SQL (all sqlx macros), no TODO or dead-code allows, no `any` / ts-ignore / console.* in web/, no hardcoded colors outside tokens.css. Security checklist verified in code: CSRF Origin/Referer check on all unsafe /api methods (auth.rs check_origin), limiter fails closed on poisoned lock or key flood and uses the socket IP unless CAIRN_TRUSTED_PROXY_HOPS is set, sliding session re-issues the cookie, hash_password enforces 12..256 chars on every set path (seed and dummy_hash too), student-facing SessionState omits key/b/theta/SE unless `include=trace` is requested, nginx.conf has CSP/nosniff/Referrer-Policy/frame-ancestors, DEPLOY_AWS.md section 9 has the CloudFront response-headers policy, bulk inserts use UNNEST (items generate, responses seed, templates).

## 2. Substantive findings

### High
None.

### Medium
- **Whole item pool reloaded on every live answer.** api/src/routes/sessions.rs:149-176 and 264-266: `load_pool` runs 2-3 queries and scans all active items in the grade band for each submitted response. At ~1M responses/year the bank-sized scan repeats per click. Fix: cache the pool in memory (TTL or invalidate on `generate`) and keep only the `seen`/`used` sets per request, or persist the ranked candidate list on the session.
- **Login limiter is in-process.** api/src/auth.rs:238-300: counts reset on restart and are per replica, so N replicas give N times the budget. Fix: move counters to Postgres (UNLOGGED table) or Redis before running more than one API task. Also note the failure-recording path is check-then-act without locking, so concurrent guesses can slightly exceed 10.
- **Open-session unique index plus per-answer row lock** (migrations/0001_init.sql:197, sessions.rs:520) is correct, but `answered()` (sessions.rs:207) re-reads and re-scores every prior response on each answer. Fine at 20-40 items; flag if max_items grows.

### Low
- CSP allows `style-src 'unsafe-inline'` (web/nginx.conf:16). Accept for Svelte transitions, or move to nonces/hashes later.
- `include=trace` on submit (sessions.rs:507) returns b, theta, SE to whoever holds the teacher cookie while a child sits at the screen. Matches contract (#12) and is opt-in, but a shoulder-surf risk; consider gating it to the trace panel being open (already how the web calls it) and documenting it.
- Behind CloudFront+ALB the correct value is CAIRN_TRUSTED_PROXY_HOPS=2 (DEPLOY_AWS.md:188) but the docker-compose nginx path needs 1 (nginx.conf:30); a wrong value silently collapses the per-IP limiter onto the proxy IP. Consider failing startup when hops=0 and CAIRN_COOKIE_SECURE is true and X-Forwarded-For is present.
- Psychometrics read as correct: EAP is 61-node quadrature with log-sum-exp stabilization and a hand-computed test (engine/cat.rs:74); percentile is mid-rank clamped to 1..99 (engine/norms.rs:8). No domain-correctness issue found in the parts reviewed; OLS trend and decision rule (engine/rule.rs) were only skimmed via their tests.

## 3. Check results
api: cargo clippy --all-targets -D warnings clean; cargo test 28 unit + 40 integration + 2 contract passed. web: npm run check (0 errors/warnings), npm run lint, npm run build clean; playwright e2e 30/30 passed. No SQL changed, so no sqlx prepare was needed.
