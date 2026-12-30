# FRONTEND lane status
Done: fonts; gen:api; starter fixes (toast glyph, row stripe, section-h, 650, Badge dot, wordmark-only Logo);
  routes/index.ts param routes (`/cases/:id`); all screens real: Worklist (+NewRequest), Case review (routes/case/*),
  Policies (routes/policy/*), Insights (+insights/TurnaroundChart), Audit; e2e 29 tests (flows + axe light/dark);
  tests/integration/smoke.spec.ts (walks nav, opens first open case, attach evidence via selection+1, Undo).
  Unslop pass (surface on): done.
In progress: nothing. Screenshot rounds: 2 done (doc page fills height; narrow tabs layout; modal grid; decision bar at 900px).
Last green check (2026-12-30): svelte-check 0/0, lint clean, build ok, e2e+axe 29/29. Smoke not run here (needs real API).
Dev: `npx prism mock ../handoff/arch/openapi.yaml -p 4010 -h 127.0.0.1` + `API_PROXY_TARGET=http://127.0.0.1:4010 npx vite`.

Unslop tasks / notes:
- U23: no stat cards; Insights leads with one figure ("Met the deadline"), others are text rows. Nothing to do.
- Unverifiable claims: none in UI. Sign-in footnote "Demo: admin@placet.dev / password in .env.example" kept (concrete fact); drop for production.
- Copy from data: audit `summary`, criterion `explanation`, finding `rule`, policy `disclaimer` come from the API; edit in api/ if they read badly.
- Cut: sign-in "Welcome back" subtitle (U3), override "decision bar shows the result" note (U5), duplicate policy line in criteria footer (U14).
- Token: dark --u-chart-1/2 fail the dataviz lightness band (too light on dark surface); lines still >= 3:1. Designer to review.
Decisions: offsets via DOM Range.toString() (criterion numbers drawn with CSS ::after so page text == document text);
  sign-in/network copy now matches spec ("Email or password is incorrect.", "Can't reach the server. Try again.").
Gap: drag-onto-criterion has no e2e (native text drag can't be scripted reliably); keys + menu paths are tested.
