# BACKEND lane status (2026-12-30) - DONE (+ review fixes 1-6)
Done:
- api/migrations/0002_domain.sql (verbatim schema.sql). api/.env -> compile DB `placet` (migrated via psql; do NOT run the API on it).
- Domain (pure) api/src/domain/: types, text (UTF-16<->UTF-8, sentences, negation window 5 tokens + scope stops, numbers+units,
  durations incl. word numbers/hyphens, dates), engine (phrase/number/duration/recency/code, precedence override > evidence > engine,
  rollups all_of/any_of/at_least, recommendation), tree (422 paths), sla, decide, replay, metrics, catalog.
- Store: store/{cases,policies,audit,insights,users,sessions}.rs (all sqlx macros; UNNEST bulk inserts/updates).
- HTTP: http/{cases,policies,insights,audit,users,params}.rs; all 22 operations routed in http/mod.rs; role on User/session;
  CurrentUser::require_policy_editor; DefaultBodyLimit 4 MiB (nginx client_max_body_size 4m).
- Seed: src/seed.rs + src/seed/{rng (SplitMix64), policies (6 sample trees), notes (templated docs)}.rs. Users admin/nurse/physician
  (same DEMO_ADMIN_PASSWORD). 72 cases: open 26, with_physician 7, waiting 6, approved 25, denied 8; lumbar+knee have v1 superseded,
  lumbar has draft v3 (PT 8 weeks). 108 docs, 8 evidence, 16 overrides, 55 decisions (+ snapshots), 153 audit rows; SLA relative to now.
- Tests: tests/{auth,cases,policies,insights_audit,contract_coverage}.rs; every op has happy + error `expect`.
- Docs: .env.example (demo users), docker-compose.yml (DEMO_ADMIN_NAME), DEPLOY_AWS.md (SPA CloudFront function instead of
  403 error mapping, COOP header in headers policy, demo users), web/nginx.conf (body size). handoff/arch/changes.md notes.
Review fixes (handoff/review.md 1-6): duration binds to its own clause; hypothetical/post-negated mentions ignored
  (text::modality); numbers skip dates/years/goal context; current > unmarked > historical values; negation scope stops at
  `;` and clause-opening commas, "no relief ..." no longer negates; FOR NO KEY UPDATE on policy and case locks. ADR note in
  handoff/arch/changes.md. Seed initial mix after fixes: 21 ready / 28 review / 23 missing. Review items 7-16 NOT addressed.
Last green check (2026-12-30): cargo build; SQLX_OFFLINE=true cargo build; clippy --all-targets -D warnings; cargo test = 67 passed
  (41 unit + 26 integration incl. contract coverage); `docker compose --env-file .env.example config -q` OK; API started on a fresh
  DB, migrated, seeded 72 cases in ~0.3 s, smoke-tested login/cases/insights/audit, then stopped.
Stubbed: nothing. Not done: golden-file tests per seed policy (ADR 6) - covered instead by engine unit tests + seed plan test.
Next (if any): after any query! change regenerate .sqlx (TEMPLATE.md command).
