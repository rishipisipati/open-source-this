# Contract changes v1 -> v2 (FROZEN v2, 2026-11-29)

Sources of truth: `openapi.yaml` (0.2.0, 20 operations), `endpoints.md` (lines marked (v2)), `ADR.md` section "v2"
(rules), `schema-v2.sql` (= `api/migrations/0003_v2.sql`, copy verbatim). Lint: redocly valid; Prism mock serves all.

## Shape changes that can break v1 code (read these first)
| Change | Why | Who must act |
|---|---|---|
| `Ride.pips`, `Ride.health` become `integer \| null` (null in Speedrun) | Speedrun has no health; a fake pip count would lie in the HUD and Progress | FE: HUD/Results/Progress must handle null; BE: `Option<i32>` |
| `Ride.end_reason` enum gains `finished` | Speedrun completion and Classic "Finish" after the finish line are neither quit nor health | FE: end-screen copy/switches; BE: enum + quit handler |
| POST /rides/{id}/quit returns `end_reason: finished` (not `quit`) when `cleared_at` is set | Classic finish choice without a new endpoint | FE: Finish button = quit call |
| `AnswerResult` gains required `events`; `RideSummary` gains required `run` | live-only effects / run card | BE must always send them (empty/null values in Classic) |
| `Outcome`/`GateResult`, `Presentation`, `Ride`, `Bank`, `Item` gain required fields (below) | additive, but `expect()` validates bodies: BE tests fail until every field is returned | BE |
| Item selection changes (target P = 0.77, rematches, review) and θ skips rematch gates | brief A1/A5 | BE: update `ride.rs` tests that pinned v1 picks |

## Additive changes
- **POST /rides** request: `mode` (classic default), `seed` (1-999999, Speedrun; default 1), `new_course` (server
  picks a seed), `tz` (IANA; stored for the streak). `pips` ignored in Speedrun. 422 for unknown tz or seed + new_course.
- **POST /rides/{id}/answers** request: `paused_ms` (default 0). Response `outcome` + `gate_ms`, `penalty_ms` (0|5000),
  `rematch`, `rematch_in` (3-5|null); new `events` {pip_restored, finish_line, split, fluency, freeze_earned}
  (all false/null on a replay - read state from `ride`).
- **Presentation** + `timeout_ms`, `curve` (-1..1), `rematch`. Still never correct lane / b / explanation.
- **Ride** + `mode`, `course` {seed,size,par_ms,is_default}|null, `target_count`, `cleared_count`, `cleared_at`,
  `official_ms`, `penalty_ms`, `split_ms[]` (cumulative), `titles[]`.
- **GET /rides/{id}** + `run` {medal, attempt, is_pb, pb_before_ms, pb_delta_ms, splits[Split], sum_of_best_ms,
  next_medal, newly_fluent, fluency, titles}; gates gain the Outcome timing fields.
- **Bank** + `fluency` {new,learned,fluent,locked}. **Item** + `fluency` level; items `sort` accepts `fluency`.
- **New endpoints (4):** GET /api/garage?tz= (streak + nudge), GET /api/banks/{id}/courses (course picker, records,
  run history), GET /api/banks/{id}/courses/{seed}/ghost (PB timeline), GET /api/trophies (trophy room).
- New schemas: Mode, Seed, Tz, Medal, Title, FluencyLevel, FluencyCounts, CourseRef, MedalTimes, MedalTarget,
  CourseRecord, RunPoint, Course, CourseList, Split, GateEvents, RunSummary, GhostGate, Ghost, Streak, Nudge, Garage,
  Trophies. Parameters: Seed (path), Tz (query). Tags: garage, records.

## Database (0003, additive + backfill)
- rides: mode (default classic), course_seed, par_ms, target_count, cleared_count, cleared_at, official_ms,
  penalty_ms, split_ms[], titles[], freeze_earned; pips/health nullable; end_reason + finished; shape CHECKs.
- presentations: opened_at (= served_at + 1 s), timeout_ms, curve, is_rematch, paused_ms, gate_ms, penalty_ms,
  rematch_at_seq; v2 answer columns all-null-or-set.
- New tables: item_fluency (PK item_id,user_id), player_streaks (PK user_id). New index: rides_records_idx (partial).
- Backfill: v1 rides = classic, target = bank size, cleared = distinct correct items, official = Σ clamped response_ms;
  presentations opened_at = served_at, gate_ms = clamp(response_ms); v1 correct items become Learned. Verified on a
  scratch DB with v1 rows (0001 + 0002 + 0003 apply cleanly).

## Lane notes
- **Backend:** follow ADR v2 exactly (selection order, timing formula, split rule, medal thresholds, fluency, streak
  credit at the 5th gate, freeze cap 3, nudge order). Add `expect()` tests for the 4 new operations (contract_coverage).
  Seed demo data with a few finished Speedrun runs so Trophies/ghost/courses are non-empty.
- **Frontend:** `npm run gen:api`. Send `tz` on every POST /rides and `?tz=` on GET /garage. Show the next card when
  the answer response arrives (the server's 1 s lead covers the boost); add pause + overlay time to `paused_ms`.
  HUD clock is display only - resync to `ride.official_ms` after each answer. Ghost: fetch once per course, position =
  last ghost gate with t_ms <= your official clock. Split colours from `events.split.pb_delta_ms` (< 0 green).
