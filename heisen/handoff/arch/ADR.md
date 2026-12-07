# ADR-001: Heisen architecture (v1)
Status: accepted, 2026-12-06. Scale target: one org, ~500 users, ~1M results. "10x" is ~10M results and
~30 ingests/day/project. Nothing here needs a queue, cache or extra service: one Rust binary + Postgres 16.

## 1. Boundaries
| Unit | Owns | Must not |
|---|---|---|
| `engine/` (lib crate, no I/O, no async, no sqlx/serde_json deps beyond serde derives) | classification healthy/flaky/broken, flip rate + Wilson 95% CI, same-SHA evidence pairs, broken streaks, error normalization (`<num>` `<hex>` `<path>` `<ts>`) + hash, policy simulation (set, re-runs/CI ms saved, risk), worst-first rank, KPI series | touch DB, clock (time passed in), env |
| `api/` (Axum + Tokio + sqlx bin) | HTTP, auth, JUnit parsing (quick-xml streaming), SQL, transactions, mapping engine structs <-> rows/DTOs; serves the built SPA as static files | re-implement any rule above |
| `web/` (Svelte 5, openapi-typescript client generated from `handoff/arch/openapi.yaml`) | rendering, keyboard, URL state, debounce/abort | compute flakiness, risk or ranks; it only maps a `Cell` string to a glyph |
Contract: `openapi.yaml` is the source of truth; api handlers are checked against it in tests; web types are generated, never hand-written.

## 2. Auth
- Users: seeded (no management UI). Password hash = argon2id (PHC string, `argon2` crate defaults m=19 MiB, t=2, p=1), verified in `spawn_blocking`.
- Sessions: 32 random bytes, base64url in cookie `heisen_session` (HttpOnly, Secure unless `HEISEN_INSECURE_COOKIES=1` for localhost, SameSite=Lax, Path=/). DB stores only `sha256(value)`. Sliding 14 d, hard cap 30 d; `last_seen_at` written at most once/min. Sign-out deletes the row.
- CSRF: SameSite=Lax + every mutating cookie-auth request must be `Content-Type: application/json` (cross-site forms cannot send it without a CORS preflight, which we never allow). No CORS layer: SPA is same-origin.
- Sign-in rate limit: in-process token bucket keyed by IP and by email (5/min), 429 + `Retry-After`. Same message for unknown email and wrong password; dummy argon2 verify on unknown email (timing).
- Ingest tokens: `hsn_` + 32 base62 (~190 bits). Stored as `sha256` (high entropy, so no slow hash needed); lookup by unique index; constant-time compare not needed after hash lookup. Token is scoped to one project; using it on another `{p}` = 404. `last_used_at` updated at most once/min.
- Authorization: one org, every signed-in user can read/write every project (brief: no org management).

## 3. State ownership
| State | Written by | Read by |
|---|---|---|
| users, sessions | seed, sign-in/out | auth middleware |
| projects, ingest_tokens | seed, POST ingest-tokens | all |
| runs, run_attempts, test_cases, results, failure_messages | ingest only (append/upsert; never edited, brief) | everything |
| test_cases.owner | PATCH test | tests, quarantine (policy copies it) |
| quarantines | create/extend/release, policy/apply | tests, matrix, CI list, ingest (`results.quarantined` snapshot) |
| policies | policy/apply | GET policy |
| test_stats, broken_streaks, project_kpis | recompute (inside ingest txn) only; fully derived, droppable | overview, matrix, tests, preview |
Derived tables can be rebuilt with `heisen recompute --project <slug>` (same code path). Quarantine state
(active/expiring/expired) is never stored: computed from `expires_at`, `released_at`, `now()`.

## 4. Ingest (POST /api/v1/projects/{p}/runs)
1. Bearer token -> project (404 if slug mismatch). `DefaultBodyLimit` 10 MB -> 413. Content-Type must be `application/xml` or `text/xml` -> else 415. Headers validated -> 400.
2. Parse with quick-xml streaming reader (no DOM): `testsuite/testcase`, `failure|error` = fail, `skipped` = skip, `time` (s -> ms), `classname` (suite = classname, else enclosing testsuite name). Message truncated to 4 KB, stack to first 20 lines. Dialects: JUnit, Jest, pytest, Playwright, cargo2junit. No testcases -> 422.
3. `engine::normalize` each failure message -> (normalized, sha256).
4. One transaction: `pg_advisory_xact_lock(project_id)` (serializes recomputes per project); upsert run (`UNIQUE(project_id, ci_run_id)`), upsert run_attempt (uploads += 1 for shards); upsert test_cases and failure_messages via `INSERT … SELECT * FROM UNNEST($1::bytea[], $2::text[], …) ON CONFLICT … RETURNING id`; insert results via one UNNEST statement (`ON CONFLICT (test_case_id, run_id, attempt) DO UPDATE` keeps the worse outcome); `results.quarantined` set from open, unexpired quarantines; update run counters/status.
5. Recompute (same txn): load results of the project for the last 180 d (90 d max window + previous window for KPI deltas) ordered by (test, run, attempt); `engine::analyze` produces all 4 windows, streaks, kpis in one pass; `DELETE` + UNNEST `INSERT` into test_stats / broken_streaks / project_kpis; set `projects.stats_computed_at`. Commit. Return 201.
Retries = same Run-Id, new Attempt. Shards = same Run-Id + Attempt, appended. Re-upload of the same file is idempotent.

## 5. Read paths
- Policy preview: `SELECT … FROM test_stats WHERE project_id=$1 AND window_days=$2` (PK prefix, <= ~1k rows) + open quarantines + streak run ids; `engine::simulate`; no writes. Measured on PG16 with 1k tests: slice read 0.3 ms. Budget < 10 ms server time, logged as `preview_ms`.
- Matrix: last N run ids via `runs_project_started_idx`, then `results WHERE run_id = ANY($ids::bigint[])` (pass the array, not a subquery: the planner picked a seq scan for the subquery form). Measured 9 ms for 40 runs at 3M results. Rows ordered by `test_stats.rank`; cells assembled in Rust.
- Per-test history/evidence: PK range on `results (test_case_id, …)` (0.6 ms for 60 rows at 3M).
- Responses gzip via tower-http `CompressionLayer`. No HTTP caching beyond `Cache-Control: no-store` on authed JSON.

## 6. Policy semantics
- Draft = (min_flip_rate, min_evidence_pairs, window). A test matches if classified flaky in that window, `flip_rate >= min_flip_rate`, `evidence_pairs >= min_evidence_pairs`. Broken tests never match (broken is not flaky).
- Resulting set = open manual quarantines + matches. `in` = match without open quarantine; `out` = open policy quarantine that no longer matches; manual ones are never touched.
- reruns_saved / ci_ms_saved = sum of test_stats.reruns_caused / ci_ms_lost over the resulting set (failed-attempt duration split evenly among the tests that failed in that attempt).
- risk_hidden_failures = sum of broken_failures over the resulting set (incl. a manual quarantine hiding a real regression, the seed story).
- Apply = one-shot (not re-run on ingest), stores the policy row, creates `source=policy` quarantines with `owner = test owner (may be null)`, reason `Policy: flip >= 12%, >= 3 pairs, 30d`.

## 7. Numbers and identity
Rates: f64 fractions in [0,1] (`flip_rate`, `flip_ci_low/high`, `min_flip_rate`); UI formats percent. Counts: i64 in Rust, `integer`/`bigint` in SQL, JSON numbers (all < 2^53). Durations: ms (i64), never seconds or minutes on the wire ("CI minutes lost" = `ci_ms_lost / 60000` in UI). Timestamps: `timestamptz`, RFC 3339 UTC; windows end at `now()`. Test identity = sha256(suite NUL name) per project; renames create a new test (accepted). Wilson CI computed in engine with z = 1.96; flip = consecutive non-skipped results of a test (ordered by run id, attempt) with different outcomes.

## 8. Top 3 risks at 10x (and the boring fix)
1. **Recompute-in-ingest cost grows with history.** At 10x a project holds ~2-3M results in 180 d; full recompute ~2-4 s under the advisory lock, and 10 shards uploading together serialize to ~30 s of CI wait. Fix (only if p95 ingest > 2 s, measured via `ingest_ms`/`recompute_ms` logs): commit the insert txn, set a per-project dirty flag, and let one tokio task per project recompute with coalescing (N uploads -> 1 recompute). Same code, no queue. KPI previous-window can drop to 90 d first.
2. **Unbounded results growth.** ~60 B/row + 2 indexes ≈ 150 B/row -> 10M rows ≈ 1.5 GB. Fine for Postgres, but there is no retention in v1. Fix: `HEISEN_RETENTION_DAYS` (default 180) daily tokio job deleting old runs (cascade). No partitioning needed below ~100M rows.
3. **Matrix payload/render size.** 2k tests x 60 runs = 120k cells: ~400 KB JSON, too many SVG nodes. Fix already in contract: `limit` (default 500), compact cell strings, gzip, canvas renderer above 300 visible rows. Preview response is bounded by `changes` (only in/out/risk rows).
Not risks at this scale: session lookups (PK), preview (<1 ms of SQL), login (argon2 ~20 ms, rate limited).

## 9. Flow -> endpoint map (gate: every screen has endpoints, every endpoint has a consumer)
| Screen / flow | Endpoints |
|---|---|
| Sign-in | POST /auth/session; on boot GET /me (401 -> sign-in with "session expired" banner) |
| App shell (project switcher, user menu) | GET /me, GET /projects/{p}, DELETE /auth/session |
| Overview KPIs + empty/all-healthy states | GET /projects/{p}/overview (runs, evidence_pairs), GET /projects/{p} (runs_count = 0) |
| Overview matrix | GET /projects/{p}/matrix; cell click -> GET /runs/{runId}; row click -> Test detail |
| Overview simulator (signature) | GET /policy (initial values unless URL has ?flip&pairs&win), POST /policy/preview (debounced 150 ms, AbortController), POST /policy/apply (confirm modal) |
| Tests | GET /tests, GET /tests/facets, POST /quarantines (`q` on selection) |
| Test detail | GET /tests/{id}, GET /tests/{id}/evidence, GET /tests/{id}/failure-groups, PATCH /tests/{id} (owner), POST /quarantines, POST /quarantines/extend, POST /quarantines/release, GET /runs/{runId} (evidence "Open run") |
| Runs | GET /runs, GET /runs/{runId} (drawer) |
| Runs empty state (ingest setup) | GET /projects/{p} (token prefixes), POST /ingest-tokens, GET /runs?limit=1 polled every 5 s |
| Quarantine | GET /quarantines?state=, POST /quarantines/extend, POST /quarantines/release, Undo release -> POST /quarantines; "Apply policy" drawer -> GET /policy, POST /policy/preview, POST /policy/apply |
| CI | POST /projects/{p}/runs (bearer), GET /projects/{p}/quarantine (bearer) |
| Ops | GET /health (container healthcheck, SPA boot) |
All 25 operations appear above; no screen lacks a read endpoint.

## 10. Decisions on designer proposals
Adopted as-is: `POST /api/v1/projects/{p}/runs`, headers `X-Heisen-Sha`, `X-Heisen-Branch`, `X-Heisen-Run-Id`, `X-Heisen-Attempt`; the spec 5.4 snippets need no change. Added optional `X-Heisen-Duration-Ms` (brief's "CI job duration"; fallback = sum of testsuite `time`). The snippet's `$GITHUB_REF_NAME` gives the PR merge ref name `123/merge` on pull_request events; acceptable for v1 (open question).
