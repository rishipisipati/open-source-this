# ADR-001 Gatecrash architecture (FROZEN 2026-11-27; v2 section FROZEN 2026-11-29)

**Status:** accepted. **Context:** one self-hosted player (10x = a household: ~10 users, ~50 banks, ~10k items,
~1M answers). Template stack unchanged: Axum + sqlx + Postgres, Svelte SPA, cookie sessions/CSRF/rate limit
(see TEMPLATE.md; auth is the template's, not redesigned). No queues, caches, workers or extra services: every
operation below is one request + one transaction and stays well under 100 ms at 10x (recalibrate under ~1 s).

## Boundaries
- **Server owns** (pure, unit-tested in `api/src/domain/`, adapted from `reference/cairn_engine`): answer checking,
  option shuffle, item selection, EAP θ/SE, scoring (points, early bonus, streak multiplier), health, end of
  ride, speed limit and gate distance, rating scale, calibration, import validation.
- **Client owns**: rendering (three.js, lazy on /ride), input, animation, the gate timer and pause (game time),
  reduced motion, a11y mirror. It reports `{lane, commit, response_ms}`; it never decides correctness.
- Contract: `openapi.yaml` (16 endpoints incl. 3 auth); one-line index in `endpoints.md`; tables in `schema.sql`
  (migration 0002). Backend validates real responses against the YAML (template `expect`).

## State ownership
| State | Owner | Where |
|---|---|---|
| Banks, items, b, counters | server | `banks`, `items` (n_responses/n_correct updated in the answer tx) |
| Ride HUD numbers (health, score, streak, θ, SE) | server | `rides` row; client shows what the last response said |
| Option order + correct lane | server only | `presentations.option_order`, `correct_lane` |
| Lane position, distance, speed, pause | client | memory; `response_ms` is game time sent with the answer |
| Pip default, key-hint dismissal, reduced-motion pref | client | localStorage (try/catch) |

## Ride state machine
`(none) --POST /rides--> active --answer, health>0--> active` (one open presentation at all times)
`active --answer, health=0--> ended(health)` · `active --quit--> ended(quit)` · `active --new POST /rides--> ended(abandoned)`.
- Invariants (DB-enforced): at most one active ride per user; at most one unanswered presentation per ride;
  answer columns all-null or all-set. The open presentation of an ended ride is never shown or scored.
- Endless: no stopping rule. Selection = max information at θ, randomesque top 5 (seeded rng per ride seed +
  seq), no repeats until the bank is exhausted, then least-recently-seen in this ride. Banks need >= 4 items.
- Answer tx: `SELECT ride FOR UPDATE` -> load presentation (404 if not in ride) -> if already answered:
  **replay** stored outcome, `replayed: true`, `next` = current open presentation (decision: idempotent 200,
  not 409, so a retried request after a dropped response cannot double-score or strand the client) -> if
  unanswered but ride ended: 409 `not-open` -> else score, EAP, update counters, end or select + insert next.
- Abandoned rides (tab closed) stay `active` until the next start; harmless, no reaper job.

## Correct answers never leak (cheating is not the threat model)
It is a self-quiz: a player who wants to cheat only fools themselves, so no anti-tamper, signed timers or
replay protection beyond idempotency. Still, the contract guarantees the answer is never visible early:
`Presentation` has no correct lane, b or explanation; `Outcome` reveals it only after the answer; results
list only answered gates; the items table never returns options/correct. `response_ms` is clamped to
wall time since `served_at` (cheap sanity), and only affects cosmetic score, never θ.

## Scoring and numbers
- Representation: θ, b, SE `double precision`/`f64`; points, score, health, ms, km/h, m `integer`. Rating
  `clamp(round(1000 + 200θ), 200, 1800)` and `rating_pm = round(200·SE)` are derived on read, never stored.
- `b_served` is frozen on the presentation: speed limit, points and that gate's EAP term never shift if the
  bank is recalibrated mid-ride. Speed `round10(130 - (b+3)/6·80)` in [50,130]; gate distance
  `260 + 3·words(stem+options)` capped 520.
- Points: correct = `100·(1 + max(0,b)/3)` + early bonus `round(50·remaining)` (boost only; remaining =
  `clamp(1 - (limit/3.6 · response_ms/1000)/gate_distance, 0, 1)`), ×1.5 when streak (incl. this gate) >= 5;
  rounded to integer. Wrong = 0 points, −1 health, streak 0. θ uses correctness only: EAP, N(0,1) prior, 61 nodes.
- Difficulty label: easy b < −0.5, hard b > 0.5, else medium.

## Calibration (POST /banks/{id}/recalibrate, synchronous)
Load all answered (ride, item, correct) for the bank (≤ ~200k rows at 10x: a few MB in memory). JMLE-style:
alternate ride θ (Newton step with N(0,1) prior so perfect rides stay finite) and item b (Newton step), up to
10 iterations or max |Δb| < 0.01; centre b to the bank's prior mean; items with n < 20 are shrunk
`b = (n·b̂ + 20·prior_b)/(n + 20)`; clamp [−4, 4]. `calibrated = n >= 20`. Report items moved (|Δb| > 0.05),
largest and mean shift. One tx with the bank row locked; concurrent answers just wait.

## Import (two-step, stateless)
`POST /banks/validate` (dry run) then `POST /banks?name=` with the same body; commit re-validates (no staging
table, no upload tokens) and inserts all rows in one tx (UNNEST) or returns 422 with `rows.<n>.<field>`.
Content types `text/csv` (RFC 4180, header required) and `application/json` ({items:[...]}); 1 MB body limit
(413, `DefaultBodyLimit` on these two routes only), 2,000 data rows (422); other content types 415.

## Flow -> endpoint (freeze gate: every screen has endpoints, every endpoint has a screen)
| Screen / flow | Endpoints |
|---|---|
| Sign-in, app boot, user menu | POST /auth/login, GET /auth/me, POST /auth/logout |
| Garage: cards, rating, last ride, Start | GET /banks, POST /rides |
| Ride: first gate, answer + prefetch, End ride, Ride again | POST /rides, POST /rides/{id}/answers, POST /rides/{id}/quit |
| Ride results: tiles, trace, topics, gates; Ride again | GET /rides/{id}, POST /rides |
| Banks list + upload drawer (validate, import, sample) | GET /banks, POST /banks/validate, POST /banks, GET /banks/sample.csv |
| Bank detail: header, items, Recalibrate, Delete, sample | GET /banks/{id}, GET /banks/{id}/items, POST /banks/{id}/recalibrate, DELETE /banks/{id}, GET /banks/sample.csv |
| Progress: bank select, tiles, chart, rides table -> results | GET /banks, GET /banks/{id}/progress, GET /rides/{id} |
Result: no orphan screens, no orphan endpoints. Gate passed.

## Top 3 risks at 10x (and why no new infrastructure)
1. **Answer-path latency** (the Ride must not stall): each answer loads the bank pool (≤ 2,000 items, ~100 KB)
   and the ride's seen set, reruns EAP over ≤ a few hundred answers. Sub-10 ms; prefetching `next` in the
   same response hides it entirely. Mitigation if ever needed: keep item columns narrow in the pool query.
2. **Recalibration on a big bank** holds a row lock for up to ~1 s and blocks that bank's answers briefly.
   Acceptable for a manual button; `b_served` keeps in-flight rides consistent. No job queue.
3. **Unbounded history**: `presentations` grows ~1M rows; indexes are all ride- or item-scoped, Progress caps at
   500 rides, results are per ride. Bank delete cascades through indexed FKs. Watch: GET /banks aggregates
   per bank over rides (index `rides_user_bank_started_idx`); fine for thousands of rides.

## v2 (Speedrun, timing, fluency, streak) - FROZEN 2026-11-29. Contract deltas: changes-v2.md; tables: schema-v2.sql (0003)
Still no queues/caches/workers: everything below runs inside the existing answer/start/read transactions. Pure rules go
in `domain/` (extend `ride.rs`; new `speedrun.rs`, `fluency.rs`, `streak.rs`), each unit-tested.
- **Selection (Classic).** Next item, in order: (1) a due rematch (`rematch_at_seq <= seq`, earliest due); (2) unseen
  items ranked by |P(θ̂, b) − 0.77| (≈ b = θ̂ − 1.2), randomesque top 5 (rng seed+seq, stream SELECTION); (3) earliest
  pending rematch even if not due; (4) after the bank is cleared (review): items not served in the last min(10, n/2)
  gates, same 0.77 rule. Pending rematch = an item whose latest presentation in this ride is wrong; a wrong answer sets
  `rematch_at_seq = seq + 3 + rng.below(3)` (stream REMATCH). Derived from the ride's rows: no queue table.
- **Selection (Speedrun).** Fixed order beats targeting (PBs must compare): (1) due rematch, (2) next unserved course
  item, (3) earliest pending rematch. Course = bank items by seq, Fisher-Yates with Rng(seed, 0, COURSE), first `size`
  (n ≤ 40: all, else 20). Default seed 1; "New course" = random 2..999999. No courses table: items are immutable after
  import, so (bank, seed) is enough; `par_ms`/`target_count` are frozen on the ride. (If item editing ever lands, add one.)
- **θ / pips.** EAP uses every answer except rematch gates (re-asking right after feedback would inflate θ). Pip regen:
  after a correct answer, if streak % 3 = 0 and health < pips then health + 1 (`events.pip_restored`).
- **Finish line.** cleared_count = distinct target items correct ≥ once. Classic: the clearing answer sets `cleared_at`,
  `events.finish_line`, and still serves `next`; "Keep riding" just uses it (review), "Finish" calls POST quit, which
  ends a cleared ride as `finished` (no new endpoint). Speedrun: the clearing answer ends the ride `finished`, next = null.
  R restart = POST /rides on the same course; the old run becomes `abandoned` and never reaches records.
- **Timing model.** Only the server clock counts. One open presentation at a time (v1 invariant kept); the "prefetched"
  next gate is inserted in the same tx as the previous answer, so `served_at` = previous `answered_at` (same now()).
  `opened_at = served_at + 1 s` (fixed lead = the ~1 s blitz to the previous gate; the card shows on crossing).
  `gate_ms = clamp(answered_at − opened_at − min(paused_ms, wall), 300, timeout_ms)`, `timeout_ms = cruise time to the
  gate + 1 s`. Client reports `paused_ms` (pause, finish overlay) - trusted, like response_ms: self-quiz threat model.
  Speedrun wrong = +5,000 penalty. `official_ms = Σ(gate_ms + penalty_ms)` kept on the ride. Why not an `opened` POST:
  one more round trip per gate and a second clock source; the fixed lead is simpler and prefetch can't skew it.
- **Splits.** k = ceil(n/5); split i ends at the answer where cleared_count first reaches min(i·k, n) (≤ 5 splits,
  "every fifth of the course cleared"). `split_ms[]` stores cumulative official_ms per boundary. Live delta = elapsed −
  PB's split_ms[i] (index lookup at the boundary only). Sum of best = Σ_i min over finished runs of split duration i.
- **Medals.** par_ms = Σ course items round((words(stem + 4 options) / 2.5 + 1) · 1000), words = whitespace tokens (same
  counter as gate distance). Diamond < par, Gold ≤ 1.2·par, Silver ≤ 1.5·par, Bronze ≤ 2·par.
- **Records.** Derived from finished Speedrun rides (partial index `rides_records_idx`): attempts = finished runs, PB =
  min official_ms, medal from PB, SOB from split_ms. Titles at finish: clean_run (penalty 0), blitz (every gate boost and
  gate_ms < 2 s), comeback (PB on attempt ≥ 3). **Ghost** = the PB ride's presentations (seq, cumulative gate_ms +
  penalty_ms): no blobs, ≤ ~60 rows read per request; the client fetches it once per course and reuses it on R restart.
- **Fluency** (`item_fluency`, upsert in the answer tx): fast = correct ∧ gate_ms ≤ (words/2.5 + 1.5) s. learned_at on
  first correct; fast_rides counts distinct rides with a fast correct → fluent_at at 2; locked_at on a fast correct
  ≥ 3 days after fluent_at. No demotion. θ unaffected. v1 correct answers backfill as Learned.
- **Streak / tz.** Client sends an IANA tz on POST /rides (stored, validated against `pg_timezone_names`; DST-safe,
  unlike an offset) and may pass `?tz=` to GET /garage. Credit = the answer that makes a ride's 5th gate (any mode, any
  later ending): local day D vs last_day L: D = L no-op; D = L + 1 → +1; gap g = D − L − 1 ≤ freezes → freezes −= g, +1;
  else current = 1. Read-time view (no cron): broken streak reads 0, freezes net of missed days. Freezes: +1 per ride on
  Classic bank cleared or a Speedrun medal step-up (incl. first medal), max 3.
- **Curve** = sign · clamp((b_served + 2) / 5, 0, 1), 0.05 steps, sign from Rng(seed, seq, CURVE). **Nudge** (first
  match): PB within 15 % of next medal ("Your ghost on X is 4 s from Gold") → streak at risk → most learned-not-fluent.

| Screen / flow (v2) | Endpoints |
|---|---|
| Garage: mode picker, course, streak + freezes, nudge, Start | GET /banks, GET /garage, GET /banks/{id}/courses, POST /rides |
| Ride Classic + Speedrun HUD, lane strip, splits, ghost, R restart, Finish choice | POST /rides, POST /rides/{id}/answers, GET /banks/{id}/courses/{seed}/ghost, POST /rides/{id}/quit |
| Run card / Classic end, Ride results | GET /rides/{id} (run, gates), POST /rides (ride again / new course) |
| Banks + bank detail (fluency stars, sort by fluency) | GET /banks, GET /banks/{id}, GET /banks/{id}/items (+ v1 import/recalibrate/delete) |
| Progress | GET /banks, GET /banks/{id}/progress, GET /rides/{id} |
| Trophy room (/trophies): medals, PB, next medal, run chart, fluency, titles | GET /trophies |
Gate: every v2 screen has endpoints; the 4 new endpoints each serve a screen. 20 endpoints total.

**Risks at 10x (v2).** (1) Answer tx grows (fluency upsert, streak row, PB split lookup, finish aggregates): all PK or
`rides_records_idx` lookups over ≤ thousands of rows - still < 10 ms; keep it one tx. (2) Latency inflates official time:
RTT beyond the 1 s lead adds to the gate (fine on a household LAN; the lead is one constant to retune). (3) Trophy room
fans out over ~50 banks × courses × 50 runs: one query on the partial index + one fluency GROUP BY, assembled in Rust.
(4) Rematches add ~20 % presentations; indexes stay ride-scoped. (5) The immutable-items assumption behind seed-only courses.
