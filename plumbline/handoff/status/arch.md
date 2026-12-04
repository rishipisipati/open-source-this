# arch status
DONE (contract frozen 2026-12-03):
- arch/openapi.yaml: 32 ops, 2,499 lines. Redocly lint valid, 1 warning (health has no 4xx; justified in ADR). 146 response/request examples validated against their schemas (jsonschema 2020-12).
- Prism mock smoke: blueprint 200, items w/o cookie 401, evaluate 200, PUT response 200, invalid body 400. Prism stopped.
- arch/endpoints.md: one line per endpoint.
- arch/schema.sql: applied cleanly to a throwaway PG16 cluster; tested publish-snapshot trigger, immutability, published-form-only sittings, session cascade on candidate removal, item_bank_stats view.
- arch/ADR.md (frozen marker, boundaries, auth, state, immutability, timing, numbers, 10x risks, FLOW->ENDPOINT gate: pass).
- arch/changes.md: empty change log.
Last green check: 2026-12-03 redocly lint + PG16 apply.
Open questions: Edit-sitting button (design); license Apache-2.0 (lead); approved items locked for content edits (lead).
Next: none; changes only via arch/changes.md.
