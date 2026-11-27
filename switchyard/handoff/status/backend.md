# backend status (2026-11-26) — DONE
- DONE: migration api/migrations/0002_domain.sql (= arch/schema.sql verbatim; pg_trgm available in PG16 + RDS)
- DONE: src/domain/{mod,rules,template,guardrails,hash,stats,graph,engine,replay,simulator}.rs — pure, 27 unit tests
  (Newcombe reference values, quiet hours DST/tz, cap explanations, holdout determinism, replay, segment-only entry)
- DONE: store/{catalog,journeys,live,profiles}.rs (all query! macros, UNNEST bulk writes); .sqlx regenerated (66 files)
- DONE: http/{journeys,segments,profiles}.rs — all 23 domain operations routed in http/mod.rs `protected`
- DONE: runner.rs — 10 s tick (events FOR UPDATE SKIP LOCKED, due wake-ups, hourly segment-only entries,
  no-op dispatcher queued->sent); outbox idempotent via ON CONFLICT (enrollment_id, node_id); spawned in main.rs
- DONE: seed_demo — 5,000 profiles / ~121k events (30 d, simulator generator, seed 20261126), 6 segments,
  10 templates, 4 journeys (Onboarding v1+v2 w/ 10% holdout, Cart abandonment w/ wait-for-event, Trial to Pro
  live; Win-back draft). Live enrollments/steps/outbox come from replaying 30 d through the engine (~16k enrollments).
- DONE: tests/{journeys,catalog,profiles}.rs: every operation happy + error via expect(); live runner e2e test
- DONE: .env.example (demo login), DEPLOY_AWS.md notes (pg_trgm, runner on every task, outbox, body cap)
- Body cap 1 MiB (API DefaultBodyLimit + nginx); events batch <= 1000; simulator profiles 10..5000.
- Simulate timing (release, 2 CPUs, seeded DB): Onboarding 86-112 ms (61k events in 14 d window, 5k profiles);
  Win-back 123-152 ms (loads ~113k events incl. 14 d rule lookback); simulator 5,000 profiles 19 ms.
- last green check: cargo build, SQLX_OFFLINE=true build (no .env), cargo test (49 passed: 27 unit, 10 auth,
  3 catalog, 2 coverage, 3 journeys, 4 profiles), cargo clippy --all-targets -D warnings, compose config -q
- Behaviour notes for FRONTEND: GET /templates?channel=<unknown> returns [] (contract has no 422 there);
  trace without/with bad journey_id -> 404; oversized body -> 400 (template ApiJson mapping).
- Known limitations: replay uses current profile attributes (ADR §4); simulated traces have caused_by_outbox_id null;
  paused journeys do not see events that arrive while paused (marked processed).
- env: PG on :5433 (/tmp/pgdata, left running). DB `switchyard` = compile-time DB (0001+0002 via psql);
  `switchyard_dev` = seeded dev DB. api/.env has DATABASE_URL. No API server left running.
- next: none required. Optional: hash-sampled replay at 10x (ADR §5), retention purge for steps/outbox.
