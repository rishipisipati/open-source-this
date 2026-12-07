# arch status
DONE (all 4 deliverables), 2026-12-06.
Files: handoff/arch/openapi.yaml (25 ops, 2,268 lines), endpoints.md (SLICE at top), schema.sql (14 tables), ADR.md (82 lines).
Checks:
- Redocly lint: valid, 1 warning (operation-4xx-response on GET /health; public, no inputs -> justified).
- Prism mock :4799: GET /health 200, POST policy/preview 200, ingest with bad sha rejected (422 from Prism validator; real API returns 400). Prism stopped.
- schema.sql applied cleanly on a throwaway PG16 (stopped). Bench at 3M results/1k tests: preview slice 0.3 ms, matrix (40 runs, ids as ARRAY param) 9 ms, history 60 rows 0.6 ms.
Key decisions:
- Ingest headers ADOPTED from designer: X-Heisen-Sha/Branch/Run-Id (req), X-Heisen-Attempt (opt, default 1); added optional X-Heisen-Duration-Ms. POST /api/v1/projects/{p}/runs, Content-Type application/xml. Spec 5.4 snippets valid as-is.
- Cell encoding ^q?[pfsx]*$ (attempts in order; x = broken-classified fail; q = quarantined at time).
- Rates are fractions 0..1; durations *_ms (KPI is ci_ms_lost, not minutes).
- Owner = free text on test_cases (no owners table); facets endpoint supplies suggestions.
- Policy apply is one-shot (not re-applied on ingest); manual quarantines never touched by policy.
- Stats/streaks/KPIs recomputed in the ingest txn under pg_advisory_xact_lock(project).
Open questions (for lead):
1. Policy-created quarantines may have owner NULL (test unowned) vs brief "every quarantine has an owner".
2. Should a saved policy auto-apply on each ingest? (v1: no.)
3. No token revoke endpoint (no screen); add DELETE ingest-tokens/{id} if settings grows.
4. $GITHUB_REF_NAME on PRs is "123/merge"; maybe use github.head_ref || github.ref_name in the GHA snippet.
5. License in openapi info set to Apache-2.0 placeholder; confirm.
