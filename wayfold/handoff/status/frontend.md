# Frontend lane status
DONE. Last green: npm run check (0/0), lint, build, test:e2e 17/17 (axe light+dark on all SCREENS) — 2026-11-27.
- gen:api uses --empty-objects-unknown; strict aliases in web/src/lib/api/types.ts (generator drops allOf `required`);
  every call in web/src/lib/api/wayfold.ts. Fonts imported in main.ts.
- Router: ROUTES with `:id` params (routes/index.ts: routeParams, hrefFor, pathTripId); TopBar hides trip routes until a
  trip is open; router.guard (dirty Planner -> "Leave without saving?"). EmptyState/ErrorState: optional title (+actions).
- Stores: lib/stores/trip.svelte.ts (tripContext, catalog map/places); lib/planner/draft.svelte.ts (browser draft,
  150 ms debounced evaluate + AbortController, fold, save with version + 409 stale banner, undo).
- Components: SatisfactionBars, ConflictList, ScoreBreakdown, InterestGrid, PlaceCard; planner/PlannerMap, DayTimeline.
- Screens (all real, no stubs): Trips `/`, Planner `/trips/:id`, Discover `/trips/:id/discover`, Party `/trips/:id/party`,
  Places `/places`, sign-in (title + subline added). Home gallery removed; its component tests moved onto real screens.
- Tests: tests/e2e/flows.spec.ts (9 flows) + fixtures.ts (page.route fixtures over Prism), a11y SCREENS updated,
  tests/integration/smoke.spec.ts: all ROUTES + WRITE ACTION (rename trip on Party and back) — not run (needs real stack).
- Planner screenshot critique round done (fixed grid overflow, fit-to-stops on first load, smaller leg badges).
Not done / known gaps: smoke not executed here; map shortlist pins (no API concept) omitted; drag from Discover not
supported (per spec). Next step: lead runs smoke against the real API.
