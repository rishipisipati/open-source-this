# frontend status
DONE (2026-11-27). No stubs: every route renders real content against the real API (checked: / Garage, /banks, /banks/:id,
/progress, /rides/:id, /ride/:bank) and the Prism mock.
Screens: routes/Garage, Ride (lazy wrapper) -> routes/ride/RideScreen, RideResults, Banks (+upload drawer), BankDetail, Progress.
Ride: lib/ride/scene.ts (three@0.181.2 exact, flat-shaded procedural, disposes on unmount), lib/ride/textures.ts (panel text fit),
lib/ride/game.svelte.ts (phases, timer from speed_limit/gate_distance, answer at commit/timeout, retries), lib/ride/hud/*.
Product components: lib/game/* (PipPicker, Pip, ThetaTraceChart, BankDropzone, ImportPreview, LaneChip, StatTile, AboutScoring).
Template adjustments: routes/index.ts `:param` matching + routeParam + `chrome:false`; App.svelte hides TopBar when chrome false;
TopBar active state on sub-paths; playwright configs add swiftshader args; vite chunkSizeWarningLimit 700.
Deviations from spec: FOV 56 (not 62) and gate drawn at a compressed visual distance (game.svelte.ts visualAhead) so options
are legible; timing/response_ms use the true distance.
Last green: svelte-check 0/0, eslint, build (main 144 KB / 52 KB gz; ride chunk 574 KB / 154 KB gz),
e2e 16/16 (a11y light+dark, ride, banks/progress/garage), smoke vs real API 1/1.
Next: none. Smoke: see TEMPLATE.md (API on :8080, vite preview :4173).
