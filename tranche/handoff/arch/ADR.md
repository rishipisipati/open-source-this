# ADR — Tranche architecture (frozen)

Status: **Accepted, frozen 2026-11-12.** Supersedes `ADR-draft.md`.
Owner: ARCH. Contract: `openapi.yaml` (40 operations). Storage: `schema.sql`. Gate: `flow-endpoint-map.md`.
Normative math: `domain-math.md` + `reference/tranche_math_ref.py` (exact-rational oracle for every golden number).
Any change after the freeze goes in `changes.md` (date, what, why, who approved) before code changes.

**Scale.** Baseline is one team: about 50 concurrent users and tens of thousands of ledger rows across a few companies. At 10x that is 500 users and 100k–300k rows, still on one Postgres. 10x does not justify a queue, a cache tier or a second service, and none is added.

**Lead decisions folded in:**
- Exact fractions internally (BigRational in Rust, a bigint `Rational` in TS) with decimal strings at the boundary.
- An `authorize_pool` transaction type.
- Roles are `admin` and `member` only.
- Applying a scenario to the ledger is out of scope.
- The SAFE-at-exit simplification (domain-math §5.5) is accepted.

---

## D1. Service boundaries: one binary, a pure engine crate

```
api/ (cargo workspace)
├── crates/engine      pure: no I/O, no tokio, no sqlx, no clock. num-rational/num-bigint, rust_decimal, chrono, serde
│   ├── ledger.rs      Tx enum + replay/validate + project(as_of) -> CapTable
│   ├── vesting.rs     round.rs     waterfall.rs (payouts + breakpoints)
│   ├── explain.rs     Trace / Step builders, emitted while computing
│   └── num.rs         Rational <-> decimal string, rounding modes (domain-math §0)
└── crates/server      the single binary `tranche` (Axum + Tokio + sqlx)
    ├── auth/          users, sessions, login throttle, `CurrentUser` extractor, `tranche user` CLI
    ├── companies/  stakeholders/  share_classes/
    ├── ledger/        append, validate, void, correction, list (cursor), grants, safes, CSV export, imports
    ├── captable/      thin: load active txs -> engine::ledger::project
    ├── modeling/      scenarios CRUD + waterfall; calls engine::round / engine::waterfall
    ├── explain/       GET /explain?id= : parse id, recompute, return the trace
    ├── http/          router, problem+json, pagination, ETag, request id, CSRF, static files
    └── db/            sqlx pool (20 conns), embedded migrations
```

Rules:
- **Dependencies point one way:** `http → module service → (repo | engine)`. Modules never import each other's repos. Cross-module reads go through a public service function, for example `captable::project_for(company, as_of)`.
- **The engine is the only place math happens.** Handlers never do arithmetic on shares or money. The engine never touches the DB or the clock, because `as_of` is always an argument. It is deterministic, fixture-tested and WASM-compilable later.
- **One binary serves the API at `/api` and the built web app** (tower-http `ServeDir` with SPA fallback) from the same origin. That gives same-origin cookies, no CORS and one container. In dev, Vite proxies `/api` to `:8080`.
- **Paths are unversioned (`/api`).** The client and server ship in one image, so a version prefix would protect nobody. The OpenAPI `info.version` and `changes.md` record any breaking change.
- docker compose runs `db` (postgres:16) and `app` (multi-stage: node builds `web/dist`, rust builds `tranche`, runtime is debian-slim). Migrations run at startup.

Rejected:
- **An engine microservice.** It adds a network hop to a 50 ms slider budget and buys no isolation.
- **Redis.** Sessions and throttling fit in Postgres and in-process at this scale.
- **A job queue.** No flow is long-running. A CSV import is at most 10k rows: a synchronous dry run, then a commit.

## D2. Auth: users table, argon2id, server-side sessions in an HttpOnly cookie

- **Users table.** `users(id, username citext unique, display_name, password_hash, role admin|member, disabled_at)`. Passwords are hashed with argon2id (m=19 MiB, t=2, p=1) inside `spawn_blocking`.
- **First admin.** It is seeded at boot from `TRANCHE_ADMIN_USERNAME` and `TRANCHE_ADMIN_PASSWORD_HASH` (an argon2 PHC string, so no plaintext password sits in env), and only when `users` is empty.
  - If both are unset and the table is empty, `GET /auth/status` returns `setupRequired: true`. The sign-in page then shows the F1 setup notice, and login returns `503 auth_not_configured`.
- **More users** come from the binary's CLI: `tranche user add|disable|set-password|set-role`.
  - No UX flow manages users, so the API has no user endpoints. An endpoint with no flow would block the freeze.
  - `docker compose exec app tranche user add …` is documented in the README.
- **Session token.** 32 random bytes from `OsRng`, base64url-encoded. The DB stores `SHA-256(token)` in `sessions.id_hash`, so a DB leak does not leak live sessions.
- **Cookie.** `tranche_session; HttpOnly; SameSite=Lax; Path=/`, plus `Secure` when `TRANCHE_PUBLIC_URL` is https.
- **Expiry.** A 7-day sliding window with a 30-day absolute cap. `last_seen_at` is written at most every 5 minutes.
  - Logout deletes the row.
  - `set-password` deletes all of that user's sessions.
  - An hourly in-process task purges expired sessions and import uploads.
- **CSRF.** SameSite=Lax, and every mutating request must be `application/json` (multipart only for the import upload) with an `Origin` equal to `TRANCHE_PUBLIC_URL`. Anything else gets `403 csrf_rejected`.
- **Login throttle.** An in-process token bucket per (ip, username): 5 per minute, burst 5, then `429` with `Retry-After`. Failures return a generic `401 invalid_credentials`.
- **Roles.**
  - *Admin only:* delete a company, and load demo data.
  - Everything else is open to members. Ledger writes record `created_by` and `voided_by` for the audit trail (UX J12).
- **Rejected alternatives.**
  - *A single env password with no users table:* no attribution, and no per-person revocation.
  - *A bearer token in localStorage:* XSS can exfiltrate it.
  - *JWT:* revocation is exactly what we need, and statelessness is what we don't.
  - *Personal API tokens:* a natural follow-up, but out of scope.

## D3. State ownership: the ledger is the truth, and everything else is computed on read

| State | Owner | Notes |
|---|---|---|
| Transactions | `transactions` table (append-only) | Typed `payload` jsonb, validated into a Rust enum before insert. Denormalised FK columns are kept for filters and dependents. A DB trigger enforces append-only: no delete, and an update may only flip active → voided. |
| Pool size over time | `authorize_pool` transactions | Dated, so the as-of view is correct. Company create and pool-class create append the first one; the ledger drawer gets an 8th type, "Increase option pool". |
| Class terms | `share_classes` | A term edit bumps `ledger_version`, because waterfalls and scenarios depend on it. |
| Cap table, positions, vesting, SAFE estimates | **computed**: `engine::ledger::project(txs, classes, as_of)` | Never materialised. |
| Scenarios | `scenarios` | Inputs, the base `(as_of, ledger_version)`, and the server-computed `result`. |
| Import uploads | `imports` (bytea, 24 h) | Re-validation needs the file, and there is no object store at this scale. |
| UI state (theme, last company, filters) | client (URL / localStorage) | Never on the server. |

**Write path** (create, correction, void, class create/edit, import commit/undo):
```
BEGIN;
SELECT ledger_version, next_seq FROM companies WHERE id=$1 FOR UPDATE;   -- serialises writes per company
If-Match "<ledger_version>" must match            -> else 412 ledger_conflict (+ newTransactions)
load active txs; apply change in memory; engine::ledger::validate(full replay at every date)
  -> 422 validation_failed (field errors on the submitted row) | 409 ledger_invariant (a later row breaks)
INSERT/UPDATE; UPDATE companies SET ledger_version+1, data_version+1, next_seq+n; COMMIT;
```
- **Replay invariants:**
  - No holding goes negative per (stakeholder, class).
  - Pool available stays ≥ 0.
  - An exercise is ≤ vested − exercised as of its date, and on or before the grant's expiration.
  - A cancel is ≤ outstanding.
  - A SAFE converts at most once.
  - Issued stays ≤ authorized.
  - No transaction is dated before incorporation.
  - Void or correction is rejected while later active rows depend on the target (`409 void_has_dependents` lists them).
- **Why a full replay:** backdating is normal, and a full replay is the only honest check. At a few thousand rows per company it costs about 1–5 ms.
- **Edit = correction.** One request voids the original and inserts the replacement (`replaces_tx_id`) atomically.
- **Undo void** re-posts the original input as a new transaction ("Restored as #N"). Nothing is ever un-voided.

**Two counters on `companies`:**
- `ledger_version` bumps on any transaction or share-class write. It drives `If-Match` on ledger writes and scenario `stale`.
- `data_version` bumps on any company-scoped write, including stakeholder renames. It drives the weak projection ETag (`W/"<dataVersion>:<asOf>"`) and `304`s.

Keeping them separate means a stakeholder rename does not flag every scenario as stale or 412 an open drawer.

**Client engine inputs.** The live round modeler and exit slider run the TS mirror on data the client already has. No dedicated "model base" endpoint is needed:
- `GET /cap-table?asOf`
- `GET /share-classes`
- `GET /grants?status=outstanding&asOf`
- `GET /safes?status=outstanding&asOf`
- For an exit based on a scenario, the saved `Scenario.result` (domain-math §5.4).

The server assembles the same struct from the same projection, and shared fixtures pin both sides (R1).

**Scenarios.**
- **Save** (`PUT` with `If-Match: "<revision>"`) recomputes on the current ledger, then stores `result`, `engine_version` and `base_ledger_version`.
- **Read:** `stale = companies.ledger_version != base_ledger_version`. "Refresh base" means PUT again.
- Saved results are reproducible, which matters to counsel.

## D4. Number representation

| Quantity | Rust | Postgres | JSON |
|---|---|---|---|
| Share counts | `i64` | `bigint` | integer, 0 ≤ n ≤ 2^53−1 |
| Money | `Decimal` in, `BigRational` inside | `numeric(20,2)` | string, ≤ 2 dp (`"8000000.00"`) |
| Prices (OIP, strike, PPS, conversion) | same | `numeric(24,10)` | string; ≤ 6 dp in, exactly 6 dp out |
| Ratios (discount, pool target, multiples, ownership) | same | `numeric(16,10)` | fraction string (`"0.2"`, not `"20"`); 10 dp out |
| Dates / timestamps | `NaiveDate` / UTC | `date` / `timestamptz` | `YYYY-MM-DD` / RFC 3339 |

**All engine arithmetic is exact rational** (domain-math §0).
- Results round once, at output: shares derived from money are floored, the pool top-up is ceiled, prices round half-up at 6 dp, ratios round half-up at 10 dp, and payouts are allocated to the cent by largest remainder.
- Why not `Decimal` throughout? A 28-digit decimal floors 229,999.999… to 229,999 where the exact answer is 230,000 (domain-math Ex 3). A random search found that in about 0.5% of SAFE configurations.
- The TS mirror is an in-house ~120-line bigint `Rational`, so Rust and TS are bit-identical.
- JSON never carries floats for money.

## D5. Engine, client mirror, explain

- **Pure functions:** `project`, `model_round`, `waterfall` and `breakpoints`. The last three are mirrored 1:1 in `web/src/lib/engine/`.
- **Live sliders** recompute in TS inside `requestAnimationFrame`, within the 50 ms budget. When the slider settles (300 ms):
  - an exit calls `GET /waterfall` and its result replaces the preview;
  - a round result is server-authoritative on save.
  - Any mismatch shows the UX tripwire banner and logs `engine_mismatch`.
- **The breakpoint chart** comes from `breakpoints()`: exact kinks, so one call per chart, with no sampling.
- **Explain.**
  - The engine emits `steps` while computing, so an explanation cannot disagree with its number.
  - `GET /companies/{id}/explain?id=` recomputes server-side numbers and deep links from a deterministic id. The grammar is in the OpenAPI.
  - Nothing is stored. A changed ledger returns `stale: true`.
- **Shared fixtures:** `api/crates/engine/fixtures/*.json`, generated by the oracle and loaded by both `cargo test` and `vitest`. Comparison is exact string equality, with no tolerance.

## D6. API conventions

- **Errors** are RFC 9457 problem+json with a stable `code`, plus `errors[]` items that each carry an RFC 6901 `pointer`, a `code` and `params`. The UI renders UX copy from `code` + `params`, and `message` is an English fallback. `requestId` is in both the body and `X-Request-Id`. A 500 never leaks internals.
- **Pagination** is a keyset cursor (`{items, nextCursor, total}`) on transactions `(effective_date, seq)` and stakeholders `(lower(name), id)`.
  - Why not offset? Backdated inserts land mid-list, and offset pages would duplicate or skip rows.
  - The cursor is bound to its filters (`400 cursor_invalid`).
  - The other lists are bounded and return `nextCursor: null`.
- **Concurrency:** `If-Match` on ledger and scenario writes (`412` on a stale tag, `428` if the header is missing), and `ETag` / `If-None-Match` → `304` on projections.
- **Import** is upload (multipart) → validate (dry run, all issues returned) → commit (`If-Match` + `Idempotency-Key`, atomic) → optional undo (void the batch).
- **Exports.**
  - The ledger CSV is server-side, because it is the canonical round-trip format and spans all pages.
  - The cap-table view CSV, the compare CSV and the import "errors CSV" are generated client-side from data already on screen. That gives WYSIWYG output with no extra endpoints.
  - The import template is a static file.

## D7. Top 3 risks at 10x and how they are handled

**R1. Engine divergence between Rust and the TS mirror** (headline 1, "show-your-work math").
- *What breaks:* 10x more modeling sessions and screenshots of live previews. A one-share or one-cent difference from the saved result destroys trust.
- *Handling:*
  - exact rationals on both sides, with identical specified rounding;
  - shared golden fixtures gated in CI on both runners, plus property tests that compare the closed-form and iterative waterfall on random tables;
  - server results replace the preview, with a logged mismatch tripwire;
  - an escape hatch: the engine crate is I/O-free and can compile to WASM to replace the mirror.

**R2. Ledger write correctness under concurrent, backdated entry.**
- *What breaks:* two finance users entering backdated grants at once overdraw the pool, or a void orphans a later exercise.
- *Handling:*
  - a per-company `SELECT … FOR UPDATE` held for milliseconds (writes are human data entry, so contention stays negligible at 10x);
  - full-replay validation inside the DB transaction;
  - `If-Match` on `ledger_version`, so a stale drawer gets a 412 and a reload prompt instead of overwriting;
  - DB backstops: unique `(company_id, seq)`, CHECK constraints, and the append-only trigger.

**R3. Read amplification from computed-on-read projections.**
- *What breaks:* 500 users on overview, scrubber and exit pages, each doing a full fetch-and-fold.
- *Handling:*
  - the `(company_id, status, effective_date, seq)` index;
  - weak ETags on `data_version`, so an unchanged table costs a PK lookup plus a `304`;
  - scrubber requests snapped to transaction dates and debounced (150 ms);
  - live slider math client-side, with one server call when the slider settles;
  - analytic breakpoints (one call per chart);
  - a CI `cargo bench` budget: projection p95 < 30 ms at 10k transactions per company.
  - *Only if that budget fails:* an in-process LRU keyed by `(company_id, ledger_version)`. It cannot go stale, and it adds no new service.

Checked and not risks at 10x: session lookups (a PK lookup), DB size (well under 1 GB), argon2 CPU at login, and import size (bounded at 10 MB / 10k rows, synchronous). `ILIKE` search on `q` stays unindexed until a profile says otherwise.

## D8. Resolved questions (from the draft)

1. `authorize_pool` is approved. It is created by company create, pool-class create, and the ledger drawer's 8th type, "Increase option pool". **UX follow-up:** add it to the F6 type picker (accelerator `8`) and the palette.
2. Roles are `admin` / `member`. There is no read-only viewer.
3. Apply-scenario-to-ledger is out of scope. Users record the `convert`, `issue_shares` and `authorize_pool` rows by hand, guided by the modeler numbers (F6.7 tip).
4. Exit with outstanding SAFEs uses the domain-math §5.5 simplification, echoed in `Waterfall.notes`. There is no per-scenario override.
