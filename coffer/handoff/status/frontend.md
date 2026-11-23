# frontend status (web/) — DONE
- stack: Vite 8, Svelte 5 runes, TS 5.9 strict (TS 6/7 rejected by typescript-eslint/openapi-typescript peers), Tailwind 4 (@tailwindcss/vite), openapi-fetch + `npm run gen:api` (openapi-typescript -> src/lib/api/schema.d.ts), hash router (`#/files/<id>?as=<principal>`; works behind any static server)
- routes (all real, verified against Prism mock + fixture screenshots at 1440x900):
  - `#/signin` sign-in (demo hint from /meta, 401/429/network copy)
  - `#/files[/<folderId>][?open=<itemId>]` tree, sortable grid, drawer (Preview/Access+trace+View as+Remove/Label+impact/Links), upload, new folder, rename, trash confirm, Share modal w/ live preview + Undo toast
  - `#/reach?p=<principal>&f=<folder>` rail, summary strip, squarified treemap (layout only), drag (pointer) + keyboard pick-up -> debounced POST /reach/preview w/ map -> Commit (if_policy_version, Ctrl/Cmd+Enter) / Esc, trace + Show files, exposures, "N more" tile
  - `#/agents?a=<id>&tab=` list, create modal (owner combobox, scope tree, one-time token), console (results, withheld links, receipt), receipts table + drawer, token API curl (Copy, `c`)
  - `#/audit` filters (actions, actor, from/to, 24h/7d/30d), cursor Load more, "Showing N of M", JSON drawer
  - `#/policy` rule matrix switches (pending + per-change preview bar, Save Ctrl/Cmd+S, Discard Esc), sources cards (Scan now, 2 s polling, toast)
- shell: rail w/ tooltips, `/` global search, `g f/r/a/l/p`, `?` sheet, Esc layer stack, view-as chip (admin picker; X-View-As on GETs; writes aria-disabled with tooltip), light/dark/system toggle
- stubbed: none
- last green checks (2026-11-20):
  - `npx svelte-check --fail-on-warnings`: 0 errors, 0 warnings
  - `npx eslint .`: clean (typescript-eslint + eslint-plugin-svelte, no-explicit-any=error)
  - `npx vite build`: ok (258 kB JS / 83 kB gz)
  - `npx playwright test`: 33/33 passed (19 flow tests + 14 axe scans, light+dark, 0 serious/critical)
- INTEGRATION SMOKE (lead runs; needs seeded API on :8080 whose PUBLIC_ORIGIN = COFFER_PUBLIC_ORIGIN below):
  ```
  cd web && npm ci && npm run build
  COFFER_API_URL=http://127.0.0.1:8080 COFFER_PUBLIC_ORIGIN=http://localhost:8080 npx vite preview --host 127.0.0.1 --port 4173 &
  COFFER_E2E_BASE_URL=http://127.0.0.1:4173 npx playwright test -c playwright.integration.config.ts
  ```
  (preview proxies /api with prefix kept and rewrites Origin on non-GET to COFFER_PUBLIC_ORIGIN, default = API URL origin, for the CSRF check)
- dev: `npm run mock` (Prism :4010) + `npm run dev` (:5173; strips /api; mock-only cookie shim on login/logout)
- deviations / notes for design+lead:
  - label pill text = token color mixed 72% toward ink: token pairs measure 4.17:1 at 11px (fails AA); blocked-rule box uses raised bg (blocked on blocked-bg ~4.1:1)
  - Files `s` = Share (Keys line); sort cycle moved to Shift+S. Reach: Enter = trace, `.`/Alt+click/dblclick = drill (spec 4 vs 5.2 conflict)
  - Reach breadcrumb root reads "All folders" (no org name in API); rail section order follows mockup (Groups, Guests, Agents, People)
  - lint rule svelte/prefer-svelte-reactivity off (false positives on local scratch Map/Set/Date)
  - @axe-core/playwright's playwright-core pinned to 1.63.0 via package.json overrides
- next: none (optional: run integration smoke once API lane is up)
