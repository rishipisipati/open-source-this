# Review (fresh eyes)

## Mechanical fixes made
1. api/src/ticker.rs fail_stale_runs: status_counts was queried per failed row (N+1); now once per run.
2. web/src/app.css + lib/automation/Runs.svelte: hardcoded hex in output pane replaced by --term-* tokens.
3. web/src/lib/components/Button.svelte: btn-danger `#fff` -> var(--fg-on-accent).

## Substantive (not fixed)
### Medium
- api/src/ingest.rs:437 run_result events call status_counts per changed result (N+1 on busy check-ins; 2,400 devices x runs).
- api/src/ticker.rs:79 / advance_rollouts: per-rollout transaction loop; fine at demo scale, revisit for 10x.
- api/src/auth.rs:241 DB account lock (locked_until) returns 429 only for real users before the dummy hash runs: timing/enumeration differs from unknown emails (in-memory limiter covers unknown ones only after 5 tries).
- api/src/app.rs:56 Origin check requires exact string match to MUSTER_PUBLIC_ORIGIN; mismatched trailing slash/port behind a proxy = all writes 403 (deploy doc risk).
### Low
- api/src/auth.rs:187 login limiter is per-process memory; multiple API replicas multiply the limits (DB lock covers per-email only).
- api/src/auth.rs:245 failed-login threshold (5, 60 s) is hard-coded in SQL, duplicating EMAIL_RULE.
- Docker images never built (backend.md); first compose up unverified.
- web/src/lib/stores/live.svelte.ts:177 console.error in listener catch (intentional; no logger).

## Verified OK
Parameterized SQL (sqlx macros), agent/session tokens sha256-hashed, cookie re-issue on slide, IP from socket unless hops, min password in hash_password, nginx security headers present, no unwrap/expect/dbg/TODO in src.
