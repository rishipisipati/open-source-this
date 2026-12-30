# frontend lane status (2026-12-30) — COMPLETE for this run
- done: web/ (Vite 8.4, Svelte 5.63 runes, TS 6.0 strict, Tailwind 4.3, fontsource Literata + Schibsted Grotesk),
  vite-plugins/wasm-inline.ts, scripts/check-dist.mjs (in `npm run build`), eslint.config.js (privacy rules, verified),
  worker (src/worker/{worker,tz}.ts: one answer per request), engine (src/lib/engine.svelte.ts: lazy worker,
  add/sample/cancel/remove/probe(4 s + focus + visibility)/wipe/crash-quarantine, expected-view queue, choice pruning),
  10 screens + overlays (progress/cancel, who-is-you, date order, timezone, match) on the real wasm. No mock was built.
- tests (web/tests/, against `tells-host --dir web/dist`): dist 2, headers 1, network 1 (counting proxy), wipe 4
  (remove==never loaded; full wipe: DOM/URL/history/storage/heap snapshot with positive control/no worker; deleted
  from disk; every worker message recorded), flows 10, a11y 4 (axe, 1440/380/dark). shots.spec = screenshot helper
  (TELLS_SHOTS=dir). perf.spec via `npm run test:perf`.
- last green: check 0/0, lint ok, build + check-dist ok, test:e2e 22 passed (3 skipped = shots helper), test:perf 1.
- perf (sandbox, 2 vCPU Xeon 2.1 GHz, 7.8 GiB, headless Chromium): 1,000,000 msgs (7.4 MB ZIPs) first view 3.9 s;
  longest main-thread frame gap 17 ms, no long tasks; Hide names recompute 0.9 s.
- unslop: verdict Light; cut 2 reassurance footnotes (U3), Rhythm tz repeated (U7), 2 explanations (U5), 1 game
  subtitle (U3), Game answer inset stripe (U24). Then 2 screenshot rounds: left-aligned main column (mockup), 380 fixes.
- not done / limits: Firefox/Safari deleted-file behaviour not tested (Chromium only); "no export" gap marks on lines
  (no gap data in view); Where-you-talk hatched "no export" segments; design's progress "{file type}" and
  "{count} messages so far" lines (not in protocol, see PROPOSED (frontend) in changes.md).
- run: `cd web && npm ci && npm run build && npm run test:e2e` (needs web/src/wasm/pkg: scripts/build-wasm.sh).

## Unslop tasks
- [ ] U23: no stat cards anywhere; nothing to report.
- [ ] Unverifiable claims: none in copy; "read in this browser tab and never uploaded" is backed by network/wipe tests.
- [ ] Copy from data (Rust, findings/text.rs): "between 23:00 and 05:00" vs UI "11 pm"; drift sentence repeats
      "Your data runs to …" next to the facts list; top words include Portuguese stopwords ("de", "já") (ingest).
- [ ] Kept: ChannelChart key (legend) for stacked quarters: marks too narrow to label directly; table alternative exists.
- [ ] Token-level: e2ee colour is color-mix(messenger 55%, paper) in app.css; consider a real token in tokens.css.
