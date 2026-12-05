# frontend status: ROUND 2 DONE (2026-12-05)
Last green (2026-12-05): npm run check 0/0, lint, build, test:e2e 36/36 (Prism + axe light/dark). Smoke NOT run (lead runs it).
## Round 2 (C2 assessment profiles + polish) — all done, nothing stubbed
- gen:api (flags unchanged); types.ts: AssessmentProfile, ShareState, ProfileFeature. lib/graph/profile.ts: labels + summary
- ShareModal: when public, "Assessment profile" fieldset: Segmented View only/Explore (one-line explanation each,
  aria-describedby) + 5 "Turn off …" checkboxes; optimistic PUT /share {public:true, profile}, newest request wins,
  error -> revert to last confirmed + toast. doc.shareProfile (from Graph.share_profile) bound from Workspace.
- Viewer(state, slug, profile): evaluates via POST /api/public/graphs/{slug}/evaluate (same EvalLoop). Explore: `local`
  rows + `localOps` (text/enter/move/reorder/remove/duplicate/addSlider/bounds), in memory only, no autosave.
- components: ProfileChip (disclosure chip + popover, Esc returns focus; hidden for view+none), graph/LocalRows
  ("Yours · not saved" + Add expression). ExpressionRow: error.code disabled_feature -> locked note (lock icon + server
  message, surface-2, no squiggle, no aria-invalid, no role=alert), li[data-locked].
- Shared: banner chip + ProfileChip; author rows read-only (sliders play) + LocalRows in explore. Embed: ProfileChip next
  to "Expressions"; LocalRows inside the overlay list. "Make a copy" copies the author's state only.
- Polish: GraphCanvas description defaults collapsed to pill "Description · Alt+D" (descriptionKey prop; Workspace passes
  it); full text stays in sr-only span (testid graph-description) + live region. Latex preview: horizontal scroll, thin
  hover scrollbar, mask fade at clipped edge(s) via data-fade, ResizeObserver; still aria-hidden.
- doc.svelte.ts: savedAt = local clock after a successful PATCH (mock updated_at is a fixed date; also clock-skew safe).
- e2e: helpers withProfile (rewrites PublicGraph.profile) + fakePublicEval (per-id answers, "~" -> disabled_feature);
  shared.spec: view (no chip), explore (chip text, popover, Esc, add rows, locked row, axe, no writes, reload clears),
  embed explore; workspace.spec: share profile keyboard/order/revert-on-500 + axe.
- smoke.spec: finds "Find the intersections" via GET /api/graphs, opens /s/:slug, asserts chip text
  "Assessment profile: Explore · Regressions off · Points of interest off", every public-evaluate result pois == [],
  no POI buttons, adds own row `y = x^2 - 4` -> explicit with geometry and pois [] , no non-evaluate writes.
- Screenshot critique: 2 rounds (Workspace, Share modal, Shared, Embed; light+dark, 1440x900 dsf 1). Fixed: locked note
  full width. Routes verified rendering real content: / , /g/:id, /g/:id/history, /s/:slug, /embed/:slug, /sign-in, 404.
## Known gaps / choices
- Regression card renders under the table row via `source_table_id` (fallback: under the regression row)
- Ghost of previous slider position not drawn; responsive <1024 layout is basic (no bottom sheet)
- Workspace Ctrl+Z is document-level undo. Embed's Add expression lives inside the (closed by default) list overlay.
- Smoke assumes the engine returns pois [] for the viewer's parabola under the seeded profile (per C2).
## CONTRACT ISSUES
- none.
## Next step
- Lead: run smoke against the real API (TEMPLATE.md).
