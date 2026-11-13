# ADR-draft — Tranche architecture (drafting phase)

Status: **Draft.** Freezes after UX flows land; `openapi.yaml` comes at that point.
Owner: ARCH. Inputs: `handoff/00-brief.md`, `handoff/ux/jtbd-ia.md` §2.5 (screen → data needs, read 2026-11-12).
Companion: `handoff/arch/domain-math.md` (normative math) and `handoff/arch/reference/tranche_math_ref.py` (exact-rational test oracle that produced every golden number).

Scale assumptions. **Baseline:** one team, about 50 concurrent users, tens of thousands of ledger rows across a few companies. **10x:** 500 users, about 100k–300k rows, still one Postgres. 10x does not justify a queue, cache tier or second service. The design below adds one only where a named flow needs it, and none currently does.

---

## D1. Service boundaries: one binary, a pure engine crate

```
api/ (cargo workspace)
├── crates/engine        # pure: no I/O, no tokio, no sqlx. deps: num-rational/num-bigint, rust_decimal, chrono, serde
│   ├── ledger.rs         # Tx types + replay/validate + project(as_of) -> CapTable
│   ├── vesting.rs
│   ├── round.rs          # priced round + pool shuffle + SAFE conversion
│   ├── waterfall.rs      # payouts + breakpoints
│   ├── explain.rs        # Trace / Step builders
│   └── num.rs            # Rational <-> Decimal string, rounding modes
└── crates/server        # the single binary `tranche`
    ├── auth/            # users, sessions, login throttle, extractor `CurrentUser`
    ├── companies/
    ├── stakeholders/
    ├── share_classes/   # incl. option pools (pools are a class kind)
    ├── ledger/          # transactions: append, void, list (cursor), CSV import/export
    ├── captable/        # thin: load ledger -> engine::ledger::project
    ├── modeling/        # scenarios CRUD; calls engine::round / engine::waterfall
    ├── explain/         # GET /explain/{explainId}: recompute and return the trace
    ├── http/            # router, problem+json, pagination, ETag, request-id, static files
    └── db/              # sqlx pool, embedded migrations (sqlx::migrate!)
```

Rules:
- Dependencies point one way: `http handlers → module service fns → (db repo | engine)`. Modules never import each other's repos. Cross-module reads go through a module's pub service fn. Example: `modeling` asks `captable::project_for(company, as_of)`.
- **The engine is the only place math happens.** Handlers do no arithmetic on shares or money. The engine never touches the DB or the clock, because `as_of` is always an argument. That makes it deterministic and testable from fixtures, and it can be compiled to WASM later (see R1).
- **One binary also serves the built web app** (tower-http `ServeDir` + SPA fallback) under the same origin as `/api/v1`. That gives same-origin cookies, no CORS and one container. In dev, Vite proxies `/api` to `:8080`.
- docker compose has two services, `db` (postgres:16) and `app` (a multi-stage build: node builds `web/dist`, rust builds `tranche`, and the runtime image is debian-slim). Migrations run at startup.

Rejected:
- A separate engine microservice. It adds network hops to a 50 ms slider budget for no isolation benefit.
- Redis. Sessions and throttling fit in Postgres and in-process at this scale.
- A job queue. No flow is long-running: CSV import of a few thousand rows is a synchronous dry-run plus commit.

## D2. Auth: a users table with argon2id and server-side sessions in an HttpOnly cookie

**Decision**
- Table `users(id uuid v7, email citext unique, display_name, password_hash text, role enum('admin','member'), created_at, disabled_at)`.
- Passwords are hashed with **argon2id** (OWASP params: m=19 MiB, t=2, p=1) through the `argon2` crate. Hashing and verification run in `spawn_blocking`. Minimum length is 12. There are no composition rules.
- **The first admin is seeded from env** at boot, using `TRANCHE_ADMIN_EMAIL` and `TRANCHE_ADMIN_PASSWORD`, and only when `users` is empty. The password env var is never re-read after that. Admins add members in Settings, which takes one table and two endpoints.
- Table `sessions(id_hash bytea pk, user_id, created_at, last_seen_at, expires_at, user_agent, ip)`. The token is 32 random bytes from `OsRng`, base64url-encoded. The DB stores **SHA-256(token)**, so a DB leak does not leak live sessions.
- Cookie: `tranche_session=<token>; HttpOnly; SameSite=Lax; Path=/; Secure` (`Secure` whenever `TRANCHE_PUBLIC_URL` is https).
- Expiry is a 7-day sliding idle window with a 30-day absolute cap. `last_seen_at` is written at most once every 5 minutes, so there is no write on every request.
- Logout deletes the row. A password change deletes all of that user's other sessions.
- **CSRF:** SameSite=Lax, plus every mutating request must carry `Content-Type: application/json` (and multipart for CSV) and an `Origin` that matches `TRANCHE_PUBLIC_URL`. Anything else gets 403 problem `csrf_rejected`.
- **Login throttle:** an in-process token bucket keyed by (ip, email), allowing 5 attempts per minute and burst 5, then 429 with `Retry-After`. Login failures return a generic "Email or password is incorrect."
- Endpoints: `POST /api/v1/auth/login`, `POST /api/v1/auth/logout`, `GET /api/v1/auth/me`. On any 401, the UI redirects to `/login?next=` (UX §2.3).

**Why not the alternatives?**
- *One env password with no users table.* The ledger needs `created_by` and `voided_by` attribution, which counsel and auditors ask for (UX J7). It also gives no per-person revocation.
- *A bearer token in localStorage.* XSS can exfiltrate it, and every fetch has to carry it. A cookie is invisible to JS.
- *JWT.* Its benefit is statelessness, which we don't need with one DB. Its cost is revocation, which we do need.
- Personal access tokens for scripts are a natural follow-up: `api_tokens` with hashed values and the same `CurrentUser` extractor. They are out of scope for the slice.

**10x:** each session check is one indexed PK lookup. Argon2 costs about 30 ms of CPU per login, which is fine. If more than one `app` replica ever runs, the throttle moves to a Postgres table. That is noted, not built.

## D3. State ownership: the ledger is the truth, and the cap table is computed on read

**Tables (sketch):**
- `companies(id, name, currency char(3), incorporation_date, ledger_version bigint, ...)`
- `stakeholders(id, company_id, name, kind enum(founder, employee, investor, advisor, entity, other), email?, ...)`
- `share_classes(id, company_id, name, kind enum(common, preferred, option_pool), seniority int, original_issue_price numeric, liq_multiple numeric, participation enum(none, full, capped), participation_cap_multiple numeric?, conversion_ratio numeric default 1, authorized bigint?)`. Lower seniority number means more senior.
- `transactions(id uuid v7, company_id, seq bigint, effective_date date, type enum, payload jsonb, status enum(active, voided), replaces_tx_id?, void_reason?, voided_at?, voided_by?, created_at, created_by)`
  - The index is `(company_id, status, effective_date, seq)`.
  - `type` is one of `issue_shares`, `grant_options`, `exercise`, `transfer`, `cancel`, `issue_safe`, `convert`, `authorize_pool`. The last one is proposed: the pool size must be dated so the as-of view is correct. UX has no flow for it yet.
  - `payload` is validated into a Rust enum before insert, with each type's fields typed. JSONB keeps the table single and the replay simple.
- `scenarios(id, company_id, kind enum(round, exit), name, inputs jsonb, base_as_of date, base_ledger_version bigint, result jsonb, engine_version text, updated_at, updated_by)`

**Append-only semantics.** Transaction rows are never updated except to set `status = 'voided'` and the void metadata. They are never deleted (UX: "never delete, always Void"). An "edit" in the drawer is one atomic request: it voids the old transaction and inserts a replacement with `replaces_tx_id`. Ordering is `(effective_date, seq)`, where `seq` is a per-company monotonic counter, so same-day transactions replay in entry order.

**Write path (every append, void or edit):**
```
BEGIN;
SELECT ledger_version FROM companies WHERE id=$1 FOR UPDATE;   -- serialises writes per company
-- If-Match: "<ledger_version>" must equal it, else 412 problem `ledger_conflict`
load all active txs for company; apply the change in memory;
engine::ledger::validate(full replay)   -- see invariants below
INSERT/UPDATE; UPDATE companies SET ledger_version = ledger_version + 1;
COMMIT;
```
Replay invariants, checked at every point in time and not just at the end:
- no holding goes negative per (stakeholder, class);
- pool available ≥ 0;
- exercise ≤ vested − exercised as of the exercise date;
- cancel ≤ outstanding;
- a SAFE converts at most once;
- issued ≤ authorized when `authorized` is set;
- voiding a transaction that later transactions depend on is rejected, and the problem lists the dependent transaction ids.

Backdated entries are where invariant breaks hide, so a full replay is the only honest check. At tens of thousands of rows it costs about 1–5 ms.

**Projection: computed on read, not materialized.** `GET /companies/{id}/cap-table?asOf=YYYY-MM-DD` loads the active transactions with `effective_date ≤ asOf` and folds them through `engine::ledger::project`. The response carries `ETag: "<company_id>:<ledger_version>:<asOf>"` and honors `If-None-Match` with a 304.

Why compute on read:
1. **Backdating is normal.** Paperwork for a March grant gets entered in June. A materialized snapshot table (per date or per transaction) has to invalidate and rebuild every later snapshot on each backdated write or void. That is a second source of truth with its own bugs.
2. **The fold is cheap at our size.** A company has hundreds to a few thousand transactions. Fetch plus fold is single-digit milliseconds, and the as-of scrubber gets any date for free.
3. **One code path.** Validation, as-of and scenarios all use the same `project`.

If a profile ever shows a problem, the escape hatch is an in-process LRU of `(company_id, ledger_version) → Arc<Vec<Tx>>`. It is invalidated by the version bump and cannot go stale. It is not built now.

**Scrubber:** the cap-table response includes `txDates[]` (UX asks for this). The scrubber snaps to those dates, requests are debounced to 150 ms, and the client memoizes by ETag, so scrubbing back and forth costs nothing.

**Scenarios:**
- A scenario stores its inputs plus the base `(as_of, ledger_version)`.
- On save, the server recomputes and stores `result` and `engine_version`.
- On read, if `company.ledger_version != base_ledger_version`, the response sets `stale: true` and the UI offers "Rebase on current ledger". Saved results are therefore reproducible, which matters for counsel.

## D4. Number representation

| Quantity | Rust | Postgres | JSON |
|---|---|---|---|
| Share counts (issued, granted, as-converted, pool) | `i64` | `bigint` | JSON integer, validated to 0 ≤ n ≤ 2^53−1 (JS-safe) |
| Money (investment, pre-money, exit value, payouts) | `rust_decimal::Decimal` | `numeric(20,2)` | string `"8000000.00"`, ≤ 2 dp on input |
| Prices (OIP, strike, PPS, conversion price) | `Decimal` | `numeric(24,10)` | string, ≤ 10 dp on input; computed PPS emitted at 4 dp |
| Ratios (discount, pool %, multiples, ownership %) | `Decimal` | `numeric(12,10)` | string fraction, e.g. `"0.2"`, not `"20"` and not `"20%"` |
| Dates | `chrono::NaiveDate` | `date` | `"YYYY-MM-DD"`. Effective dates have no time zone. |
| Timestamps | `OffsetDateTime` UTC | `timestamptz` | RFC 3339 |

- Decimal strings match `^-?\d+(\.\d+)?$`, with no exponent and no thousands separators. Out-of-range or over-scale input gets 422 with a JSON-pointer error.
- **Inside the engine, all arithmetic is exact rational** (`num_rational::BigRational`). Decimal and integer inputs convert to rationals exactly, and results round once at the output under the explicit rules in domain-math §0.
  - Why not compute in `Decimal`? The round solver divides by things like `1 − ΣSAFE%`. That yields repeating decimals, and `floor()` on a 28-digit approximation flips integer share counts at exact boundaries. A concrete case: C₀ = 3,450,000 with a $250,000 SAFE at a $4,000,000 cap. Then K = 3,680,000 and the exact share count is 230,000. A 28-digit decimal evaluation of `250,000 / (4,000,000 / K)` gives 229,999.9999…, which floors to 229,999. A random search of 200k SAFE configurations found this in about 0.5% of cases (domain-math Ex 3 note).
  - Exact rationals make Rust and TS bit-identical. That is the main defense for risk R1.
- The TS mirror (`web/src/lib/engine/`) uses an in-house ~120-line `Rational` over `bigint`, plus a decimal-string parser and formatter. A small hand-written type keeps the semantics in our control instead of in a library's.
- Payout rounding: per-holder cents are allocated by largest remainder, so payouts always sum exactly to the exit value (domain-math §5.6).

## D5. Modeling engine, client mirror and explain traces

**Pure functions** (Rust signatures, mirrored 1:1 in TS for the last three):
```rust
fn project(txs: &[Tx], classes: &[ShareClass], as_of: NaiveDate) -> CapTable;
fn model_round(base: &CapTable, inp: &RoundInputs) -> Result<RoundResult, EngineError>;
fn waterfall(base: &WaterfallBase, exit_value: Money) -> Result<WaterfallResult, EngineError>;
fn breakpoints(base: &WaterfallBase) -> Result<Vec<Breakpoint>, EngineError>;
```
- Every `*Result` contains `trace: Trace`. Each user-visible number carries an `explainKey` that points at a `Step`.
- `WaterfallBase` is either the current cap table as of a date, or a round scenario's post-money table. That is the UX "base" selector.

**Client mirror for live sliders.**
- The round modeler and the waterfall run in TS on every slider input inside `requestAnimationFrame`, which keeps the 50 ms budget comfortably.
- The cap table itself is never recomputed client-side, because it comes from the server for a given as-of. Only the scenario math is mirrored.
- On save, or when the slider settles after 300 ms, the client POSTs inputs to `/scenarios/{id}/compute` (or saves them). The server result replaces the preview.
- If any output differs from the preview, the client logs a `engine_mismatch` console error with both values. Tests also assert this never happens on the fixtures.
- **Server is the source of truth**: only server results are persisted or exported.

**Breakpoint chart: one call, exact.**
- Every holder's payout is piecewise-linear in exit value. `breakpoints()` therefore returns each kink with its exit value, the full payout vector at that point and a label (for example "Series A converts").
- The chart draws straight segments between breakpoints, extended to a user-chosen max. That needs no sampling, no N requests and no aliasing that hides a kink.
- Its cost is O(kinks × holders), roughly 50 × 200 rational evaluations.

**Shared fixtures.**
- `api/crates/engine/fixtures/*.json` holds input/output pairs that start from the worked examples in domain-math and are generated by the oracle.
- `cargo test` and `vitest` both load the same files. The web tests read `../api/crates/engine/fixtures` through a Vite alias.
- CI fails if either side drifts. Fixtures compare exact decimal strings, with no tolerance.

**Explain trace shape** (matches UX §2.5 "Explain"):
```json
{
  "explainId": "round:7f3c…:pps",
  "title": "Price per share",
  "result": { "value": "2.0000", "unit": "price" },
  "steps": [
    { "id": "fd_pre", "label": "Pre-money fully-diluted shares",
      "formula": "outstanding + options outstanding + unallocated pool + pool top-up + SAFE conversion shares",
      "inputs": [ { "name": "outstanding", "value": "7000000", "sourceRef": { "kind": "captable", "asOf": "2026-11-01" } },
                  { "name": "pool top-up", "value": "1000000", "stepRef": "pool_topup" } ],
      "value": "11000000" },
    { "id": "pps", "label": "Price per share", "formula": "pre-money ÷ pre-money FD shares",
      "inputs": [ { "name": "pre-money", "value": "22000000.00" }, { "name": "pre-money FD shares", "value": "11000000", "stepRef": "fd_pre" } ],
      "value": "2.0000" }
  ],
  "sources": [ { "kind": "scenario", "id": "7f3c…", "label": "Series A — lead $6M" } ]
}
```
- Steps form a DAG through `stepRef`, which lets the panel drill down.
- Every value is a string, in the same formats as D4.
- The engine emits the steps as it computes. They are not reconstructed afterwards, so the explanation cannot disagree with the number.
- **Deep links** (UX `#explain=<explainId>`): an `explainId` is a deterministic, recomputable key. Examples are `captable:{cid}:{asOf}:{ledgerVersion}:holder:{sid}:fdPct` and `scenario:{scid}:{outputKey}`. `GET /api/v1/explain/{explainId}` recomputes and returns the trace, so nothing is stored. A stale `ledgerVersion` returns the trace with `"stale": true`.

## D6. Error shape: RFC 9457 problem+json (the successor to RFC 7807, same wire format)

Every non-2xx response is `Content-Type: application/problem+json`:
```json
{
  "type": "https://tranche.dev/problems/validation",
  "title": "Request has invalid fields",
  "status": 422,
  "detail": "2 fields are invalid.",
  "instance": "/api/v1/companies/0193…/transactions",
  "code": "validation_failed",
  "requestId": "01JC…",
  "errors": [
    { "pointer": "/quantity", "code": "exceeds_vested", "message": "Only 12,000 options are vested and unexercised on 2025-03-01." },
    { "pointer": "/effectiveDate", "code": "before_grant", "message": "Exercise date is before the grant date (2024-03-01)." }
  ]
}
```
- `code` is the stable machine key that the UI switches on. `title` and `detail` are human-readable.
- `errors[].pointer` is an RFC 6901 pointer into the request body, which the UX drawer uses for inline field errors.
- `requestId` is also sent in the `X-Request-Id` header and in logs (UX global error card).
- Initial code set:

| Status | Codes |
|---|---|
| 400 | `bad_request`, `cursor_invalid` |
| 401 | `unauthenticated` |
| 403 | `forbidden`, `csrf_rejected` |
| 404 | `not_found` |
| 409 | `ledger_invariant` (replay failure: `errors[]` names the offending transaction ids and dates), `void_has_dependents` |
| 412 | `ledger_conflict` (If-Match mismatch) |
| 422 | `validation_failed`, `engine_infeasible` (for example pool target ≥ 100%, or Σ SAFE ownership ≥ 100%) |
| 429 | `rate_limited` |
| 500 | `internal` |

- A 500 never leaks internals. `detail` is generic, and the full error is logged with `requestId`.
- In Rust this is one `ApiError` enum with `impl IntoResponse`. `EngineError` and `sqlx::Error` map into it in a single place.

## D7. Pagination: keyset cursor

- **Decision:** opaque cursor, keyset-based. `GET …/transactions?limit=50&cursor=…` returns `{ "items": [...], "nextCursor": "…" | null, "total": 1234 }`.
- `limit` defaults to 50 and is capped at 200.
- The cursor is base64url of `{"k":[effectiveDate, seq], "f": hash(filters, sort)}`. A cursor reused with different filters gets 400 `cursor_invalid`.
- Sorts are an allowlist (ledger: `effectiveDate desc` (default) or `asc`; stakeholders: `name`), and each sort has a matching index.
- **Why not offset?** The ledger is the main paginated list, and backdated inserts land in the middle of it. With offset pages, rows shift between page loads, so users see duplicates or miss rows. Keyset is stable under that and costs O(limit) at any depth.
- `total` is included because one `count(*)` over at most tens of thousands of indexed rows is cheap and the UI shows "1,234 transactions". Revisit this at 10x only if a profile says so.
- Small bounded lists (share classes, scenarios, stakeholders in drawer selects) use the same envelope with a large `limit`. That gives one client helper.

## D8. API conventions (pre-freeze)

- Prefix `/api/v1`. JSON keys are camelCase (matching UX). IDs are UUIDv7.
- Company-scoped resources are nested: `/api/v1/companies/{cid}/…`.
- Mutations on the ledger require `If-Match: "<ledgerVersion>"`. Every ledger and cap-table response returns `ETag`.
- CSV import is `POST …/imports?dryRun=true` (multipart) followed by `POST …/imports/{id}/commit` with an `Idempotency-Key` header. A commit is a single DB transaction with one replay validation for the whole batch.
- Every computed response includes `computedAt`, `engineVersion` and `basis: { asOf, ledgerVersion }`.

## D9. Top 3 risks at 10x and their mitigations

**R1. Engine divergence between Rust and the TS mirror.**
- What breaks: at 500 users, many more scenarios get modeled and screenshotted from the live preview. A preview that differs by one share or one cent from the saved result destroys trust in "show-your-work math", which is headline point 1.
- Mitigations:
  - (a) Exact rational arithmetic on both sides with identical, specified output rounding (D4, domain-math §0).
  - (b) Shared JSON fixtures, gated in CI on both test runners, including property tests that run randomized cap tables through both the closed-form solver and the iterative reference definition.
  - (c) Server-authoritative results that replace the preview, with a logged mismatch signal.
  - (d) Escape hatch: the engine crate is I/O-free, so it can compile to `wasm32` and replace the TS mirror. That was rejected for the slice because of toolchain weight in the Vite/docker build and team TS fluency, but nothing blocks it.

**R2. Ledger write correctness under concurrency and backdating.**
- What breaks: more users means two people entering transactions for the same company at once, often backdated. Naive per-row checks then let a grant overdraw the pool, or let a void orphan a later exercise.
- Mitigations:
  - Per-company serialization with `SELECT … FOR UPDATE` on the company row. The lock is held for milliseconds, and writes are human data entry, so contention stays negligible even at 10x.
  - Full-replay validation inside the transaction.
  - `If-Match` on `ledger_version`, so a stale drawer gets 412 and a "Ledger changed, reload" prompt instead of silently overwriting.
  - Postgres constraints as a backstop: `seq` unique per company, and CHECK quantity > 0.

**R3. Read amplification from computed-on-read projections and charts.**
- What breaks: 500 users on overview, scrubber and waterfall pages, each request doing a full ledger fetch and fold, with naive charts sampling 200 exit values per render.
- Mitigations:
  - The ledger index `(company_id, status, effective_date, seq)`.
  - ETag/304 keyed by `ledger_version`, so unchanged data costs a PK lookup.
  - Scrubber requests snapped to transaction dates and debounced.
  - Analytic breakpoints: one request per chart, exact kinks.
  - Live slider math runs client-side, so the server is not on the drag path.
  - An sqlx pool of 20 connections.
  - Budget: projection p95 < 30 ms at 10k transactions per company, measured by a `cargo bench` on a synthetic 10k-transaction ledger in CI.
  - Only if that budget fails: the in-process `(company_id, ledger_version)` LRU (D3). It is still no extra service.

Not risks at 10x (checked): session lookups (PK), Postgres size (well under 1 GB), argon2 CPU on login, CSV import size (bounded at 10k rows per file, so it stays synchronous).

## Open questions for UX and the lead (before freeze)

1. **`authorize_pool` transaction type** (dated pool increases). Is a flow needed in the ledger drawer, or should the round-modeler "apply scenario" step create it?
2. **Roles.** I propose only `admin` and `member` for the slice. Does UX need a read-only viewer?
3. **Applying a saved round scenario to the ledger** (generating `convert` + `issue_shares` + `authorize_pool` transactions). Is it in scope for the slice? The engine output already contains everything needed.
4. **Exit with outstanding SAFEs**: the default assumption is in domain-math §5.5. Counsel persona may want an override per scenario.
