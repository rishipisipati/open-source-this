# BACKEND status (complete)
## Contract notes for FRONTEND
- No contract changes. Cursors are opaque (`k<n>`); search `next_cursor` is an offset. PUT codes on a copy codes
  its primary (`document_id` in the result = primary id). Logins: admin@winnow.dev / winnow-demo-2026 (admin);
  riley.tan@winnow.example, sam.okoro@winnow.example / winnow-review-2026 (reviewers; reindex -> 403).
- Gap for ARCH: ADR says train/productions/validations/demo are admin-only, but openapi lists no 403 there, so
  only reindex is role-gated. Adding 403 to those 4 ops would let BACKEND enforce it.
## Done (all green)
- domain/ pure + 25 unit tests (normalize/hash, threading+inclusive, MinHash/LSH, diff, privilege rules, TF-IDF LR,
  Wilson/elusion reference values, Bates/CSV, generator). ingest.rs (UNNEST, pre-allocated ids, one tx) + Maildir.
- search.rs Tantivy; rebuild-on-start when meta_winnow.json version/doc count differ; atomic dir swap.
- All 39 ops; jobs (reindex/train/production/auto_review), restart recovery; audit log; seed (2 phases).
- CLI: `winnow-api migrate`, `winnow-api import-maildir <path> --matter <name>`; scripts/import-enron.sh
  (tested on api/tests/fixtures/maildir, 12 fictional messages). Compose: winnow_index volume at /data.
  DEPLOY_AWS.md: one task, index on ephemeral storage, rebuilt on start.
## Run command (lead smoke, inside winnow-rust; host reaches http://localhost:8081)
  docker exec -d -e DATABASE_URL=postgres://postgres@winnow-pg:5432/winnow_demo -e WINNOW_BIND=0.0.0.0:8080 \
   -e APP_ORIGIN=http://localhost:8080,http://localhost:4173 -e COOKIE_SECURE=false -e SEED_DEMO=true \
   -e DEMO_ADMIN_EMAIL=admin@winnow.dev -e DEMO_ADMIN_PASSWORD=winnow-demo-2026 \
   -e "DEMO_REVIEWERS=riley.tan@winnow.example:Riley Tan,sam.okoro@winnow.example:Sam Okoro" \
   -e DEMO_REVIEWER_PASSWORD=winnow-review-2026 -e WINNOW_CORPUS_SIZE=20000 \
   -e WINNOW_INDEX_DIR=/tmp/winnow-perf/index -e WINNOW_EXPORT_DIR=/tmp/winnow-perf/exports \
   winnow-rust bash -c '/target/release/winnow-api > /tmp/winnow-perf/api.log 2>&1'
  (winnow_demo is already seeded with 20k; a fresh empty DB seeds in ~9 s). Stop: container has no pkill:
  docker exec winnow-rust bash -c 'for p in /proc/[0-9]*; do [ "$(cat $p/comm)" = winnow-api ] && kill ${p#/proc/}; done'
## Measured perf (20k corpus = 22,165 docs, release build, winnow-rust container on 10-CPU Docker host;
## NOT the brief's 2-CPU box; client = host python via port-forward, so latencies include that hop)
- generation 0.42 s + ingest 5.1 s (seed total 6.3 s; startup incl. index + train + production ~9 s) [< 3 min]
- full reindex 0.39 s at start, 0.6 s as a job [< 60 s]; search p50 8 ms / p95 17 ms (server took_ms p95 12) [< 150]
- queue/next p50 12.5 ms / p95 18 ms [< 100]; train on 800 codes 1.5 s; demo reviewer 500 docs 0.4 s
- Corpus: exact-dup savings 35.4%, 1,913 threads, 3,526 near-dup groups, 371 suggested privileged.
## Checks (from api/, via ../handoff/rx.sh)
- `SQLX_OFFLINE=true cargo test -q`: 25 unit + 10 auth + 2 coverage + 12 domain pass; clippy -D warnings, fmt clean.
- .sqlx unchanged (template macros only; domain SQL uses runtime sqlx::query). api/.env written per ENV.md.
