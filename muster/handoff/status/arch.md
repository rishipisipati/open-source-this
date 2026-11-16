# arch status
- DONE: arch/openapi.yaml (OpenAPI 3.1, 34 endpoints, 2500 lines)
- DONE: arch/endpoints.md (one line per endpoint)
- DONE: arch/schema.sql (18 tables; applied cleanly to a throwaway Postgres 16)
- DONE: arch/ADR.md (boundaries, auth, ownership, representation, 10x risks, FLOW->ENDPOINT, freeze gate passed)
- DONE: arch/changes.md (header only)
- Last green check: 2026-11-15 redocly lint 0 errors / 0 warnings; prism mock smoke (login, fleet, rollout, 422) OK, stopped; schema.sql applied on PG16
- Open items for lead: spec N/M helper copy (use N x sample_interval_seconds); rollout states add paused/cancelled
- Next: nothing; contract frozen. Changes only via changes.md (lead-approved)
