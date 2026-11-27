FROZEN - 21 endpoints (18 domain + 3 template auth)

# Arch lane status
Done: handoff/arch/openapi.yaml (1191 lines, OpenAPI 3.1, template auth/Problem/shared responses kept verbatim),
endpoints.md (one line per endpoint + units), schema.sql (migration 0002 content, 8 tables), ADR.md (100 lines).
Last green checks:
- `npx -y @redocly/cli lint handoff/arch/openapi.yaml` -> valid; 3 warnings, all from the template (localhost server url,
  unused BadRequest/Forbidden responses).
- Prism mock on :4010: GET /api/map, GET /api/trips/1/rank, POST /api/trips/1/evaluate -> 200 with examples; PUT /plan with
  `Prefer: code=409` -> StalePlan problem. Mock stopped.
- schema.sql applied cleanly after 0001_auth.sql on Postgres 16 (scratch DB, dropped).
Decisions: times = minutes from midnight (ClockMin/DayMin); money cents; rating tenths; distances metres; map + place
x_m/y_m in local metres (y south), lat/lon kept for editing. GET /places/{id} intentionally omitted (list has full places).
YAML uses anchors (&placeTidehall, &evaluationOneDay, &memberJoss) for shared examples.
Not started / stubbed: none. Next step: Backend implements per ADR; Frontend runs `npm run gen:api`.
