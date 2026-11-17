# arch status
- DONE: openapi.yaml (22 endpoints, 2495 lines, redocly lint: valid, 0 errors, 0 warnings)
- DONE: prism mock smoke (me 401/200, overview 200, submit 200 + 422, preview 200, items 200); Prism stopped
- DONE: schema.sql (applied cleanly to a throwaway PG16 via initdb; percentile SQL + norms index-only scan verified)
- DONE: endpoints.md (22 rows + problem slugs)
- DONE: ADR.md (120 lines; flow→endpoint gate PASSED, contract frozen)
- Last green check: redocly lint clean + schema applied on PG16 (2026-11-16)
- Open flags (ADR §11): Settings toast copy ("Tiers update for new tests" is wrong: tiers on read);
  "Generate more" admin-only disabled state for teachers; overview `progress` is per selected window.
- Deviation from brief (ADR §4): probe prior = last screening θ (grade-mean prior biases probes ~+40 CS).
- Next: none. Lanes implement from endpoints.md → openapi.yaml → ADR.md.
