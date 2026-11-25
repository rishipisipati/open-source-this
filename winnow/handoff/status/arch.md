# ARCH status
- done: openapi.yaml (39 ops, lint valid, 2 warnings inherited/benign), endpoints.md, schema.sql (0002, 25 tables, 74 indexes),
  ADR.md (boundaries, PG vs Tantivy, coding filters, single writer, jobs, numerics, perf budget, risks).
- freeze gate PASSED (2026-11-25):
  - `npx @redocly/cli lint openapi.yaml` → valid (warnings: unused Production1 example anchor, base server url).
  - Prism mock (port 4019) served 200/201/202 for search, queue next, documents, thread, near-dups, diff, why, codes PUT,
    batches, privilege, productions preview, validations, demo; mock stopped.
  - schema.sql applies cleanly on fresh winnow_scratch after api/migrations/0001_auth.sql.
- Notes for BACKEND: copy schema.sql to api/migrations/0002_domain.sql; documents.id is BY DEFAULT identity (pre-allocate ids).
- Notes for FRONTEND: see ADR §8 "Contract deviations from design/spec.md".
- not started / stubbed: nothing.
