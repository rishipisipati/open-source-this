# FRONTEND lane status
DONE (all screens real, no stubs):
- Routes (src/routes/index.ts, param matching via routeParams): / Sessions, /sessions/:id/code Code,
  /sessions/:id/analyze Analyze, /playlists, /playlists/:id PlaylistEditor, /code-windows CodeWindows, SignIn copy.
- Shell: TopBar breadcrumb + Code|Analyze switch + Saved indicator (stores/shell), Logo (3 ticks), fonts in main.ts.
- lib: time codes sim(SimFeed: 30 s windows, prefetch ahead, interpolation for drawing only) pitch transport(J/K/L)
  params; lib/hm: Player CodeGrid Timeline(drag-trim preview + 150 ms debounced PATCH, server wins) ShortcutsModal
  RowMenu ClipList(drag + keyboard reorder) MiniPitch TeleShapes TelestrationEditor.
- Template component tweak: EmptyState optional `title`; RowMenu refocuses its button on action.
- Tests: e2e fixtures.ts (mockRich page.route GET fixtures over Prism), flows.spec.ts (press, failed press, JKL,
  trim drag+keyboard+delete, matrix click-through + save playlist, playlist keyboard + pointer reorder,
  telestration save, code-window edit/clash/save), components.spec.ts (moved off Home), a11y SCREENS (7, light+dark).
  tests/integration/smoke.spec.ts: all ROUTES + WRITE ACTION (press first button on a sim match, then Ctrl+Z).
- Screenshot critique round of Code @1280x800 done (layout height fix, player disc size).
Last green check (2026-11-25): svelte-check 0/0, lint clean, build OK, e2e 20/20 passed.
Not run: smoke vs real API (lead runs it). No contract changes requested.
