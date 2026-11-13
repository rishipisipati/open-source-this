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
