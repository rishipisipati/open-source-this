# frontend status
- DONE: web/ Vite 6 + Svelte 5 runes + TS strict + Tailwind 4 (imports src/tokens.css), typed client
  (openapi-typescript + openapi-fetch; `npm run gen:api` -> src/lib/api/schema.d.ts), history router (src/lib/router.svelte.ts).
- DONE screens (all real, no stubs): /sign-in, /inventory (+site drawer, tank chart), /best-buy (+why drawer, 7-day sparklines),
  /dispatch (src/routes/dispatch: pointer drag, 15-min snap, POST /api/plan/evaluate debounced 150 ms + final on drop,
  PATCH commit w/ optimistic rollback, keyboard mode, Delete+Undo, live region, docked Why panel), /loads (+drawer, advance,
  delivered confirm), /setup (sim step/reset, Sites/Terminals/Trucks/Rack prices tabs, inline price edit). Unknown path -> not-found state.
- DONE tests: tests/e2e (28 tests, Prism mock auto-started by playwright.config.ts; axe on every screen light+dark, plus dense
  data via tests/fixtures/rich.ts route interception). tests/integration/smoke.spec.ts (real API, separate config).
- STUBBED: none. NOT STARTED: none.
- Last green (2026-11-23): `npm run check` 0/0, `npm run lint` clean, `npm run build` OK, `npm run test:e2e` 28/28.
- Run dev vs mock: `npm run mock` (Prism :4010) + `npm run dev` (:5173, proxies /api -> API_PROXY_TARGET, default :4010).
- Preview vs REAL API: `npm run build && API_PROXY_TARGET=http://localhost:8080 npx vite preview` -> http://localhost:4173.
  The API checks Origin on non-GET: allow http://localhost:4173 in the API, or set API_PROXY_ORIGIN=<allowed origin>.
  Alternatively build with VITE_API_BASE=http://api-host (needs CORS + credentials on the API; same-origin proxy is simpler).
- Smoke vs real stack: `SMOKE_BASE_URL=http://localhost:8080 SMOKE_EMAIL=.. SMOKE_PASSWORD=.. npm run test:smoke`
  (defaults admin@ullage.dev / ullage-demo-2026 - lead to reconcile). Dry-run vs Prism passed up to the rack-price
  read-back (Prism returns a static price, expected).
- Deploy notes for backend (nginx.conf is theirs): SPA uses history URLs -> needs `try_files $uri /index.html;` and /api proxied same-origin.
- Visual review: `npm run test:visual` (rich fixtures; SHOT_DIR, SHOT_THEMES=light,dark). 2 critique rounds done vs mockup-light.png.
- Design notes for designer: app.css darkens light --u-ink-3 to #5a6a74 and mixes semantic text toward ink (tokens failed 4.5:1
  on soft fills/small text). Dispatch uses 56 px/h and 104 px lanes (between spec 64/72 and mockup) with a 340 px docked Why panel.
- Next (nice-to-have): Delete-unassign/Undo e2e, Best Buy site combobox with type-ahead (native select today).
