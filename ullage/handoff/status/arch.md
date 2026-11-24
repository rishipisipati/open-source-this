# arch status
- DONE: openapi.yaml (24 ops, 2208 lines), endpoints.md, schema.sql, ADR.md (freeze gate PASSED)
- IN PROGRESS: none
- NOT STARTED: none
- Last green check 2026-11-23: redocly lint valid (1 warning: localhost server url, intentional for local compose);
  prism mock smoke OK (board, evaluate, best-buy 200; 401 problem+json without cookie), prism killed;
  schema.sql applied cleanly on a temp Postgres 16.15 cluster; overlap exclusion, 15-min snap CHECK and
  composite FKs (tank site/product) verified to reject bad rows. Temp cluster stopped (/tmp/arch-scratch/pgdata).
- Next: lanes implement against openapi.yaml; contract changes go through ARCH (openapi diff + endpoints.md).
- Open notes for design: Setup Terminals tab should show contracts (target of "Review contracts in Setup").
