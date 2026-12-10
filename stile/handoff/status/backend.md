# backend status (2026-12-10) - COMPLETE
- DONE: migrations 0002_domain.sql (= schema.sql), 0003_templates.sql (12 starter templates; skill_ids derived
  by the engine, kept in sync by test `starter_templates_match_engine`). Dev DB `stile` (:5433) has 0001-0003
  applied by psql for compile-time checks only; run the API against another DB.
- DONE: pure engine api/src/domain/: rational (i128 intermediates, checked -> Overflow), expr (parser with
  1-based positions, nesting cap 32, render with U+2212, expand/partial expand), check (equivalence,
  StepKind classification, 7 misconception rules in contract order + not_equivalent/no_progress, explain),
  ideal (strategy + 3 hint levels + path), bkt, selection, generator (template DSL), live flags,
  simulator policy, tutor (shared core). 43 unit tests.
- DONE: store/{catalog,problems,classes,templates}.rs (query!/query_as!, UNNEST bulk writes), service.rs
  (start_problem / submit_step / request_hint / problem_state: used by HTTP AND live simulator),
  http/{solver,mastery,classes,templates}.rs, Student/Teacher extractors (403), 404 ownership, /api/meta.
- DONE: sim.rs: tokio task per class, 2 s tick, per-tick ChaCha (seed, class, tick); start only on the DB
  transition running=false->true; tasks re-read the flag each tick; boot reset + graceful shutdown reset.
- DONE: seed.rs: admin -> teacher "Ms. Okafor"; student@stile.dev (Period 2, history, open Distributive
  problem); Period 2 / Period 5 x 24 simulated students; SEED_HISTORY_DAYS (default 10, tests 3) of
  history from the same domain core in memory, then UNNEST bulk inserts (~11k events, ~3 s debug).
  Final 2.5 min segment for 6 students per class so Class live has cards.
- DONE: tests solver.rs / teacher.rs / templates.rs: every operation happy + error; contract_coverage green.
- DONE: .env.example (both logins), docker-compose env, DEPLOY_AWS.md notes (demo logins, multi-replica sim).
- Last green: cargo build, SQLX_OFFLINE=true cargo build, clippy --all-targets -D warnings, cargo test
  (75 tests), docker compose --env-file .env.example config -q. Live run checked (live, steps, hints, sim).
- changes.md: live flags only on unsolved problems; solving line keeps its move kind.
- Next: nothing required. Ideas: simplify_constants is rarely exercised (no starter template needs it).
