# 00 — Brief: Gatecrash (slug `gatecrash`)

An ORIGINAL open-source game (not modelled on any company): an **adaptive Rasch quiz disguised as an endless
low-poly motorcycle ride**. One player quizzes themselves on question banks they upload. Self-hosted,
`docker compose up --build`.

## Core experience
1. **Garage (home).** Pick a question bank, choose how many health pips to ride with (1–10, default 5), go.
2. **Ride (SIGNATURE).** A single endless road in clean, bright, flat-shaded low-poly 3D (three.js, all
   geometry procedural; no external art assets). Four lanes run to the horizon; each question arrives as a
   row of four **gates** (A–D) carrying the option text. The question card sits at the top of the screen.
   - `←/→` or `A/D` switch lanes (bike leans); `1–4` jump straight to a lane; `↑`, `W` or `Space`
     **commits**: the bike accelerates through the current lane's gate.
   - If the gate arrives before the player commits, **the current lane counts as the answer** (timeout).
   - Either way a pass-through animation plays. Correct: gate bursts into shards, boost, points.
     Wrong: gate shatters, bike wobbles (screen shake unless reduced motion), one pip breaks.
   - Health 0 → run ends. Player can also quit (`Esc` → pause menu → End ride).
   - **Speed limit by difficulty:** each question has a speed limit derived from its Rasch difficulty —
     easy = fast highway, hard = slow road, so harder questions give more reading time. A roadside
     speed-limit sign shows it as each question arrives. Cruise = speed limit; commit = boost to 1.6×.
   - Short calm straight between questions while the next question card fades in.
3. **Ride results.** Ability estimate (θ, SE) on a friendly scale, θ trace across the ride (SVG chart),
   per-topic accuracy, gate-by-gate list (your answer, correct answer, explanation, commit vs timeout,
   time taken).
4. **Banks.** Upload CSV/JSON (drag-drop) → server-validated preview with per-row errors → import. Bank
   detail: items table (topic, difficulty, calibrated?, responses, % correct). "Recalibrate" button.
   Download a sample CSV.
5. **Progress.** Per bank: θ over rides (line chart), rides table, best score.

## Domain — ONE place: the Rust API (`api/src/domain/`), pure + unit-tested
Reuse the proven Rasch engine from a previous project: `handoff/reference/cairn_engine/` (`cat.rs`:
`p_correct`, `information`, `eap` over 61 nodes, seeded rng, randomesque selection; `scale.rs`). Adapt,
don't copy domain names that don't apply (grades, seasons, tiers).
- **Items:** stem ≤ 240 chars, exactly 4 options ≤ 80 chars each, correct index, optional topic,
  optional difficulty (logit b in [-3,3], or label easy/medium/hard → -1/0/+1; default 0), optional
  explanation ≤ 400 chars. Import validates per row and is all-or-nothing on commit.
- **Selection:** max information at current θ, randomesque among top 5, no repeats within a ride until the
  bank is exhausted, then least-recently-seen. Endless: no stopping rule; the ride ends only on health 0
  or quit. EAP with N(0,1) prior after every answer.
- **Option order** is shuffled per presentation by the server (mapping stored); lane i = displayed option i.
  The correct lane is NEVER sent to the client before the answer.
- **Speed limit:** `limit_kmh = round_to_10(130 − (b+3)/6 · 80)` clamped [50,130]. Gate distance
  `= 260 m + 3 m × words(stem + options)` capped at 520 m. Server returns both per presentation; the
  client derives the timer from them. Server stores served_at and the client-reported response_ms.
- **Scoring:** correct = 100 × (1 + max(0, b)/3) + early-commit bonus up to 50 × (remaining distance
  fraction) when committed; timeout-correct gets no bonus; wrong = 0 and −1 pip; streak counter
  (×1.5 multiplier at streak ≥ 5). Score is cosmetic; θ uses correctness only.
- **Friendly scale:** `rating = clamp(round(1000 + 200·θ), 200, 1800)` (± 200·SE).
- **Calibration:** "Recalibrate" runs a few JMLE-style iterations over all responses in the bank (person θ
  per ride), centres item b to the bank's prior mean, shrinks items with < 20 responses toward their prior
  b; reports how many items moved and by how much.

## Demo seed (deterministic, bulk UNNEST inserts)
Three original banks, 40 items each, all written for this project with plausible difficulties and short
explanations: **Web & Systems Engineering**, **World Geography**, **Everyday Science**. Demo player
(template admin) with ~6 past rides so Results/Progress aren't empty.

## SCOPE BOX (hard caps)
- ≤ 40 API endpoints total incl. the template's auth (expect ~22–28). 5 screens + sign-in (above).
- ONE signature interaction: the Ride. Rendering, input, animation and timing are client-side; answer
  checking, θ, scoring, health, selection, speed limit are server-side. Prefetch: the answer response
  carries the next presentation so there is no pause.
- three.js lazy-loaded only on the Ride route. 60 fps target on a laptop; pixel ratio capped at 2.
- Accessibility: keyboard-only play, `1–4` lane keys, reduced-motion mode (no shake/FOV kick), an ARIA
  live region announcing question, options, lane changes and results; gate text also mirrored in an
  accessible DOM list; WebGL-unavailable error state.
- Testability: `?e2e=1` → fixed timestep and `window.__gatecrash` hooks (state, `advance(ms)`) so
  Playwright can drive a ride deterministically.
- OUT of scope: multiplayer, teachers/classes/rosters, multiple tracks or track editor, audio, gamepad,
  mobile touch controls (graceful "best on a keyboard" note), leaderboards, AI question generation,
  editing items in the UI beyond import (delete bank is fine), exports.

## Look & tone
Clean, bright, low poly: soft daylight sky gradient, rolling hills, pines, crisp white road markings,
saturated but friendly gate colours (one per lane, colour-blind-safe + letter labels). Playful but tidy UI
around it. Never say "Rasch" in player-facing copy except an "About the scoring" disclosure.
