# arch status
DONE + FROZEN (2026-11-27). Last green: redocly lint valid (2 warnings inherited from base: localhost server URL, unused Forbidden);
Prism mock smoke: all 16 operations respond (2xx; 422 on lane=7); schema.sql applied on PG16 after 0001_auth.sql, constraint probe OK.
Files: arch/openapi.yaml (16 ops, 1194 lines), arch/endpoints.md (FROZEN marker, one line per endpoint), arch/schema.sql
(-> api/migrations/0002_domain.sql), arch/ADR.md (boundaries, state machine, scoring, calibration, flow->endpoint gate, risks).
Key decisions: GET /api/banks doubles as garage summary {items, last_ride}; import = POST /banks/validate then POST /banks?name=
(stateless re-validate, text/csv or application/json, 1 MB / 2,000 rows); answer replay is idempotent 200 `replayed: true`;
Outcome carries no HUD numbers (they are in sibling `ride`); b_served frozen per presentation.
Next: none for ARCH. Contract changes after freeze need an ADR note + lane heads-up.
