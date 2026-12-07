# frontend status (lane: web/) — updated 2026-12-06
Last green: `npm run check` 0 err/0 warn, `npm run lint` clean, `npm run build` OK, `npm run test:e2e` 50/50 (x2 repeat clean; Prism).
DONE (all real, no stubs): shell (sidebar >=1024, icon rail 640-1023, bottom bar <640 + header avatar menu; skip link;
 keys g o/t/r/q, ?, /, t, Esc), Sign-in (401/429/network copy, expired banner, last-path redirect),
 Overview (KPIs+sparklines, virtualized DOM flake matrix role=grid w/ aria-activedescendant, sim markers/risk outline,
 policy simulator: 150ms debounce + AbortController + stale 60% + indeterminate bar, URL ?flip&pairs&win, apply modal),
 Tests (role=grid j/k/x/q/s/o, facet chips, phone filter sheet, infinite scroll 100), Test detail (history strip,
 evidence cards, broken banner, failure groups, owner PATCH, quarantine/extend/release + undo, [ ] Backspace),
 Runs (table, run drawer, ingest empty state token+curl+GHA w/ head_ref, 5s poll), Quarantine (tabs+counts, needs-owner
 first, bulk extend/release, expired banner, apply-policy drawer). Empty/loading/error states per spec copy.
VERIFIED ON REAL API (:8080, slice): sign-in, Overview, matrix (456 tests x 40 runs), simulator (~35ms round trip).
INTEGRATION: tests/integration/smoke.spec.ts passes the slice part; fails at Tests because backend tests/runs/
 quarantines handlers are still stubbed (500). Rerun when backend says they're done:
 `HEISEN_API_URL=http://127.0.0.1:8080 npm run test:integration` (starts preview :4174 proxying to it; or set
 HEISEN_WEB_URL). Creds: HEISEN_EMAIL/HEISEN_PASSWORD, else parsed from backend.md (admin@heisen.local/heisen-demo).
NOT STARTED: visual pass of Tests/Detail/Runs/Quarantine with real seeded data (blocked on backend handlers).
Layout: src/lib/{api,state,ui,screens}; api/schema.d.ts from `npm run gen:api`. Global drawers in App.svelte (ui.svelte.ts).
Dev: `npm run mock` (Prism :4010) + `npm run dev`; real API: `API_PROXY=http://127.0.0.1:8080 npm run dev`.
VITE_API_BASE = origin prefix, default "" (contract paths already include /api/v1).
History router: nginx.conf (backend-owned) needs `try_files $uri /index.html;`.
Next step: when backend handlers land, run integration smoke, screenshot Tests/Detail/Runs/Quarantine on real data
 (1440x900 + 390x844, both themes), fix anything off. Scratch screenshot scripts were in /tmp (not kept).
DESIGN NOTE (for designer): light-mode flaky (#b87500) / quarantined (#2574b8) text on *-soft is 3.2/3.9:1 and
 `faint` text is 3.7:1 on white; app.css adds text-safe --s-* mixes + .tx-* classes, faint used only for placeholders.
CONTRACT ISSUES (none blocking):
- GHA/curl snippets add `-H "Content-Type: application/xml"` (curl --data-binary defaults to form-encoded -> 415).
- Prism returns no Set-Cookie, so e2e adds the heisen_session cookie itself.
