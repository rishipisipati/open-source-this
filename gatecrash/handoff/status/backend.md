# backend status (v2)
DONE (2026-11-29). Last green: cargo build, SQLX_OFFLINE=true build, clippy --all-targets -D warnings, cargo test
(37 unit + auth 10 + banks 9 + rides 6 + records 6 + coverage 2/2: all 20 contract ops, happy + error path).
v1 layout/notes: status/v1/backend.md (still valid).

## Run the API (migrations 0001-0003 + demo seed) on :8080 against a fresh DB on Postgres :5433
```bash
psql -h localhost -p 5433 -U postgres -c "DROP DATABASE IF EXISTS gatecrash_v2" -c "CREATE DATABASE gatecrash_v2"
cd /home/claude/build/gatecrash/api && CARGO_TARGET_DIR=$PWD/target cargo build -q && \
DATABASE_URL=postgres://postgres@localhost:5433/gatecrash_v2 APP_ORIGIN=http://localhost:4173,http://localhost:8080 \
COOKIE_SECURE=false SEED_DEMO=true DEMO_ADMIN_EMAIL=admin@gatecrash.dev DEMO_ADMIN_PASSWORD=gatecrash-demo-2026 \
GATECRASH_BIND=127.0.0.1:8080 ./target/debug/gatecrash-api
```
Login admin@gatecrash.dev / gatecrash-demo-2026. Compile-time DB `gatecrash` has 0003 applied by psql (don't run the app on it).

## v2 layout
- migrations/0003_v2.sql = arch/schema-v2.sql verbatim.
- domain/ride.rs: select (due rematch > unseen |P-0.77| top5 > pending rematch > review outside last min(10,n/2)),
  select_course (Speedrun), rematch_in (3-5), curve, apply (pip regen at streak%3, +5 s penalty in Speedrun).
  domain/speedrun.rs (course, par, medals, timeout/gate_ms, splits, SOB, titles), fluency.rs, streak.rs.
- store/rides.rs (v2 columns, pool with cleared + pending rematch), store/records.rs (finished runs, ghost gate times,
  fluency upsert/counts, streak lock/read, tz check vs pg_timezone_names).
- http/rides.rs: answer tx = ride FOR UPDATE -> replay | gate_ms from DB now()-opened_at -> EAP (skip rematch) ->
  record -> pool -> cleared/splits/finish/titles/freeze -> streak credit at gate 5 -> fluency -> save -> next.
- http/records.rs: GET /banks/{id}/courses, /courses/{seed}/ghost, /trophies, /garage (nudge order per ADR).
- seed.rs: 6 Classic rides + 7 finished Speedrun runs (Web 4, Geography 3; improving, penalties, medals, titles),
  fluency replayed with the real rule (incl. 1 locked), streak 4 days through yesterday UTC with 1 freeze.

## Decisions (no contract change)
- Titles are awarded to finished Speedrun runs only. Speedrun curve sign uses the course seed (same road per course).
- Invalid ghost seed in path -> 404. Classic seed/new_course are ignored. split `best` = duration <= earlier best.
Next: none.
