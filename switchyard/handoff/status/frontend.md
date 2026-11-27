# frontend status (2026-11-26)
- DONE: routes in web/src/routes/index.ts (matchRoute supports `:param`, routeParam()): /journeys (+ `/` alias), /journeys/:id (canvas),
  /segments, /messages, /profiles, /profiles/:id. Template Home.svelte removed; HOME = /journeys.
- DONE product components (web/src/lib/journey/): graph.ts (model, ports, starter graph), editor.svelte.ts (undo/redo, selection,
  viewport, fit/zoom), simulation.svelte.ts (simulate draft graph, 150 ms debounce, AbortController), CanvasView (nodes, ports,
  drag-connect, flow edges sqrt-width + pills, pan/zoom, minimap, HTML5 drop), Palette, AddStepMenu (A), NodeDrawer, NodeList
  (list view + row menu), ConnectDialog (C), SimulationRail (source, tiles, reasons, holdout CI), TraceTimeline, RuleBuilder
  (Segments + Split), Sparkline, NodeIcon, ShortcutsHelp (`?`, mounted in App.svelte).
- Template touch points: TopBar nav highlights sub-routes; App mounts ShortcutsHelp; auth.spec next= test expects /journeys.
- Autosave: PUT /journeys/{id} 800 ms after edits with revision; 409 -> toast with Reload. Publish saves first.
- New Message steps take the first email template id (contract requires template_id).
- Tests: e2e/a11y.spec (all screens light+dark + rich canvas/drawer/list), components.spec, flows.spec (canvas add/connect/counts,
  keyboard + list view, publish 422 + pause + versions, simulator + trace + sim error, starter + autosave, segments preview+create,
  messages preview, profiles trace, new journey); fixtures.ts serves a rich journey/simulate over the Prism mock.
- Smoke (tests/integration/smoke.spec.ts): walks 4 nav routes + profile detail + canvas; WRITE = canvas draft save (add Delay -> PUT 200, Undo -> PUT 200). NOT run here (no real API); lead runs it.
- last green: npm run check 0/0, lint clean, build ok, test:e2e 24/24 passed
- Screenshot critique round done (canvas vs mockup): fixed title truncation, exit subtitle, zoom chip spacing, fit padding.
- STUBBED: none. No contract changes requested.
