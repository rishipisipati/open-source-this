# frontend status
- DONE: scaffold (Vite 8 + Svelte 5 runes + TS 5.9 strict + Tailwind 4 via src/tokens.css; fonts @fontsource-variable/*)
- DONE: typed client: src/lib/api/schema.d.ts (`npm run gen:api`, committed), openapi-fetch, cookie creds, 401 → /sign-in
- DONE: router (src/lib/router.svelte.ts, history API), shell/Rail (collapses <1100px), toasts, theme light/dark/system,
  global keys (g c/b/s, /, ?, Esc), shortcut sheet
- DONE: components Button/Input/Select/Segmented/Modal/Drawer/Confirm/ToastHost/TierChip/Sparkline/Visual/SortHeader,
  RowNav (j/k grid); SVG charts GrowthChart, TraceChart, TraceAnnotations, Histogram (brush)
- DONE routes (all render real content vs Prism, 4 states each):
  /sign-in, /classes[/:classId][?window=], /students/:id, /test/new?student&kind (pre-start), /test/:sessionId[?sim=1]
  (signature: child view + trace panel + simulate), /results/:sessionId (replay), /items, /settings, 404
- ADR §11 flags applied: toast "Settings saved. Tiers are recalculated."; Generate more disabled + note for teachers;
  overview header uses the window with status=open (progress only shown when it is the selected window)
- DONE: tests/e2e (30 tests incl. axe per screen; webServer starts Prism :4010 + build+preview :4173)
- DONE: tests/integration/smoke.spec.ts + playwright.integration.config.ts (SMOKE_BASE_URL; NOT run: no real API yet)
- Last green (2026-11-16): svelte-check 0/0, `npm run lint` (eslint + tsc tests), `npm run build`, e2e 30/30 x3
- Screenshot critique: 2 rounds used (pressed toggle, sim controls fit, chart bands, dark window band)
- Not stubbed anything. Known gaps / choices:
  - Simulate slider shows true θ only (no CS: no θ→CS in contract; note in handoff/arch/changes.md)
  - Tier cut lines on the growth chart (spec "optional") not drawn: cuts are percentiles, no CS values in #6
  - Prism examples have few rows; e2e asserts structure and patches responses via page.route where needed
- Gotcha: Playwright reuses a running :4173 preview; run `npm run build` first if one is up
- Next: lead runs `SMOKE_BASE_URL=http://localhost:4173 npm run test:smoke` against the real API
  (serve with `CAIRN_API_PROXY=http://<api> npx vite preview --port 4173`)
