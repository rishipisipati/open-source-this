# Review (fresh eyes)
## Mechanical fixes made
- Hard-coded scene colours moved to tokens: textures.ts sign ring/face/ink + panel badge, scene.ts outline white -> `--scene-sign-ring|sign-ink|face` (tokens.css, read via readPalette).
- Pip.svelte mark colours, RideScreen scrim/countdown shadow, `--shadow-hud` now use tokens / `--u-shadow-rgb`.
- Verified clean: no unwrap/expect outside tests, no console/dbg/TODO, no `any`, SQL parameterised (UNNEST for batches), Origin CSRF, login limiter, sliding cookie re-issue, password min, 1 MB import limits, nginx headers, three.js dispose, no correct lane/b/explanation in any Presentation, results hides the open gate.
## Substantive findings (not fixed)
- Medium: game.svelte.ts:~100 `commit()` only works in `approach`; Space/Up pressed during the `straight` phase while the card is already visible (1.2 s-2.5 s after the last gate) is silently dropped. Game-feel: buffer it or start approach when the card shows.
- Medium: game.svelte.ts visualAhead (and FOV 56 in scene.ts:58) deviate from design/spec.md (62, true distance): gate is drawn up to ~20x nearer than the timer's distance, so apparent speed vs the speedometer is inconsistent. Declared by frontend; needs design sign-off.
- Low: rides.rs:~214 server clamps response_ms to wall time since served_at; served_at precedes approach start by ~2.5 s, so a client cannot be over-reported but early-bonus is only loosely verified (cosmetic score, acceptable).
- Low: RideScreen.svelte:110 frame dt capped at 50 ms, so game time runs slower than wall time below 20 fps (timer stays consistent with distance, only slower).
- Low: ride chunk 574 KB / 154 KB gz (three.js, lazy; within the brief).
