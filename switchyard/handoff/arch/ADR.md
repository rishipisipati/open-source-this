# ADR-001: Switchyard architecture (frozen contract v0.1)

**Status:** accepted · **Contract:** `openapi.yaml` (26 operations incl. 3 auth) · **DB:** `schema.sql` (= migration 0002)
**Scale it must survive (10x):** ~500 users, ~100k profiles, a few million events. That is one Postgres plus one API
process. No queues, caches, workers or extra services: everything below runs in the template's Axum binary. Auth, sessions, CSRF, rate limiting and errors are the template's (TEMPLATE.md); nothing here changes them.

## 1. Boundaries
- **All domain logic lives in `api/src/domain/` as pure functions** (no sqlx, no clock, no RNG state; time and data are arguments):
  `graph` (validate -> `GraphValidation`, issues pinned to node ids/ports), `rules` (RuleGroup eval -> bool + predicate texts),
  `template` (parse/render `{{ var | default: "x" }}`, errors with line/col), `guardrails` (cap + quiet hours decision),
  `engine` (the step function), `simulator` (seeded synthetic profiles/events; `seed_demo` uses the same generator),
  `stats` (holdout uplift + CI), `hash` (holdout assignment).
- `store/*` loads/saves rows; `http/*` maps DTOs. The **frontend computes nothing**: counts, shares, rates, CI, validation,
  rendering and traces all come from the API; the UI formats (fraction -> "%") only.
- **The engine** is one function shared by simulate and the live runner, so preview == production:
  `step(graph, &mut EnrollmentState, Input::{Event(e) | Wake(t)}, &Ctx{now, profile, guardrails, cap_ledger, seed, journey_id}) -> Vec<Effect>`
  where `Effect` is `Move{to, port}`, `Send{template, rendered}`, `Suppress{reason, caused_by}`, `Defer{until}`,
  `Schedule{wake_at}`, `Exit`, `Convert`, each carrying its `TraceStep`. Simulate folds effects into counters; the runner
  writes them (enrollments, enrollment_steps, outbox). Live trace = stored steps; simulated trace = the same steps in memory.

## 2. State ownership
| State | Owner (table) | Written by | Notes |
|---|---|---|---|
| Profiles + attributes | `profiles` | `POST /api/events` (traits upsert) | hot typed columns: email, phone, names, timezone, signed_up_at; rest in `attributes` jsonb |
| Events | `events`, `event_types` | ingest only (append) | `processed_at` set by the runner |
| Draft graph | `journeys.draft_graph` + `draft_revision` | `PUT /journeys/{id}` | invalid drafts are allowed; 409 on stale revision |
| Published graphs | `journey_versions` | publish only | immutable (trigger); enrollments pin `(journey_id, version)` |
| Live position per profile | `enrollments` | runner only | one active per (journey, profile); `wake_at` / `waiting_event` |
| Trace journal | `enrollment_steps` | runner only | append-only |
| Deliveries | `outbox` | runner (insert), dispatcher (queued -> sent) | unique (enrollment_id, node_id) = idempotency |
| Guardrails | `guardrails` singleton | `PUT /api/guardrails` | read per request / per tick (one row) |
Publish: new entries use the new version; in-flight enrollments finish on the version they entered (`previous_version_active`). Pause: no entries, no advancing; on resume overdue wakes run on the next tick and guardrails are re-checked at send time.

## 3. Numbers
- Counts are `i64` integers end to end. Rates/shares are computed server-side as `f64` and rounded to 4 decimals at the DTO.
- Uplift = p_treat - p_held (conversion = goal event within `goal.within_days` of entry). 95% CI by **Newcombe's hybrid
  score interval** (Wilson score per arm, combined; method 10). Correct at small n and near 0/1, unlike Wald.
  `sufficient_data=false` if an arm has < 30 profiles (UI shows the CI greyed and says so); `uplift=null` with no goal or an empty arm.
- Branch share = edge count / source node entered. Never a bare percentage without its count in the UI.

## 4. Determinism
- Holdout: `held = u64(sha256(profile_id ‖ journey_id ‖ seed)[0..8]) % 10_000 < percent * 100`. Same profile, journey and
  seed -> same arm in simulate and live; changing the seed reshuffles. (sha2 is already a dependency.)
- Simulator: `ChaCha8Rng::seed_from_u64(seed)`; same (profiles, seed, graph, guardrails) -> byte-identical result.
  Simulator profile ids are indices 1..N (`trace_profile_id`).
- Real replay pins `now` once per request; window = [now - 14 d, now]. Profiles are independent (cap ledger is per profile),
  so replay order is (profile_id, ts, event id) and results do not depend on scheduling.
- Known limitation: replay uses *current* profile attributes (no attribute history). Documented in the rail tooltip.

## 5. Simulate performance budget: < 300 ms for 14 d of ~5k profiles / 120k events
1. One ordered range query on `events_ts_idx` (index-only: ts, profile_id, name; no props) -> `Vec` of <= 120k rows (budget assumes all seed events fall in the window).
   Event names are interned to `u16` on load. Plus one query each for profiles (5k rows, hot columns + attributes),
   segments referenced by the graph, and other journeys' outbox rows in the window (cap ledger seed).
2. Group by profile in Rust, run the engine per profile in memory; no allocation per step beyond counters; trace kept only
   for `trace_profile_id` and the first 25 candidates. Expected: ~60 ms DB + ~40 ms CPU, well inside 300 ms.
3. A per-process `tokio::Semaphore` (= CPU count) bounds concurrent simulations; extra requests wait, they are not rejected.
   The client debounces 150 ms and aborts stale requests (AbortController), so typing does not stack work.
**At 10x** (50k active profiles, ~1.2M events in 14 d): load becomes ~1 s and ~40 MB. Change then: replay a deterministic
hash-sample of profiles (e.g. 10k, by the same sha256 order) and report `profiles_replayed < profiles_total` (already in
the contract, shown in the rail) instead of adding a cache. Counts stay exact for the sample, never extrapolated silently.

## 6. Live runner
- `tokio::time::interval(10 s)` task in the API process (like the template's hourly session purge), one transaction per batch:
  1. **Events**: `SELECT … FROM events WHERE processed_at IS NULL ORDER BY id LIMIT 1000 FOR UPDATE SKIP LOCKED`;
     for each: entries (live journeys whose entry trigger matches + segment eval), waits (`enrollments_waiting_idx`),
     goals (set `converted_at`); then `processed_at = now()`.
  2. **Due**: `SELECT … FROM enrollments WHERE status='active' AND wake_at <= now() ORDER BY wake_at LIMIT 500 FOR UPDATE SKIP LOCKED`
     (skips paused journeys); step each, write effects.
  3. **Segment-only entries** (trigger_event null, e.g. Win-back): evaluated hourly over profiles not already enrolled.
  4. **Dispatcher**: queued outbox -> sent (no-op provider; the outbox is the integration point for real providers).
- Idempotent: outbox `UNIQUE (enrollment_id, node_id)` + `ON CONFLICT DO NOTHING`; enrollment row lock serialises a profile;
  SKIP LOCKED makes two API replicas safe. Cap check counts the profile's queued+sent outbox rows in the window inside the
  same transaction (`outbox_profile_created_idx`).

## 7. Top 3 risks at 10x
1. **Simulate latency** (load grows linearly with 14 d events). Mitigation in §5: hash-sampled replay, already in the contract.
   Watch `meta.elapsed_ms` (logged per request) and p95 > 300 ms.
2. **Segment preview / list counts** evaluate rules in Rust over all profiles + windowed events (~100k profiles, up to 90-day
   windows of one event name). Mitigation: load only the event names the rules reference via `events_ts_idx`; if p95 > 500 ms,
   add an hourly `profile_event_daily (profile_id, name, day, n)` rollup table — still Postgres, still one engine.
3. **Runner throughput / ingest bursts**: a 50k-event import produces 50 batches of 1000 at 10 s each (~8 min lag). Mitigation:
   the tick loops while a batch was full (drains backlog immediately); lag = oldest `processed_at IS NULL` age, logged.
   Outbox and enrollment_steps grow ~10 rows per enrollment: millions of rows are fine with the listed indexes; add a retention
   purge (completed > 180 d) next to the session purge if needed.

## 8. Flow -> endpoint (gate: every screen has endpoints, every endpoint has a screen)
| Screen / flow | Endpoints |
|---|---|
| Sign-in, app boot | POST /auth/login, POST /auth/logout, GET /auth/me |
| 1 Journeys list, `n` new journey | GET /journeys, POST /journeys |
| 2 Canvas load / autosave | GET /journeys/{id}, PUT /journeys/{id} |
| 2 Simulation rail, node/edge counts, uplift, trace overlay (T) | POST /journeys/{id}/simulate (+ GET /profiles?q for the picker) |
| 2 Publish, pause/resume, version history | POST /journeys/{id}/publish, POST /journeys/{id}/status, GET /journeys/{id} (versions[]), GET /journeys/{id}/versions/{v} |
| 2 Node drawer selects + previews | GET /segments, GET /templates, GET /catalog, GET /guardrails, POST /templates/preview |
| 3 Segments list, builder, live count + samples | GET /segments, POST /segments, PUT /segments/{id}, POST /segments/preview, GET /catalog |
| 4 Messages: templates + preview | GET /templates, POST /templates, PUT /templates/{id}, POST /templates/preview, GET /profiles?q |
| 4 Guardrails panel | GET /guardrails, PUT /guardrails |
| 5 Profiles table, detail, trace drawer | GET /profiles, GET /profiles/{id}, GET /profiles/{id}/trace?journey_id |
| Ingest (README demo, seed, smoke) | POST /events |
Gate result: PASS. All 5 screens + sign-in covered; all 26 operations used by a screen (POST /events by the ingest flow). Absent (no screen asks for them): delete journey/segment/template, single-template/segment GET, outbox list.
