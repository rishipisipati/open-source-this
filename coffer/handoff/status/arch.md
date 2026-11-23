# arch status (frozen)
- done: openapi.yaml (34 endpoints, 2,498 lines), endpoints.md (55 lines), schema.sql (333 lines), ADR.md (96 lines)
- last green checks (2026-11-20):
  - `npx @redocly/cli lint handoff/arch/openapi.yaml`: valid, 0 errors, 0 warnings
  - prism mock -p 4010: GET /meta, POST /reach/preview, POST /agent-api/search (bearer), GET children: 200 with examples;
    invalid request returns problem+json; mock stopped
  - schema.sql applied to scratch PG16 (port 5433) in one transaction; smoke: policy_version triggers bump,
    agent grants rejected, case-insensitive sibling names unique, FTS + ts_headline work,
    engine aggregate = index-only scan; server stopped
- gate: FLOW->ENDPOINT table in ADR section 9 covers every spec interaction; scripted check: all 34 ops referenced
- decisions needing design or lead ack (ADR section 8): Access-tab "Remove" row action; sources configured by env
  (no add-source endpoint; Files no-source copy should change); /s/{token} link resolution deferred (no screen);
  seed size 1,500-3,000 files supersedes the brief's ~800
- in progress: none
- next: none (backend + web lanes build from endpoints.md first)
