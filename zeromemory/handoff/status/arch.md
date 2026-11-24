# ARCH lane status: FROZEN 2026-11-24
DONE (all in handoff/arch/):
- openapi.yaml (OpenAPI 3.1, 1224 lines): 18 operations = 3 auth (template, unchanged) + health, personas x4,
  voices x5 (list, multipart clone, rename, delete, preview audio/wav), engines x3 (status, PUT mode, probe),
  call ticket, vow. New shared responses: PayloadTooLarge 413, UnsupportedMediaType 415, ServiceUnavailable 503.
- redocly.yaml: disables no-server-example.com, operation-4xx-response, no-unused-components (reasons inline).
- ws-protocol.md (137 lines): upgrade auth, frames (12-byte agent audio header), messages, events, turn engine
  numbers, wipe steps W1-W7 per end cause, close codes 1000/1001/1008/1009/1011/4000-4003, barge-in diagram.
- endpoints.md (18 REST + WS line). schema.sql (voices + personas, 4 presets seeded in-migration; table +
  column allowlists in its header). ADR.md (119 lines) incl. flow->endpoint gate: PASS.
Checks (last green 2026-11-24):
- `npx -y @redocly/cli lint --config handoff/arch/redocly.yaml handoff/arch/openapi.yaml` -> valid, 0 warnings
  (without --config: 4 warnings, all the disabled ones).
- Prism mock on :4010: GET /api/health 200, POST /api/calls/tickets 201, GET /api/vow 200; stopped.
- schema.sql applied after 0001_auth.sql on scratch PG 16 (port 5433): tables = personas, sessions, users,
  voices (+ _sqlx_migrations when sqlx runs it); one-fallback unique index verified; scratch DB dropped, PG stopped.
Decisions other lanes must know:
- model_cache enum extended: unloaded | deferred | kept | not_supported | sim (spec needs "kept"; refcount needs "deferred").
- Engine mode is switchable at runtime (Engines Segmented), RAM only; selectable_models includes `sim` in sim mode.
- One call per user (409 call-active), global cap ZEROMEMORY_MAX_CALLS (503 at-capacity); exactly one API process.
- Backend to-dos from ADR section 9: nginx WS + upload locations, privacy log_format, microphone=(self),
  AppError 413/503 variants, DefaultBodyLimit 11 MB on POST /api/voices, privacy tests G1-G8.
Next: nothing. A replacement only handles contract change requests from other lanes.
