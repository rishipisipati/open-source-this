# ADR-001 Gatecrash architecture (FROZEN 2026-11-27)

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
