# frontend status
DONE: Vite 8 + Svelte 5 runes + TS strict + Tailwind 4 app in web/ (tokens.css imported, not edited).
- API client: openapi-typescript (npm run gen:api -> src/lib/api/schema.d.ts) + openapi-fetch, credentials include, VITE_API_BASE.
- Screens: /signin, shell (nav, theme System/Light/Dark, ? sheet, g-shortcuts), /items (+drawer editor, transitions,
  stats strip, explain), /forms[/:id] builder (3 panes, DnD, j/k/a/x/Alt+arrows/[ ]/u/Shift+A/Ctrl+Shift+P, debounced
  evaluate with abort, autosave PATCH + version handling, auto-fill reasons, publish modal), /sittings[/:id] (tabs,
  roster, add/remove, edit, simulate), /results[/:formId][?sitting=] (KPIs+explain, histogram, item table, drawer,
  send to review), /take player (code, instructions, items, flag, review grid, submit, resume, offline retry).
- Tests: tests/e2e (22 tests, Prism mock started by playwright.config.ts, axe per screen); tests/integration/smoke.spec.ts
  (playwright.integration.config.ts, real API; not run by me).
Last green check (2026-12-03): svelte-check 0/0, eslint 0, vite build OK, e2e+axe 22/22.
Run: cd web && npm ci && npm run dev (proxy /api -> VITE_API_PROXY_TARGET, default :4010 Prism).
Smoke: npm run build && VITE_API_PROXY_TARGET=http://localhost:8080 npm run preview &
       PLUMBLINE_ADMIN_PASSWORD=... [PLUMBLINE_BASE_URL=http://localhost:4173] [PLUMBLINE_ACCESS_CODE=PLX-DEMO-0001] npm run test:integration
CSP: inline theme script hash = sha256-tXVFpZhAa3/u4fsQMV9uvL9PFikpx2YRxgmIq7EQtVY= (matches web/nginx.conf today; update both if index.html script changes).
NOT DONE / limits: builder needs >=1100px (shows note below); no item-name editing of forms (PATCH name unused).

## Contract notes (no changes made)
1. ItemCreate / SittingCreate are `allOf[Content, {required...}]`, which openapi-typescript renders as
   `X & Record<string, never>`; bodies are cast (`as never`) in ItemEditor/SittingDrawer. Consider dropping the
   empty-object member or using a plain `required` list on a copied schema.
2. Stat.estimated is typed required but documented as omitted when false; UI reads `estimated ?? false`.
3. Prism examples hold one domain / one item, so builder DnD tests override a few responses with tests/fixtures/rich.ts.
4. No GET for the delivery overview: after redeem + reload before Start, the overview is restored from sessionStorage.
