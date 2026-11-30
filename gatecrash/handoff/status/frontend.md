# frontend status (v2)
DONE (2026-11-29). v1 layout: status/v1/frontend.md (still valid). No stubs: every route renders real content against the
real v2 API (checked /, /banks, /banks/:id, /progress, /trophies, /rides/:id, /ride/:bank classic + ?mode=speedrun).
New/changed (web/src):
- lib/ride/game.svelte.ts: phases + 'cleared'; blitz boost ~1 s from any distance; 0.8 s gap; next card at once; why
  banner (full text, 2-5 s, dismissed by lane/commit keys); paused_ms = wall pauses + overlays (countdown beyond 1 s lead,
  bank-cleared choice); display run clock = ride.official_ms + open-gate estimate; events (penalty, split, heal,
  finish_line); ghost z from GET ghost timeline; gates at true distance (visualAhead removed); snapshot() extended.
- lib/ride/scene.ts: answer-only panels 3.1x2.03 m, camera 6.0/2.4 (bike centre ~62% vh), bike 0.68, FOV 60 +4 boost,
  curved-world vertex bend from presentation.curve (BEND 0.002) + camera yaw + skid wobble, PB ghost rider + label proj.
- lib/ride/wildlife.ts (instanced birds/deer/rabbits/fox/hawk, max 6, freq by difficulty_label), sound.svelte.ts (WebAudio
  cues, engine, M mute persisted), runImage.ts (1080x1350 PNG), hud/LaneStrip, SpeedLines (outer ring), RunTimer, RunCard,
  HealthHud heal dots/regen, Speedometer compact.
- routes: RideScreen (modes, R restart, mute, run card, kinder end, bank-cleared choice), Garage (mode C/S, course select,
  New course N + confirm, streak/freezes, nudge, fluency bar, medal + PB on cards, T), Trophies (/trophies, nav), BankDetail
  (Fluency stars column + filter, Speedrun link), RideResults (official time/medal, Bank cleared badge).
- lib/game: speedrun.ts (formatting only), Medal, FluencyBar, FluencyStars, RunTimesChart.
Deviations: camera distance (spec 3.8 m looked huge), panel 3.1 m wide (3.2 touches neighbours), ghost lane = seq%4,
skid has no time cost, no "Run N today" counter, fluency filter client-side (see handoff/arch/changes.md).
Last green: svelte-check 0/0, eslint, build (index 173 KB / 62 KB gz; RideScreen 607 KB / 165 KB gz), e2e 23/23
(ride, speedrun, trophies, garage, mute, lane strip, a11y light+dark), smoke vs real API 1/1 (Speedrun write action).
Next: none.
