# arch status: FROZEN (20 endpoints)
- DONE: openapi.yaml (OpenAPI 3.1, 20 operations, 1671 lines): redocly lint valid, 3 warnings justified in ADR section 9
- DONE: Prism smoke (evaluate 200 + 422, GET /api/graphs/12 200, PATCH 409 StaleRevision w/ current_revision,
  public 200, thumbnail image/svg+xml); Prism stopped
- DONE: schema.sql (graphs, graph_versions) applied cleanly after 0001_auth.sql on scratch Postgres 16 + sample inserts
- DONE: endpoints.md (FROZEN marker, 20 rows), ADR.md (118 lines, FLOW->ENDPOINT gate passed: all 6 screens, all 20 endpoints)
- Last green check: 2026-12-04 redocly lint + prism smoke + psql apply
- Open questions (for lead, not blocking): see report; defaults chosen are written in ADR
- Next: none for ARCH; Backend copies schema.sql -> api/migrations/0002_graphs.sql; Frontend runs `npm run gen:api`
