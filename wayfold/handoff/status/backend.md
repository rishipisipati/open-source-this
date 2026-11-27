# Backend lane status
DONE (all 21 operations implemented; contract unchanged, no changes.md entry needed).
- migrations/0002_domain.sql (= schema.sql). api/.env -> compile DB `wayfold` on :5433 (migrations applied via psql).
- src/domain/: travel.rs (haversine x1.3, walk/transit legs, LegMatrix), score.rs (60/15/15/10, largest-remainder
  points, per-member match), evaluate.rs (timeline, 8 conflict codes, satisfaction), solve.rs (candidates K=60,
  greedy insertion + relocate/swap/replace/2-opt, MOVE_CAP 20k, relaxation ladder), mod.rs (types, geo projection).
  Solver extras beyond ADR (quality rules, documented in solve.rs): wait <= 240 min per stop, return <= 01:00,
  no two food stops in a row; objective tie-break adds summed rank score before travel+wait.
- src/model.rs DTOs; src/store/{map,places,trips}.rs; src/http/{map,places,trips,members,plan}.rs routed in `protected`;
  `MultiParams` (repeatable query params), `AppError::Unprocessable` (422 infeasible), solver semaphore in AppState.
- seed: src/seed_data.rs (coast, 8 districts, 9 roads, 3 parks, 137 places, 3 trips) + seed.rs (UNNEST bulk inserts).
  Trips: "Family harbour days" (4 members, unsaved), "Slow food weekend" (saved = Fold seed 0, 0 conflicts),
  "Two-day design sprint" (saved, exactly 1 conflict: Foundry Design Museum closed Monday).
- tests/api.rs: 10 integration tests, happy + error path for every domain op; contract_coverage green.
Last green check: cargo build, SQLX_OFFLINE=true cargo build, cargo test (22 unit + 10 auth + 10 api + 2 coverage),
cargo clippy --all-targets -D warnings. Release solve (7d x 6 stops, 150 places): ~5 ms.
Postgres :5433 left running (/tmp/pgdata). Next step: none (frontend integration / smoke).
