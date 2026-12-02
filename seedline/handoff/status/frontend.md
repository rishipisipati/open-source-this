# frontend status (web/) — COMPLETE
Last green check (2026-12-01): `npm run check` 0/0, `npm run lint` (eslint 62 files + svelte-check) 0, `npm run build` ok,
`npm run test:e2e` 34/34 (e2e flows + axe serious/critical = 0 in light and dark) vs Prism. Smoke not yet run on a real API.
DONE (all render real API data, no stubs): Sign-in, Overview, Requests, Rules (signature), Creators + drawer, Outreach.
- Stack: Vite 8 + Svelte 5 runes + TS 5.9 strict + Tailwind 4 (tokens.css untouched) + openapi-fetch; types in src/lib/api/schema.d.ts (`npm run gen:api`).
- Contract paths already include /api/v1 -> proxy forwards unchanged; client.ts derives baseUrl from VITE_API_BASE (default /api/v1).
- Dev vs Prism: `npm run mock` + `VITE_PROXY_MOCK_SESSION=1 npm run dev`. Real API: `VITE_PROXY_TARGET=http://127.0.0.1:8080 npm run preview` (after build).
- Layout: src/lib/{api,components,screens,stores,rules}; format.ts = only money/bps formatter; rules/fields.ts + rules/diff.ts =
  display units and draft-vs-live markers only (no evaluation; replay/ROI/verdicts always from the API).
- Tests: tests/e2e (starts Prism :4010 + Vite :5179 itself), tests/integration/smoke.spec.ts (`SMOKE_BASE_URL=... npm run test:smoke`;
  demo@seedline.dev / seedline-demo; writes: approve+undo one request, save+discard a rule draft). Chromium: tests/chromium.ts.
- Design deviation: tokens' fg-subtle is ~4.1:1 (fails AA for small text) -> app.css uses fg-muted for text and .label.
- Known limits: requested-at shown as sim timestamp (no sim "now" in API); history restore saves the draft immediately.
NEXT: lead runs smoke against the real stack. No changes.md notes.
