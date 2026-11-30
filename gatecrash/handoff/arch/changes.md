# Contract notes from FRONTEND (v2, 2026-11-29) - non-blocking, worked around in the UI
- GhostGate has no `lane`: spec-v2 says the PB ghost rides "in the lane that PB used". FE places the ghost in lane `seq % 4`
  (deterministic, visual only). Adding `lane` (0-3) to GhostGate would make it faithful.
- Streak has no "a freeze was used" flag: the one-time Garage chip "A freeze saved your streak." is not shown.
- GET /banks/{id}/items has no fluency filter: the Fluency segmented filter on Bank detail filters the loaded page client-side
  (sort=fluency is server-side).
- "Run 3 today" HUD counter (spec-v2) needs a per-day run count; not in the contract, not shown.
