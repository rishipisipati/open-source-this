# Contract changes after freeze (2026-12-03)

Rule: the contract (openapi.yaml, schema.sql, endpoints.md) is frozen. To change it, append an entry below and get lead approval before any lane relies on it.

| # | Date | Requested by | Change (endpoint / schema / field) | Reason | Lead decision |
|---|------|--------------|------------------------------------|--------|---------------|

## 2026-12-03 — lead decisions on ARCH open questions (no contract shape change)
1. License is MIT (info.license fixed in openapi.yaml).
2. Frontend adds an "Edit sitting" action on sitting detail (uses existing PATCH /api/sittings/{id}); design gap only.
3. Approved items are content-locked (409 item-locked); reviewers send back to review first. Approved as designed.
4. Results `sitting_id` filter: frontend may expose it as an optional sitting select on Results.
5. Bank stats refresh: backend also refreshes pooled item stats at the end of simulate and on attempt submit (cheap per-form recompute is fine at this size), so Items reflects real submissions without opening Results.
