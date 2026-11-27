FROZEN
# arch status (2026-11-26)
- DONE: arch/openapi.yaml — 26 operations (3 auth + 23 domain), 1199 lines (cap 1200: edit in place, no headroom)
- DONE: arch/endpoints.md — one row per operation + Graph/RuleGroup cheat sheet
- DONE: arch/schema.sql — migration 0002 content; applied cleanly on PG16 after 0001; version immutability trigger verified
- DONE: arch/ADR.md — 100 lines; flow->endpoint gate PASS
- last green check: `npx @redocly/cli lint` valid (3 warnings, all inherited from the base: localhost server, unused
  BadRequest/Forbidden); Prism mock smoke: 10 GETs 200, simulate/preview/events/status OK, malformed graph -> 422
- Contract decisions lanes must know:
  - versions list folded into GET /journeys/{id} (`versions[]`); pause/resume = POST /journeys/{id}/status {status}
  - no DELETE for journeys/segments/templates (no screen asks); no single GET for segment/template (lists carry bodies)
  - starter graph = frontend constant built with ids from GET /templates (validated by the API on save)
  - mock examples for list items live on component schemas (Segment, Template, ProfileSummary, Graph, ...)
  - schema.sql needs pg_trgm (contrib) for profile search
- next: none (frozen). Changes need ARCH + lane agreement.
