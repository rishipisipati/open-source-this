# Tranche: review (fresh eyes)

## Summary

The codebase is in good shape. No non-test Rust uses `unwrap`/`expect`, and `println!` appears only in CLI paths. There are no `dbg!` calls and no TODOs. All SQL uses compile-checked `sqlx::query!` macros with bound parameters, so there is no string-built SQL. The integration suite covers all 40 contract operations with a happy path and an error path. The contract test (utoipa vs the frozen `openapi.yaml`) passes. On the web side there are no `any`, `@ts-ignore` or `console.log` calls, no hard-coded colours, and every route has loading, empty and error states.

Six mechanical issues were fixed (below), and all required checks pass after the fixes.

The most important substantive finding is a financial-correctness risk. An exit waterfall based on a saved scenario combines that scenario's saved round result with the *current* ledger projected at the scenario's base date. If the round, or a SAFE conversion, is later recorded in the ledger with a date on or before that base date, those shares are counted twice. The UI does not warn about this on the Exit page.

## Mechanical fixes applied

| File:line | What |
|---|---|
| `api/crates/server/src/http.rs:46` (+ `use tracing::Instrument` at :13) | **Request-id span was never active.** `let _ = span.enter();` drops the guard at once, so no log line inside a request carried `request_id`/method/path. It is now `CTX.scope(..).instrument(span).await`. |
| `api/crates/server/src/db.rs:324` (new `Ledger::load_all`), `api/crates/server/src/companies.rs:57-89` | **N+1 on `GET /companies`.** `all_companies` ran 1 + 4N queries: the id list, then a company re-fetch plus 3 ledger queries for each company. It now uses 4 queries in total (companies, then classes, stakeholders and transactions with `company_id = ANY($1)`, grouped in memory). `company_dto` is split into a loader and `ledger_company_dto` so the single-company paths are unchanged. `.sqlx/` was regenerated: 4 query files added, 1 removed (the old `SELECT id FROM companies`), and all other files are byte-identical. |
| `web/src/lib/ledger/ClassDrawer.svelte:96,113` | Removed `as unknown as Schemas['ShareClassUpdate']`. `terms` is now typed as `Schemas['ShareClassTerms']` and narrowed with a single direct `as`. The cast cannot be removed entirely: see substantive finding #9 (a contract issue). |
| 17 `.svelte` files (App, Button, ExplainPanel, Palette, Slider, TopBar, CompanySwitcher, SideNav, WaterfallChart, TimelineScrubber, OwnershipBar, ShareClasses, CapTable, Compare, Login, Companies, Ledger) | Replaced about 40 hard-coded font sizes with type-scale tokens: `text-[10/10.5/11/11.5px]` → `text-2xs`, `text-[12.5px]` → `text-xs`, `text-[13/13.5px]` → `text-sm`, `text-[15px]` → `text-md`. `caps-label !text-[10px]` → `caps-label`, because the utility is already `--text-2xs`. Explicit `leading-*` classes still override the token line-height. |
| `web/nginx.conf` (`/assets/` and `= /index.html` locations) | **Security headers were dropped.** In nginx, an `add_header` inside a `location` discards all server-level `add_header`s. Because `location /` falls back to `= /index.html`, every SPA page was served without `X-Frame-Options DENY`, `nosniff` and `Referrer-Policy` (so it was clickjackable). The three headers are now repeated in both locations. |

Not changed on purpose:
- A few display-specific sizes have no matching token and are left as they are: the wordmark `text-[19px]` (Logo.svelte:13), the hero figure `text-[34px]` (ExplainPanel.svelte:162), the KPI `text-[22px]` (LedgerImport.svelte:364), and `text-[9.5px]` chart tick micro-labels whose positions are computed in px (Slider.svelte:172, TimelineScrubber.svelte:122).
- Page `max-w-[1440px|1360px|1280px|1100px|880px]` literals have no container token. Adding tokens would be a design-system change.

## Substantive findings (not fixed), ranked

1. **High: a stale scenario double-counts shares in the exit waterfall.** `exit_base` projects the *current* ledger at `scenario.base_as_of`, then adds the saved round result's investor and SAFE shares on top. If the round (`issue_shares`) or a SAFE `convert` is recorded afterwards with a date on or before the base date, those shares appear both in the holdings and in the synthetic new class. `/exit?scenario=` shows no stale warning, and the RoundEditor banner wrongly says the results "use the saved base". — `api/crates/server/src/modeling.rs:669-700, 722-735, 776`
2. **Medium: CSV formula injection.** Stakeholder names, notes and certificate ids are written to the server ledger CSV and the client CSV exports (cap table, compare, import errors) without neutralising a leading `= + - @`. Any member can plant a formula that runs when an admin opens the file in Excel or Sheets. Fixing this changes the canonical round-trip format. — `api/crates/server/src/ledger.rs:469`, `web/src/lib/api/client.ts:140`
3. **Medium (auth): the login throttle can be bypassed on AWS.** `client_ip` trusts the first `X-Forwarded-For` hop. Behind CloudFront that hop is supplied by the client, so the per-(ip, username) bucket can be rotated at will. The deploy doc acknowledges this (it suggests WAF), but it is the default. The compose/nginx path is safe because XFF is overwritten. — `api/crates/server/src/http.rs:115`; `DEPLOY_AWS.md` §10 notes
4. **Medium (10x scaling): `GET /companies` replays every company's full ledger on each call.** It does a full fetch and fold of all transactions to compute `fdShares`, `currencyLocked` and `lastTxDate`, with no ETag or 304. At the ADR's 10x target (100k–300k rows) this is the most expensive read in the app, and it runs on every app load or company switch. ADR R3's mitigations (ETag on `data_version`, LRU) don't cover it. — `api/crates/server/src/companies.rs:57-89`
5. **Medium (session): sliding sessions don't slide.** The server extends `expires_at` up to 30 days on activity, but the cookie is set once with `Max-Age` of 7 days and is never refreshed. Active users are signed out 7 days after login, and the 30-day server-side cap is dead logic. — `api/crates/server/src/auth.rs:144-155, 257-261`
6. **Low-Medium (scaling): import commit inserts row by row.** It issues one `INSERT` per draft, plus an `UPDATE` per voided row (up to 10k rows, so 10–20k round trips), while it holds the per-company `FOR UPDATE` lock. Every other ledger write for that company blocks for the duration. A bulk `UNNEST` insert would fix it. — `api/crates/server/src/imports.rs:673-690`
7. **Low (scaling story): the ADR R3 performance gate doesn't exist.** The ADR promises a CI `cargo bench` budget (projection p95 < 30 ms at 10k tx/company), but there are no benches in `api/`. The 10x claim is unverified. — `handoff/arch/ADR.md` D7 R3; `api/crates/engine` (no `benches/`)
8. **Low (auth): the login throttle fails open.** If its mutex is poisoned, `take` returns `Ok(())` and the throttle is disabled for the life of the process. — `api/crates/server/src/auth.rs:81`
9. **Low (contract): `ShareClassUpdate` is `allOf: [ShareClassTerms, {type: object, minProperties: 1}]`.** openapi-typescript turns this into `ShareClassTerms & Record<string, never>`, a type no object literal can satisfy, so every client needs a cast. — `handoff/arch/openapi.yaml:2203`
10. **Low (auth): the password minimum isn't enforced everywhere.** The 8-character minimum applies only to passwords read from stdin. `TRANCHE_PASSWORD` for `user add`/`set-password`, and every `hash-password` path, accept any non-empty password. — `api/crates/server/src/auth.rs:292-306`, `api/crates/server/src/main.rs:100-109`
11. **Low (deploy): the AWS-hosted SPA has no security headers.** Served from S3/CloudFront, it gets none of `X-Frame-Options`, `nosniff` or `Referrer-Policy` (the nginx fix above applies to compose only). A CloudFront response-headers policy is needed. — `DEPLOY_AWS.md` §10 (DefaultCacheBehavior)
12. **Low (scaling, documented): the throttle is in-process.** With N ECS tasks, the effective login limit is N×. The deploy doc accepts this for 2 tasks; it does not hold if the service autoscales. — `api/crates/server/src/auth.rs:69-95`, `DEPLOY_AWS.md` §9

Checked and found fine:
- CSRF: Origin plus content type on every mutating method.
- Session cookie: HttpOnly, SameSite=Lax, Secure on https.
- Constant-time-ish login using a dummy hash.
- Every company-scoped query filters on `company_id`.
- Same-origin `next` redirect: the router uses `pathname` only.
- Append-only trigger.
- `If-Match`/412 on ledger and scenario writes.
- Waterfall closed form: monotone, no divide-by-zero between kinks, seniority stacking below L.
- The migration is identical to `handoff/arch/schema.sql`.
- The demo argon2 hash appears only in `.env.example`. Compose defaults it to empty, and AWS uses Secrets Manager, so it is never a production default.

## Checks run and results

API (`api/`):
- `SQLX_OFFLINE=true cargo clippy --all-targets -- -D warnings`: **pass**, before and after the fixes.
- `SQLX_OFFLINE=true cargo build`: **pass**.
- `.sqlx/` was regenerated against the dev cluster (`/home/claude/pgdata/dev`, Postgres 16 on :5433), following README-dev.md.
- `DATABASE_URL=postgres://postgres@localhost:5433/tranche cargo test`: **pass**.
  - server unit: 4/4
  - integration `tests/api.rs`: 43/43
  - contract: 3/3
  - engine goldens and property tests: 19/19
- Postgres was stopped afterwards.

Web (`web/`):
- `npm run check` (svelte-check, fail on warnings): **pass**, 473 files, 0 errors, 0 warnings.
- `npm run lint`: **pass**.
- `npm test` (vitest): **pass**, 43/43.
- `npm run build`: **pass**. The only output is Vite's chunk-size advisory.

Not run: Playwright e2e and screenshot suites. They need a browser and the mock or real API, and weren't required. The font-size token swap shifts a few labels by 0.5–1 px, so screenshots in `web/screenshots-dev/` may differ slightly.

## Resolution (lead, 2026-11-15)

All 12 substantive findings were fixed under change note C-003 (`handoff/arch/changes.md`). Verified with: `cargo test` 79/79 (engine 19, server unit 9, integration 48, contract 3), clippy `-D warnings` clean, `SQLX_OFFLINE=true` build; web `check`, `lint`, 48 unit tests and 43 e2e/axe tests; plus a lead integration run against the real API and Postgres.

| # | Finding | Resolution |
|---|---|---|
| 1 | Stale scenario waterfall double-count | Server and browser re-run the round from the scenario's saved inputs at `baseAsOf`, and never add saved outputs. `basis.scenarioStale` is flagged, the Exit page shows a warning banner, and the round-editor copy is fixed. Integration: a backdated issue makes `scenarioStale` true and the banner shows. Recording the same round twice is still possible by design, but it is now warned about. |
| 2 | CSV formula injection | Text cells starting with `= + - @ \t \r` get a `'` prefix on every export (server and browser). Import strips the prefix, and a round-trip test covers it. |
| 3 | X-Forwarded-For trust | `TRANCHE_TRUSTED_PROXY_HOPS` (0 = socket peer; compose = 1; AWS = 2). |
| 4 | `GET /companies` cost | Weak ETag with 304; N+1 queries had already been removed. |
| 5 | Session cookie not sliding | Cookie is re-issued on extension, capped at 30 days. |
| 6 | Row-by-row import | Chunked `UNNEST` bulk inserts in the same transaction and lock. |
| 7 | No perf budget | `tests/perf.rs` (ignored by default): 10k-transaction projection, release p95 13.1 ms against the 30 ms budget. |
| 8 | Throttle fails open | Fails closed and recovers the poisoned lock. |
| 9 | `ShareClassUpdate` type | Explicit object in the contract; the client cast is removed. |
| 10 | Password minimum | 8 characters enforced on every path. |
| 11 | No security headers on S3/CloudFront | CloudFront response-headers policy (XFO, nosniff, Referrer-Policy, HSTS, CSP) in DEPLOY_AWS.md. |
| 12 | Per-process throttle | Documented, with an AWS WAF rate-based rule on `/api/auth/login`. |
