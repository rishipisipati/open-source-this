# Review (fresh reviewer)

Mechanical fixes made: none needed. Backend security checklist, TS/Svelte hygiene (no any/ts-ignore/debug logs/TODOs/raw hex outside tokens.css), SQL (all sqlx macros, bulk UNNEST inserts), endpoint tests (all 37 paths covered), nginx + CloudFront headers all verified present.

## Substantive findings (not fixed)

### High
- none

### Medium
- api/src/routes/auth.rs:138 `approve_mfa` marks the session MFA-verified with no proof of possession (simulated factor). Fine for a demo, but any signed-in user satisfies any MFA rule and `amr: mfa` is asserted in tokens (oidc.rs:456); must be replaced before real use or clearly labelled.
- api/src/routes/oidc.rs:408 code redemption burns the code before verifying redirect_uri/PKCE (safe), but there is no revocation of already-issued tokens on replay and access/ID tokens (600 s) are not revocable; userinfo only re-checks user status (oidc.rs:520).
- api/src/auth.rs:238 limiter email keys are attacker-controlled; filling the table to MAX_KEYS (100k) makes login fail closed for everyone until sweep (DoS lever). Per-IP cap on new email keys would fix it.
- api/src/auth.rs:12 / state: rate limiter and OIDC state are in-process; a second api replica silently halves the limits (ADR single-replica assumption; 10x story needs shared store).

### Low
- api/src/routes/users.rs:462 `user_access` evaluates with a fixed Windows/Low/default-zone context (response echoes it); UX spec check: confirm design shows that caveat.
- api/src/routes/oidc.rs:158 `redirect()` silently drops Location if the target has non-ASCII bytes (returns bare 302); pct-encoding covers params but registered redirect_uris are not validated as ASCII at app create.
- api/src/seed.rs:17 known demo passwords (lintel-demo-user, default admin pw in config.rs) when LINTEL_SEED=true; ensure never enabled in the AWS task definition.
- api/src/routes/oidc.rs:263 `scope` is persisted as given (unknown scopes echoed in token response); consider filtering to supported scopes.
- web/nginx.conf:30 HSTS commented out (CloudFront policy sets it; fine); CSP allows style-src 'unsafe-inline' (Svelte dynamic styles).
- web: arbitrary-px widths (w-[360px] etc.) in Tailwind classes are layout values, not tokens; acceptable but not on a spacing scale.

## Checks after review (no code changed)
- clippy --workspace --all-targets -D warnings: pass
- cargo test --workspace (PG 5433): 5+26+3+7+31 pass. Note: doctest step fails if DATABASE_URL points at an empty DB (macros hit live DB); use SQLX_OFFLINE=true with --doc.
- web: npm run lint 0 errors; npm run build ok; playwright 12/12 pass.
