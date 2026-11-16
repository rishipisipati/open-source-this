# Frontend status (web/) — DONE 2026-11-16
Done: Vite6 + Svelte5 runes + TS strict + Tailwind4 (tokens.css imported, untouched), eslint flat config, typed client
(src/lib/api/schema.d.ts via `npm run gen:api`, openapi-fetch, credentials include, VITE_API_BASE), vite dev/preview proxy
/api + /oidc -> VITE_PROXY_TARGET (default http://localhost:8080), router (src/lib/router.svelte.ts).
Core UI (src/lib/ui): Button, Input, Textarea, Select, Combobox, Table, Drawer, Modal, Popover, Tabs, Toaster, OutcomeChip,
Badge, EmptyState, Skeleton, ErrorPanel, Switch, Trace; shell: Sidebar, Topbar, CommandPalette, ShortcutSheet.
Routes (all real content, no stubs): /signin, /signin/mfa, /overview, /people (+?user= drawer), /groups, /groups/:id,
/apps (+?app= drawer), /policies, /policies/:id (Studio: src/routes/studio/*).
Studio: DnD handle + Alt+arrows + Space grab mode w/ assertive live region, enable switch, inline rename (F2/dblclick),
condition/action popover editors (ADR §4 grammar), simulator (150 ms debounce, stale ids dropped), compact trace,
heatmap (expand to users, changed ring+dot, not_assigned hatch, caption + "Use simulator context", show-only-changed `c`,
2D arrow grid, cell popover "Trace a sample user"), autosave PUT draft (600 ms) w/ revision + 409 reload, undo (Ctrl+Z),
discard, publish modal (changes + impact summary, 409 toast w/ Reload), history drawer (view + revert confirm).
In progress: none. Not started: none. Stubbed: none.
Last green check: `npm run lint` (eslint + svelte-check 0/0), `npm run build`, `npx playwright test` 12/12 vs Prism
(axe wcag2aa: no serious/critical on every screen, light + dark).
Smoke (lead runs): SMOKE_BASE_URL=<preview url> LINTEL_DEMO_PASSWORD=... npm run test:smoke (tests/integration/smoke.spec.ts).
Deviations: disabled rules use muted text + dashed border instead of 55% opacity (opacity failed AA contrast in axe).
Contract notes: 409 on PUT draft is a Problem (endpoints.md says Draft) -> client re-GETs the policy.
AppCreate/AppPatch/GroupCreate codegen to `X & Record<string, never>` (allOf + additionalProperties) -> bodies cast.
Prism example for GET versions/14 returns version 15 (example data only).
