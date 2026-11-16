# ADR-001 Lintel architecture — FROZEN (2026-11-16)

Status: accepted. Contract: `openapi.yaml` (37 endpoints incl. 5 OIDC), `schema.sql` (migration 0001), `endpoints.md`.
Gate result: every screen/flow below maps to >= 1 endpoint and every endpoint maps to a screen/flow -> FROZEN.
Scale target ("10x" of the seed): one team, ~500 users, 50 apps, ~80 groups, ~100k records (1M audit rows as
headroom). Single api process + Postgres. No queues, caches, Redis or extra services; everything below fits that.

## 1. Boundaries
- `api/` Axum + Tokio + sqlx. Handlers = auth, validation, SQL, JSON. They never decide access.
- `api/crates/policy` (pure Rust, no I/O, no async, no sqlx): types `RuleSet`, `Rule`, `Condition`, `Action`,
  `Subject`, `AppRef`, `Context`, `Snapshot`; fns `validate`, `evaluate -> (Decision, Trace)`, `impact`, `diff -> Vec<Change>`.
  It is the ONLY place evaluation lives. Callers: simulate, impact, users/{id}/access, /oidc/authorize. Same function
  for simulated and real sign-ins, so a trace in the audit log is exactly what the simulator would show.
- `web/` Svelte 5 + TS. Renders server results; never evaluates rules (no TS port of the engine). Rule edits -> debounced
  150 ms POST simulate + impact with the unsaved rules in the body; stale responses dropped by client request id.
- docker compose: `db` (postgres:16) + `api` (serves `/api/v1`, `/oidc` and the built SPA, same origin).

## 2. State ownership
Server owns everything persistent: directory, apps, zones, policies, versions, the (shared) draft, sessions, OIDC
codes, keys, audit. Client holds only: unsaved draft edits between keystroke and autosave (PUT draft, optimistic
`revision`, 409 draft-conflict -> reload), last simulate/impact responses, theme in localStorage. No draft in localStorage.
Publish = new immutable `policy_versions` row (trigger forbids UPDATE/DELETE) + draft row deleted, one transaction
with `SELECT ... FOR UPDATE` on the policy; `based_on_version` mismatch -> 409 version-conflict (spec toast copy).
Revert = publish an old version's rules as a NEW version (`source_version`), or load vN into the draft (spec flow).

## 3. Auth (console + hosted sign-in)
- Users table: `is_admin`, `password_hash` argon2id (m=19456 KiB, t=2, p=1, PHC string), verified in `spawn_blocking`;
  unknown email verifies against a dummy hash (equal timing, no enumeration; one 401 message).
- Sessions server-side: cookie `lintel_session` = 32 random bytes base64url; DB stores SHA-256 only. HttpOnly,
  SameSite=Lax, Secure (env `LINTEL_COOKIE_SECURE`, default on; localhost is a secure context), Path=/.
  Sliding expiry: idle 12 h (`expires_at` bumped when `last_seen_at` > 5 min old), absolute cap 7 d. Suspend,
  demote or password change deletes the user's sessions. Admin check reads `users.is_admin` per request.
- CSRF: unsafe methods on /api/v1 require `Origin` == origin of `LINTEL_PUBLIC_URL` (missing -> 403 csrf) and
  `Content-Type: application/json`. SameSite=Lax is the second layer. /oidc/token is exempt (client auth, no cookie).
- Login rate limit, in-process (single replica): per IP 20 attempts/min, per email 5 failures/15 min -> 429 + Retry-After.
- Console sign-in is not policy-gated (anti-lockout: a bad publish must never lock admins out). Hosted OIDC sign-in
  reuses SPA routes `/signin?return_to=` and `/signin/mfa?interaction=` with the same login endpoint.

## 4. Rule grammar (fixed; `validate` rejects anything else with 422 + `errors["rules.i.conditions.j"]`)
- Rule = {id (stable uuid, used for diffs), name, enabled, conditions[0..6] ANDed (each field once), action}.
  Conditions: `group any_of [ids]` | `app any_of [ids]` | `zone in|not_in [ids]` | `country in|not_in [ISO2]` |
  `platform in [windows|macos|linux|ios|android|other]` | `risk gte low|medium|high` (low < medium < high).
- Action: `allow` | `deny` | `mfa {factor any|totp|webauthn, frequency every_signin | hours N (1..720)}`.
- Evaluation: pre-checks user active (else deny `user_suspended`), app assigned via any of user's groups (else deny
  `not_assigned`); then rules in order, disabled skipped, conditions short-circuit at first fail, FIRST MATCH WINS;
  no match -> mandatory default rule (always last, stored as `default_action`, not removable). MFA match with no
  enrolled matching factor -> deny `factor_not_enrolled`. Zone of a request = longest-prefix CIDR match, else the default zone.
- Max 50 rules per policy. Diff (`changes[]`: added/removed/moved/edited/enabled/disabled/default_changed) by rule id.

## 5. Impact cost at 10x (the math)
- Pairs: 500 users x 50 apps = 25k (user, app) pairs; x 2 sources (draft, published) = 50k `evaluate` calls per request.
- One call: <= 10 rules x <= 6 conditions, group/app/zone ids interned to u32 and checked against a 128-bit set or
  small sorted vec: ~10 ns/condition -> <= 0.6 us/call worst case -> 50k x 0.6 us = 30 ms on one core (typ. ~10 ms,
  first match usually early). Even a further 10x (5k users) is ~300 ms worst case: degraded, not broken.
- Snapshot load per request (no cache): users 500 + memberships ~1.5k + app_groups ~400 + apps 50 rows, 4 indexed
  queries, ~3-5 ms. Run `impact` in `spawn_blocking` behind a `Semaphore(2)` (2 CPUs) so it cannot starve I/O.
- Response: 80 groups x 50 apps = 4k cells x ~110 B = ~440 KB raw, ~40 KB with tower-http gzip. Per-user cells only
  for `expand_group_ids` (<= 10). Counters dedupe people across groups. Verdict: fine; no precompute, no cache.

## 6. OIDC
- Issuer `PUBLIC_URL/oidc`; discovery at `/oidc/.well-known/openid-configuration`. Code flow only, PKCE S256 required,
  exact redirect_uri match, codes single use (status flip in one UPDATE ... WHERE status='code_issued') and 60 s TTL.
- `/authorize` evaluates the app's PUBLISHED policy with real context: IP from socket (X-Forwarded-For only from
  `LINTEL_TRUSTED_PROXIES`), country from `LINTEL_COUNTRY_HEADER` else profile country, platform from User-Agent,
  risk from `LINTEL_RISK_HEADER` else `low`. Every decision -> `audit_events` row with trace JSONB.
  MFA: `every_signin` always prompts; `hours N` passes if `sessions.mfa_verified_at` is within N h with a fitting factor.
- Tokens: ID token + access token are EdDSA JWTs, 10 min, no refresh tokens. Claims: iss, sub (user uuid), aud,
  exp, iat, auth_time, nonce, email, name, amr (`pwd` / `pwd`,`mfa`). Client secrets: 256-bit random, SHA-256 stored.
- Keys: exactly one active Ed25519 key, generated at first boot if none (partial unique index makes concurrent boots
  safe), private key sealed with XChaCha20-Poly1305 under HKDF(`LINTEL_SECRET_KEY`, required env). JWKS lists active +
  retired < 24 h. Rotation = future CLI; out of v1 API.

## 7. Conventions
UUID v7 ids generated in Rust; timestamptz everywhere; keyset cursors = base64url(JSON {sort key, id}); bounded lists
(groups, apps, policies, zones) unpaginated. Errors RFC 9457 with `type urn:lintel:problem:<code>` and `errors` map;
/oidc/token + /oidc/userinfo use RFC 6749/6750 shapes. Audit `admin` events are written (publish, suspend, app
created...) but v1 API exposes sign-in events only (no screen shows admin events).

## 8. Top 3 risks at 10x
1. Impact latency/payload with several admins editing (each keystroke = simulate + impact). Mitigation: debounce +
   request ids, Semaphore(2), gzip, rule cap 50, expand cap 10, `computed_ms` in responses + tracing to watch it.
2. Audit growth: ~5 sign-ins/user/day x 500 = 0.9M rows/yr x ~2 KB trace = ~2 GB/yr. Indexes keep reads O(page);
   retention needs a deliberate path (monthly partitions + DETACH, bypassing the row trigger) — follow-up ADR.
3. Single-process assumptions: login rate limit and impact semaphore are in-memory, so run exactly one api replica
   (sessions are in Postgres, restarts are safe). Shared draft means two editors get 409s, not merges — acceptable now.

## 9. Flow -> endpoint map (gate)
| Screen / flow | Endpoints |
|---|---|
| Sign-in (console) | POST auth/login, GET auth/me (boot), POST auth/logout (sidebar Sign out) |
| Hosted sign-in + MFA approve | GET /oidc/authorize -> SPA /signin (POST auth/login + return_to) -> /signin/mfa (POST auth/mfa) |
| Overview | GET overview; GET audit-events?outcome=deny (Recent denials + "Why?" trace inline) |
| People table / filters | GET users (q, group_id, status); GET groups (filter options) |
| User drawer | GET users/{id}; PATCH users/{id} (profile, admin, factors, suspend/activate/undo); GET users/{id}/access; POST policies/{id}/simulate (Apps "Why?"); GET audit-events?user_id (Activity); POST groups/{id}/members + DELETE groups/{id}/members/{userId} (Groups tab) |
| Create person | POST users |
| Groups list/detail | GET groups, POST groups, GET groups/{id}, PATCH groups/{id} (rename, app_ids for Assign app) |
| Group members | GET/POST groups/{id}/members, DELETE groups/{id}/members/{userId}; GET users?q (Add members combobox) |
| Apps grid/edit | GET apps, POST apps (secret once), PATCH apps/{id}; GET policies (policy select), GET groups (multi-select) |
| Policies list | GET policies, POST policies |
| Policy Studio | GET policies/{id}; PUT + DELETE policies/{id}/draft; POST simulate; POST impact; GET network-zones; GET users?q, GET apps (simulator pickers, condition chips) |
| Publish / History / Revert | POST policies/{id}/versions; GET policies/{id}/versions; GET policies/{id}/versions/{v} |
| Command palette | GET users?q, GET apps, GET groups, GET policies |
| Relying-party apps (OIDC) | GET /oidc/.well-known/openid-configuration, GET /oidc/jwks, GET /oidc/authorize, POST /oidc/token, GET /oidc/userinfo |
Unmapped endpoints: none. Screens without endpoints: none.

## 10. Lint and mock results
`redocly lint`: valid, 1 warning — `operation-2xx-response` on GET /oidc/authorize. Kept on purpose: authorize is
a browser redirect endpoint and only ever answers 302 (or 400); a fake 200 would be wrong. Prism mock smoke-tested.

## 11. Open questions (non-blocking; defaults chosen)
1. Spec's Create-person form has no password. API accepts optional `password` (POST/PATCH users). Design: add an
   "Initial password" field? Default: field shown, optional.
2. Impact is evaluated in ONE context (default zone, user's country, windows, low). Design: show "Evaluated as …" and
   optionally reuse the Simulator's zone/platform/risk (request already supports `context`).
3. Heatmap needs a style for `not_assigned` members (they count as deny but never change). Default: neutral hatch.
4. Console admins have no MFA and bypass policies (anti-lockout). OK for v1?
