# ADR-001: Stile architecture (frozen 2026-12-10)

Status: accepted. Contract: `openapi.yaml` (23 endpoints), `endpoints.md`, `schema.sql` (-> `api/migrations/0002_domain.sql`).
## 1. Boundaries (one binary, one Postgres, nothing else)
- `api/src/domain/` pure Rust, no IO, no async, no sqlx: `rational` (i64 checked), `parser` (char positions),
  `normalize` (side -> a·x + b), `equivalence` (solution sets incl. all/none), `classify` (StepKind + skill),
  `misconceptions` (7 rules, ordered, JIT text), `ideal` (strategy: distribute, combine per side, x-terms left,
  constants right, divide; drives hints and expected skill), `bkt` (update + fold with trace arithmetic),
  `selection` (template choice + reason), `generator` (template DSL, seeded), `simulator` (hidden states ->
  next action). Every function deterministic given inputs (RNG passed in). Unit-tested without a DB.
- `api/src/store/`: SQL only (problems, events, mastery, classes, templates, sim). No rules.
- `api/src/http/`: extract, authorize role, call store + domain, map to DTOs in `model.rs`. Handlers stay thin:
  a step submit is "load problem FOR UPDATE -> domain::check -> store::append". The simulator calls the same
  service function (`service::submit_step`, `service::request_hint`) as the HTTP handlers, minus HTTP.

## 2. Auth and roles
Template unchanged: `users` + argon2id, server-side sessions (sha256 token hash) in an HttpOnly SameSite=Lax
cookie, Origin-check CSRF, login rate limit. Add `users.role` (student|teacher, default student) and
`users.is_simulated`. Two extractors on top of `CurrentUser`: `Student` and `Teacher` (403 `forbidden` on the
wrong role). Ownership: teacher must own the class; student must own the problem; both answer 404 (no leak).
Simulated users get a random unguessable argon2id hash (one hash shared is fine), so they cannot log in.

## 3. State ownership
Server owns every computed value: parse/pretty print, equivalence, verdicts, messages, explain text, hints,
P(L), flags, selection reason, generated instances and paths. The frontend never parses or evaluates math;
it renders `display` strings and keeps only UI state (input text, filter, selected cell, drawer open).
`step_events` is the source of truth. `mastery` and `problems` counters are caches written in the same
transaction as the event and rebuildable from the log.

## 4. Numeric representation
- Engine: `Rational { num: i64, den: i64 }`, den > 0, always reduced (gcd), every op `checked_*`; overflow ->
  `DomainError::Overflow` -> 422 type `overflow`. Decimals parse exactly (0.25 -> 1/4). No floats in math.
- JSON: `Rational {num, den, display}` everywhere a math value leaves the server (solutions, explain).
  Equations travel as `Equation {text, display}`; `display` uses U+2212 and keeps the user's literals.
- BKT probabilities are f64 (JSON numbers), rounded to 4 decimals in responses; never mixed with rationals.

## 5. Step submit (the hot path) and concurrency
One transaction: `SELECT problem FOR UPDATE` (serializes double submits; `line_no != next_line_no` -> 409),
domain check against `current_line`, `SELECT skills ... FOR SHARE` for the observed skill, insert event,
update problem counters (`next_line_no`, `steps_count`, `errors_count`, `bottom_out`, `last_event_at`,
`current_line`, `solved_at`), upsert `mastery` if the event is the first on its line. Observation rule: first
event on a line is the observation; accepted -> correct for the credited skill (`multi` credits the expected
skill); rejected or hint -> incorrect for the expected skill; `no_progress` is neither. When solved, run
selection (read-only) to fill `next_reason`; `POST .../problems` re-runs it and generates the instance.
Hints: every newly revealed level is an event (`kind = hint`). DECISION: per the brief, a hint of any level
that is the first event on a line counts as incorrect (`counted: true` in the response). The spec copy says
only level 3 "counts as a hint"; FRONTEND should word level 1-2 honestly using `counted`.

## 6. BKT parameters and heatmap recompute
`PUT /api/skills/{id}/params`: one transaction, `SELECT skill FOR UPDATE` (waits for in-flight steps holding
FOR SHARE), update params, then stream `step_events WHERE obs_skill_id = $1 ORDER BY user_id, id` (partial
index), fold per user in Rust, bulk upsert `mastery` via UNNEST. ~12k observations per skill at 10x: tens of
ms. The heatmap reads `mastery` only, so the next `GET .../mastery` shows the recomputed values. The trace
endpoint always folds the log on the fly with current params, so trace and heatmap cannot disagree.

## 7. Simulator
One tokio task per running class, held in `AppState.sims: Mutex<HashMap<class_id, (JoinHandle, CancellationToken)>>`.
Tick every 2 s: RNG per tick = `ChaCha8Rng::seed_from_u64(splitmix64(seed ^ class_id << 32 ^ tick))`, so
tick n is reproducible after a restart; for each of the 24 `sim_students` due by `pace`, the domain
simulator picks an action from hidden state (correct ideal step, a misconception rule applied to the ideal
step, a hint, or nothing) and calls the same service functions as HTTP (same transaction, same log).
Hidden states learn (update `sim_students.hidden`), `ticks` increments per tick. Stops on PUT running=false,
on the graceful shutdown signal (cancel all tokens, await, set `running = false`), and boot resets any
`running = true` left by a crash. Seed history: `seed_demo` runs N ticks synchronously with a fixed seed and
backdated clock (`now` passed into the service), so the demo has days of deterministic data.
Single API replica assumed; if ever scaled out, take `pg_try_advisory_lock(class_id)` in the task.

## 8. Polling, not SSE
Class live polls `GET /live` every 3 s; flags are computed at read time from `problems.last_event_at`,
`errors_count`, `bottom_out`. One teacher x 1 class = 0.33 req/s; even 20 teachers is ~7 req/s of one
indexed query over <= 30 students. SSE would add connection lifecycle, proxy buffering config in nginx/ALB
and reconnect logic for no user-visible gain at 3 s granularity. Parse preview and template preview are
debounced POSTs (150 / 300 ms), pure CPU, no DB writes (session touch is already throttled by the template).

## 9. Top 3 risks at 10x (~500 users, ~100k events) and mitigations
1. Hot path latency under a full class submitting at once (30 students, bursts, simulator ticking 24 more).
   Mitigation: one short transaction per step, row lock on one problem only, no table scans (indexes in
   schema.sql), pool size 10; engine work is microseconds. Load-test target: p95 < 50 ms at 50 steps/s.
2. Parameter replay holding the skill lock while students submit. At 10x it is ~12k rows (< 100 ms), steps
   on that skill wait at most that long. Mitigation: replay reads via the partial index and writes with one
   UNNEST upsert; if it ever exceeds 1 s, replay outside the lock and swap with a version check.
3. Engine abuse: pathological input (deep parentheses, huge literals) on a debounced endpoint called per
   keystroke. Mitigation: 200-char limit, nesting depth limit 32 in the parser, checked i64 -> 422, request
   body limit; parse is CPU-bounded and allocation-light. Not a reason for caches or a separate service.

## 10. FLOW -> ENDPOINT (gate: every interaction has an endpoint, every endpoint has a screen)
| Screen | Interaction | Endpoint(s) |
|---|---|---|
| App shell | Boot, nav by role; sign out | GET /api/auth/me; POST /api/auth/logout |
| Sign in | Load (demo hint); submit, redirect by role | GET /api/meta; POST /api/auth/login (User.role) |
| Workspaces | Load cards, skill bars, Continue card; Try again / Reload | GET /api/workspaces |
| Workspaces | Continue problem / Open / Start / Review workspace | navigate -> GET /api/workspaces/{id} |
| Solver | Load problem, transcript, hints, skill rail | GET /api/workspaces/{id} |
| Solver | Start first problem; Next problem (n) | POST /api/workspaces/{id}/problems |
| Solver | Typing preview (150 ms) | POST /api/parse |
| Solver | Enter submits line (verdict, bars animate, solved panel) | POST /api/problems/{id}/steps |
| Solver | ? / h / Show hint; Show the next line (level 3) | POST /api/problems/{id}/hints |
| Solver | Skill bar -> explain trace drawer | GET /api/skills/{id}/trace |
| Solver | Esc clear, ArrowUp recall (from lines[].input) | client only |
| Class live | Load / change class: select, cards, simulator button; poll 3 s | GET /api/classes; GET /api/classes/{id}/live; GET /api/classes/{id}/simulator |
| Class live | Filter All / Struggling / Idle (1, 2, 3) | client only (counts in /live) |
| Class live | Start / Stop simulator (header or empty state) | PUT /api/classes/{id}/simulator |
| Class live | Card -> drawer step log | GET /api/classes/{id}/students/{sid}/steps |
| Skills report | Load heatmap, params editor, class select | GET /api/classes; GET /api/classes/{id}/mastery |
| Skills report | Cell -> student trace drawer | GET /api/skills/{id}/trace?student_id= |
| Skills report | Select skill header -> editor values | client only (skills[].params in /mastery) |
| Skills report | Save parameters; Reset to defaults (sends defaults) | PUT /api/skills/{id}/params, then GET /mastery |
| Templates | Load list and workspace tabs | GET /api/templates |
| Templates | Select template; New template (n) | client only |
| Templates | Edit -> preview 5 instances (300 ms); Try again | POST /api/templates/preview |
| Templates | Save template (Ctrl+S) | POST /api/templates or PUT /api/templates/{id} |
| Templates | Delete template (ConfirmDialog) | DELETE /api/templates/{id} |
Endpoints with no screen: none (all 23 appear above). Interactions with no endpoint: none.
## 11. Notes for lanes
- BACKEND: copy schema.sql to `api/migrations/0002_domain.sql`; ship the ~12 starter templates in
  `0003_starter_templates.sql` (every install needs them, not only demo). `seed_demo`: set the demo admin's
  role to teacher, create `student@stile.dev`, 2 classes x 24 simulated students, run the seeded sim history.
  Add `role` to `model::User`. Every operation needs an `expect(..)` test (contract_coverage).
- FRONTEND: `npm run gen:api`; render only `display` strings; `Rational.display` for math numbers;
  P(L) formatting (".41") is presentation, not math, and is allowed in TS.
