# arch status
- DONE: openapi.yaml (30 ops, 2500 lines, OpenAPI 3.1, redocly lint: valid, 0 warnings)
- DONE: prism mock smoke (products 200, replay 200 + invalid body 422, creator 200, me w/o cookie 401); server stopped
- DONE: endpoints.md (lanes read first); schema.sql (applied on PG 16.4 via PGlite; creator_metrics view,
  ratio_bps rounding, one-live/one-draft and composite-FK constraints smoke-tested)
- DONE: ADR.md (120 lines) incl. flow->endpoint table. Gate: pass
- NOT STARTED: nothing required
- Last green check: redocly lint pass + PGlite schema apply pass (2026-12-01)
- Next (for lanes): implement Cents/Bps newtypes as utoipa components or normalize $refs in the spec-comparison test;
  split schema.sql at `-- migrate:` markers into sqlx migrations 0001..0006
