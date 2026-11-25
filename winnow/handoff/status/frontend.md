# FRONTEND status
- Contract notes for BACKEND: none (no contract changes; built against frozen openapi.yaml).
- done:
  - gen:api -> web/src/lib/api/schema.d.ts (not committed: whole winnow/ tree is untracked; lead commits).
  - shell: 48px top bar (screen title, matter name, quick search, theme, `?` sheet, user menu), 56px nav rail,
    g-chords (s r p o m), `?` shortcut sheet. Global `t` theme key REMOVED (Review uses t). HOME = /search.
  - lib: api/types aliases, coding.ts (docLabel WIN-DOC-######, chips, highlight runs from server offsets,
    quote blocks), CodeChip(s), ScoreBar, Marked, Arithmetic, JobProgress (polls /api/jobs 500 ms).
  - screens: Search, Review (lib/review: DocBody, ThreadTree, DiffModal, WhyPanel), Privilege, Productions, Matter.
    Review: full keymap, optimistic save + rollback (409 handled, Retry toast), prefetch next 2 docs, per-doc
    save serialization, server highlights, thread tree, server diff, Why panel, live-region doc announce.
  - e2e: a11y SCREENS (10 routes, light+dark), flows.spec (search->save->batch->key coding; rollback + thread/
    diff/why; privilege confirm + log PATCH; production preview->build->download; demo reviewer->elusion),
    smoke ROUTES (5 screens + keyboard-coding write). components.spec removed with Home gallery.
- last green (2026-11-25): check 0/0, lint clean, build ok, test:e2e 14/14 (Prism mock), 2 runs.
- screenshots: 1 critique round (Responsiveness label, thread short dates, suggestion spacing).
- not done: real-API smoke (backend status absent) -> lead Phase 3; Review drawer below 1180px; thread tree
  Left/Right collapse; month facet drag-select (click toggles months).
