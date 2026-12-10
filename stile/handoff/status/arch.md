# arch status
- DONE: openapi.yaml (23 endpoints, ~2190 lines). redocly lint valid, 3 justified warnings
  (template's localhost server url + unused BadRequest; /api/meta is public with no 4xx). Prism smoke OK, stopped.
- DONE: endpoints.md (one line per endpoint, shared enums noted)
- DONE: schema.sql (role/is_simulated, classes, enrollments, workspaces, skills+BKT, workspace_skills, templates,
  problems, step_events append-only, mastery, class_simulators, sim_students + reference data). Applied cleanly
  after 0001 on sandbox Postgres :5433 (scratch DB dropped; server was already running, left running).
- DONE: ADR.md (120 lines) incl. FLOW->ENDPOINT gate: no gaps either way.
- DONE: FROZEN
- Last green check: lint + prism + schema apply, 2026-12-10
- Open for lanes: spec copy says only hint level 3 "counts"; contract follows brief (any first-on-line hint counts,
  `counted` flag in HintResult). Starter templates go in backend 0003 migration.
- Next: none (frozen). Changes after freeze need an ARCH revision.
