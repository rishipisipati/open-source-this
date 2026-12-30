# ARCH lane status
Done (contract FROZEN, openapi 0.2.0):
- handoff/arch/openapi.yaml: 22 operations (3 auth + 19 domain), 2406 lines. User gains required `role`.
- handoff/arch/endpoints.md: one row per operation + roles, 409 slugs, audit action labels.
- handoff/arch/schema.sql: 0002 migration (role enum via ALTER, policies, policy_versions, cases, documents,
  case_evidence, case_overrides, decisions, decision_criteria, audit_log + append-only triggers); one reason per index.
- handoff/arch/ADR.md (120 lines): boundaries, roles/transition table, state ownership, engine semantics,
  numerics, determinism, pagination, top 3 risks, flow->endpoint gate (passes).
Last green check (2026-12-30): redocly lint valid (1 warning: localhost server url, from starter);
  Prism mock smoke OK, stopped; all 74 examples pass a strict port of tests/common validator; example spans
  match quotes; schema.sql applied on PG16 after 0001 (scratch DB dropped), append-only + deny CHECKs verified.
In progress: nothing. Not started: nothing.
Next (other lanes): BACKEND copy schema.sql -> api/migrations/0002_domain.sql, add role to User DTO + admin seed;
  FRONTEND `npm run gen:api`. Open questions: ADR section 9.
