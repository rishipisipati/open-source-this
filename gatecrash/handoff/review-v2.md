# Review v2 (no code fixes needed; mechanical sweep clean)
Mechanical: no unwrap/expect outside tests, no any/ts-ignore/console/TODO, visualAhead gone, no string SQL, AudioContext created only in unlock() (pointerdown/key), localStorage all try/catch, wildlife + ghost disposed (scene.dispose -> wild.dispose; ghost mats tracked), no hardcoded colours in chrome (only palette fallbacks in scene.ts), TS only formats API values.

## High
- none.
## Medium
- api/src/http/rides.rs:295-333 + domain/speedrun.rs:138: paused_ms is trusted up to wall time, so a client sending paused_ms >= wall gets gate_ms = 300 ms every gate; official time, PB, medals, Blitz title and fluency (fast test) are all gameable. Cap by what the client could really have paused (e.g. paused_ms <= wall - 300 and a per-run pause budget), or measure pause server-side (pause/resume pings). Fine under the self-quiz model, but it voids PBs.
- api/src/http/rides.rs:~331: gate_ms is clamped to timeout_ms (cruise+1 s), so dawdling/looking up answers is free beyond the cap; combined with the 300 ms floor, time is a bounded value, not true elapsed. Intended per ADR, but a slow wrong-then-rematch loop costs only +5 s.
## Low
- rides.rs: since_opened uses DB now() = tx start (taken before the FOR UPDATE wait); lock contention shortens gate_ms slightly. Negligible single-user.
- game.svelte.ts:36/256: why-banner duration derived from word count in TS (UI timing only, ok).
- changes.md items (ghost lane = seq%4, no freeze-used chip, client-side fluency filter) are still open; skid wobble has no time cost (brief E said ~0.5 s, FE deviation).
- Migration 0003 on v1 data: backfill looks safe (nullable-then-NOT NULL, constraints added after backfill); rides_cleared_check could fail if a v1 bank item was deleted yet kept presentations (items cascade, so unlikely). Fluent can't be backfilled (all v1 = Learned) by design.
- Streak/splits/medals/fluency/titles match the brief and ADR on read; Speedrun titles only on finished runs (documented).

Checks: cargo build/clippy -D warnings/test (37+10+9+2+6+6 pass), svelte-check 0/0, eslint clean, vite build ok, e2e 23/23.
