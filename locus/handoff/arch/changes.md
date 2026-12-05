# Contract change notes (lead-approved)

## C1 (lead, at freeze): open questions resolved
- Accept all ARCH defaults (PATCH autosave; viewport = home view + "Set current view as home"; client-side Undo for delete; 503 on busy slots).
- Grammar override: function application without parentheses takes the following *implicit-multiplication term*
  (a run of numbers/identifiers/parenthesised groups with no explicit operator), as users expect:
  `sin 2x` = sin(2x); `sin x cos x` = sin(x)·cos(x); `sin x + 1` = sin(x) + 1. `1/2x` stays (1/2)·x.
- Embed: web/nginx.conf (BACKEND owns it) serves `/embed/` with CSP `frame-ancestors *` (and no X-Frame-Options DENY);
  every other route keeps `frame-ancestors 'none'`. Frontend: the Embed route must work inside an iframe.

## C2 (lead, 2026-12-05): assessment profiles on share links — APPLIED to openapi.yaml by the lead (lint: 3 known warnings)
Why: in this category the money is licensing a *configurable* calculator to test/curriculum platforms. Locus does it openly
and enforces it in the engine, not just by hiding UI.
- Schema `AssessmentProfile {mode: view|explore, disabled: [regressions|inequalities|implicit|tables|points_of_interest] (unique, <=5)}`.
  view = author's rows read-only, sliders play (today's Shared view). explore = author's rows read-only + viewer may add own rows (local, never saved).
- Migration `0003_share_profile.sql`: `graphs.share_profile jsonb NOT NULL DEFAULT '{"mode":"view","disabled":[]}'` + shape CHECK.
  Turning sharing off keeps the profile (it is a setting, not part of the link).
- `PUT /api/graphs/{id}/share`: request gains optional `profile` (omitted = unchanged); response `ShareState` gains required `profile`.
- `Graph` gains required `share_profile`; `PublicGraph` gains required `profile`. (GraphSummary unchanged.)
- NEW #21 `POST /api/public/graphs/{slug}/evaluate` (no session, no Origin check, same limits/rate limit/engine slots as #18):
  404 if not shared. Rows using a disabled feature -> `kind: error`, `error.code: disabled_feature`, span = whole row,
  message e.g. "Regressions are turned off for this link." (inequalities: any `< > <= >=` relation; implicit: implicit relation;
  tables: table rows; regressions: `~` rows). `points_of_interest` disabled -> every row `pois: []` (no error).
  Description is still returned but must not mention POIs (roots/extrema/intersections) when POIs are disabled.
- `ExprError.code` enum gains `disabled_feature`.
- Seed: "Find the intersections" becomes public with profile {explore, [points_of_interest, regressions]}; the two existing
  public graphs keep {view, []}.
- C2 clarifications (lead-approved, as implemented by Backend): tables off also blocks regression rows ("Regressions need
  tables, which are turned off for this link."); restrictions `{x > 0}` are not inequalities; an implicit inequality is
  blocked if either `inequalities` or `implicit` is off.
