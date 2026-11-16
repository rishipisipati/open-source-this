# Arch status — FROZEN 2026-11-16
Done: openapi.yaml (37 endpoints incl. 5 OIDC, 2492 lines), endpoints.md (58 lines), schema.sql (13 tables), ADR.md (116 lines, FROZEN gate passed).
In progress: none. Not started: none.
Last green check: redocly lint valid, 1 justified warning (operation-2xx-response on /oidc/authorize, 302-only);
prism mock: GET /api/v1/policies 200, POST /api/v1/policies/{id}/impact 200, no cookie -> 401; prism killed.
schema.sql applied cleanly on a temp PostgreSQL 16; policy_versions immutability trigger verified.
Next step (others): api lane implements from openapi.yaml + schema.sql + ADR §4 grammar; web lane reads endpoints.md.
Open questions (ADR §11): initial password field; impact evaluation context in UI; not_assigned cell style; console admins bypass policy/MFA.
Notes: openapi.yaml is near the 2500-line cap; 401/403 are documented globally (info.description) and listed per-op only where no other 4xx applies.
