# frontend status
done: all 6 screens on the real API shapes (Sign-in, Live, Matches, Match review, Trends, Setup), 4 states each with spec copy;
  core components (Button, Input, Select, Segmented, Table, Modal/Drawer via <dialog>, Toast, StatTile, Monogram,
  MatchTimeline, SnapshotPanel, LiveCurve, TrendChart, Sparkline, RowMenu); typed client (openapi-typescript + openapi-fetch);
  hash router; g-shortcuts + ? help; e2e + axe (dark and light); integration smoke spec (not run: needs the real API).
in progress: none
not started: none
stubbed: none
last green (2026-12-07): npm run check (svelte-check 0/0 + tsc for tests), npm run lint, npm run build, npm run test:e2e 39/39.
run:
  cd web && npm ci
  npm run mock                                   # Prism on :4010
  API_PROXY=http://127.0.0.1:4010 npm run dev    # :5173, /api proxied (default target :7340)
  npm run test:e2e                               # starts Prism + Vite itself (reuses running ones)
  FOGLINE_WEB_URL=http://127.0.0.1:4173 npm run test:integration   # after `API_PROXY=http://127.0.0.1:7340 npm run build && npm run preview`
  npm run gen:api                                # regenerate src/lib/api/schema.d.ts from handoff/arch/openapi.yaml
mock auth: Prism enforces cookieAuth by presence only. Signed-in tests add a dummy fogline_session cookie;
  the sign-in test uses Prism's example Set-Cookie on POST /api/auth/login, which the browser keeps through the proxy.
mock gaps covered by page.route + tests/fixtures/data.ts: idle Live, empty/error states, 12-row list, full-length series.
deviations / notes for others:
  - --faint is about 4:1 on surfaces, so axe flags it for text; components use text-muted for all text (faint only on dots).
  - light-theme good/warn on their -bg tints is under 4.5:1 at 12px; chips use text-fg + colored dot instead.
  - Theme default is System (tokens: dark unless the OS prefers light); toggle cycles Dark, Light, System.
  - LH@10 delta chip subtracts two API values (lh10 - lh10_median) for display; nothing else is computed.
  - Vite proxy keeps the Host header (changeOrigin false), so the CSRF Origin check sees same-origin like nginx.
next step: lead runs test:integration against the real API.
