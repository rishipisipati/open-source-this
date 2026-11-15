# Contract change notes (post-freeze)

## C-001 (lead, at freeze) — UX confirmations from flow-endpoint-map.md §C — APPROVED
1. F6 type picker gains "Increase option pool" (`authorize_pool`), accelerator `8`.
2. F6 concurrent-edit copy keys off HTTP 412 `ledger_conflict` (not 409). 428 = missing If-Match (client bug).
3. F6.7 conversion override warning arrives as a validation warning with code `conversion_override_deviation`.
No contract change; frontend implements these UX adjustments.

## C-002 (lead, after backend) — clarifications from backend report — APPROVED
1. Price per share rounds half-up to **6 dp** everywhere (domain-math §3.4 B4 "4" is a typo).
2. `tailSlope` is not in the contract; clients derive it from the last two breakpoints.
3. Error pointers: `validateTransaction` returns pointers relative to the draft (e.g. `/quantity`); `correctTransaction` 422 uses full-body pointers (`/transaction/quantity`). Clients should strip a leading `/transaction` before mapping to fields.
4. `ledger_conflict.newTransactions` = most recent N transactions (N = version gap, max 20) — informational only.
5. `commitImport` without Idempotency-Key → 428 `precondition_required`; undo of a non-committed import → 409 `import_not_validated`; repeat undo → 200 with 0 voided.
6. Convert dated before the SAFE's issue date → 422 code `out_of_range` on `/date`.
7. WaterfallNorthwind45m example payout figures are illustrative (strikes not fixed by contract); the real API is authoritative.

## C-003 (lead, after review) — fixes for review findings — APPROVED
1. **Scenario-based waterfall (review #1, High).** The server never adds a scenario's *saved outputs* onto a fresh projection. For `basis=scenario` it re-runs the round engine from the scenario's saved *inputs* against the current ledger projected at the scenario's `baseAsOf`. `Waterfall.basis` gains optional `scenarioStale: boolean` (scenario bases only). The Exit page shows a warning banner when it is true ("This scenario's base changed after it was saved — if the round is already in the ledger it is counted twice. Open the scenario to review.") with a link to the scenario; the round editor's stale banner copy must say results are recomputed on the current ledger, not "use the saved base".
2. **CSV formula injection (#2).** On every CSV export (server `transactions.csv` and browser-generated exports) a text cell whose first character is one of `= + - @ \t \r` is prefixed with `'`. Numeric/date columns are emitted as numbers and never prefixed. On import, a leading `'` followed by one of those characters is stripped from text cells, so export → import round-trips.
3. **`GET /companies` (#4)** returns a weak `ETag` (CompaniesETag) and honours `If-None-Match` → 304.
4. **`ShareClassUpdate` (#9)** is an explicit object (all term fields optional, minProperties 1, additionalProperties false) instead of `allOf`.
No other contract changes. Server-only fixes (#3 proxy trust, #5 cookie refresh, #6 bulk import insert, #7 bench, #8 fail-closed throttle, #10 password policy, #11/#12 deploy docs) need no contract change.
