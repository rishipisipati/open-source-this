# 01 — Brief v2: Gatecrash Speedrun (APPROVED plan, 2026-11-29)

Builds on the existing, working v1 (read 00-brief.md for the base game; this brief overrides it where they
differ). Goal: clearing a bank fast and clean is what kids are proud of. Everything is earned by play; nothing
is sold. No parent-enforcement UI. Domain logic stays in the Rust API.

## A. Core loop fixes (all modes) — MUST
1. **Targeting 75–80% success.** Selection picks items whose P(correct at θ̂) is closest to 0.77 (b ≈ θ̂ − 1.2),
   randomesque among top 5; no repeats until exhausted. (Classic + Speedrun.)
2. **Pip regen (Classic):** every 3 correct in a row restores 1 pip (max = starting pips).
3. **Blitz:** commit (↑/W/Space) boosts the bike to reach the gate in ~1 s from any distance (client animation;
   server time is what counts). Correct → NO explanation toast, next question immediately. Wrong → one-line
   "why" shown ~2 s, full text (v1 truncated it).
4. **Shorter gaps:** straight between gates 2.5 s → ~0.8 s; question card for the next gate appears at once.
5. **Rematch gates:** a missed item re-enters the queue 3–5 gates later. Classic: rematches have priority over
   new picks when due. "Bank cleared" = every item in the bank/course answered correctly at least once → finish
   line (Classic too: celebrate, then the ride may continue as endless review or end — player chooses).
6. **No A–D letters on gates.** Gates show answer text only (bigger). Letters stay internal and in the
   accessible mirror list. 1–4 keys still work. Add a bottom **lane strip**: the 4 answers aligned with lanes.
7. **Gates at true distance** (remove the visualAhead cheat) — readability now comes from the lane strip.
   Smaller, lower rider; calmer speed lines (no full-screen vertical lines); kinder end screen.

## B. Speedrun mode — MUST
- Garage offers **Classic** (endless, pips) and **Speedrun**.
- **Course:** whole bank if ≤ 40 items, else a fixed 20-item course; course = (bank, seed) with a fixed item
  order. Default seed per bank is stable (so PBs compare); "New course" picks another seed.
- **No health.** Wrong gate: +5 s penalty, item returns 3–5 gates later (rematch). Finish when every course item
  has been answered correctly once.
- **Server-timed:** server stamps opened_at (gate served/approach start acknowledged) and answered_at; official
  time = Σ per-gate (answered_at − opened_at), each clamped to [0.3 s, gate timeout] + penalties. Client time is
  display only. Pause hides the question and doesn't count (time only accrues inside open gates).
- **R** restarts instantly; abandoned runs never appear in records.
- **Splits:** course split by topic (in course order: a split ends when the last item of that topic in the
  initial order is first cleared — simpler: split boundaries every ceil(n/5) cleared items; Arch decides, keep
  it explainable). HUD shows live delta vs PB at each split (green ahead / red behind). Sum of best splits.
- **PB ghost:** translucent rider replaying the PB run's per-gate timeline on the same course.
- **Medals:** par = Σ over course items (words(stem+options) / 2.5 s⁻¹ + 1 s). Bronze ≤ 2× par, Silver ≤ 1.5×,
  Gold ≤ 1.2×, Diamond < par.
- **Run card** finish screen: time, medal, PB delta, splits, newly Fluent count, rider title earned; "Save image"
  (client-side canvas → PNG download). No in-app social feed.
- **Trophy room** (garage section or screen): per bank medal, PB, next-medal target ("Gold 2:58 — 9 s away"),
  chart of run times over attempts, fluency bar.
- **Rider titles** (cosmetic): Clean Run (no penalties), Blitz (every gate committed < 2 s), Comeback (PB on
  3rd+ attempt).

## C. Fluency — MUST
Per player×item: New → Learned (correct once) → Fluent (correct within fluent_time on 2 separate rides/runs)
→ Locked in (fluent again ≥ 3 days after becoming Fluent). fluent_time = words/2.5 + 1.5 s, measured as server
answer time. Fluency bar per bank (e.g. 31/40 Fluent). Rating (θ) stays correctness-only.

## D. Streak — MUST (small)
Daily streak: any finished run/ride with ≥ 5 gates that day (server date, user's TZ offset sent by client)
counts. Streak freezes: +1 per medal step-up or bank cleared (max 3); a missed day consumes a freeze
automatically. Garage shows flame + count + freezes. Friendly in-app garage line only (e.g. "Your ghost on
<bank> is 4 s from Gold").

## E. World & sound — MUST: sound; SHOULD: curves, wildlife
- **Sound** via WebAudio, procedurally generated (no files): engine pitch ~ speed, gate whoosh, correct chime,
  wrong thud, split beep (two tones), finish fanfare. `M` mutes (persisted in localStorage, try/catch).
- **Curves (SHOULD):** road curvature ∝ item difficulty (server supplies `curve` in [−1,1] per presentation,
  derived from b and seed); speed limit = safe speed; blitzing a tight curve → skid wobble costing ~0.5 s
  (the server doesn't model it; it's in the client's display only and adds real time because the gate is
  reached later — keep it simple and fair).
- **Wildlife (SHOULD):** birds crossing sky, deer/rabbits roadside, occasional fox/hawk; rarer on harder
  courses. Scenery only.

## Out of scope this run
Crates/cosmetics, push/email nudges, sibling profiles/leaderboards, read-aloud kids mode, new starter banks,
multiplayer.

## Acceptance (lead re-runs web/tests/playtest with updated bots)
1. Simulated learner answering per the Rasch model at true θ = 0 (bank-average ability), Classic: ≥ 20 gates per ride on average (v1 equivalent: 9).
2. Fast decider: ≤ 4 s per gate on average (v1: ~12.6 s).
3. Expert bot clears the 40-item bank in Speedrun in < 4 min; 2nd run shows a ghost and coloured splits.
4. Struggling bot finishes a Speedrun course (with penalties).
5. All existing checks green: cargo test/clippy, svelte-check, lint, build, e2e + axe, smoke.
Budget note: endpoints ≤ 40 total (v1 has 16; aim ~22).
