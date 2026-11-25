# ARCH lane status
Done (frozen v0.1): handoff/arch/openapi.yaml (32 ops = 3 auth + 29 domain, 1194 lines, redocly valid with 3 template-inherited warnings, Prism smoke OK), endpoints.md (rows 4-32), schema.sql (migration 0002; applied + invariant-tested on a scratch DB, then dropped), ADR.md (100 lines, freeze gate PASS).
Decisions: UI session = `matches` table / /api/matches; labels = buttons kind=label in label_groups; windows/buttons archived not deleted; toggle exclusivity = EXCLUDE gist constraint (btree_gist) + domain/windowing closes first; per-match row lock on press/trim.
Gap handed to Frontend: playlist delete row menu (#28) not in spec.
Note: openapi.yaml was compacted (short prose-free maps in flow style); edit it directly now.
Last green check: redocly lint valid (2026-11-25).
Next: answer Backend/Frontend questions only.
