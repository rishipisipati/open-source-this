# Heisen API endpoints (25 operations, source of truth: openapi.yaml)

## SLICE (build first, end to end)
Sign-in + the Overview signature interaction (matrix re-scored live by the policy simulator).
1. `GET  /api/v1/health`
2. `POST /api/v1/auth/session` (sign in) and `GET /api/v1/me`
3. `GET  /api/v1/projects/{p}/overview?window=` (KPI tiles)
4. `GET  /api/v1/projects/{p}/matrix?window=&runs=40&limit=500`
5. `GET  /api/v1/projects/{p}/policy` (initial slider values)
6. `POST /api/v1/projects/{p}/policy/preview` (the live re-score, < 10 ms server time)
Prerequisite for real data in the slice: `POST /api/v1/projects/{p}/runs` (ingest) or the seed.

## Conventions
- `{p}` = project slug (`acme-monorepo`). Ids are int64 JSON numbers. `window` in {7,14,30,90}, default 30.
- Rates are fractions 0..1 (UI multiplies by 100). Durations `*_ms`. Timestamps RFC 3339 UTC.
- Auth: cookie `heisen_session` for everything except: health + sign-in (public), ingest (bearer only),
  CI quarantine list (bearer or cookie). Mutations require `Content-Type: application/json`.
- Errors: `application/problem+json` `{type,title,status,detail,request_id,errors?}`. Header `X-Request-Id` on every response.
- Matrix/history cell string `^q?[pfsx]*$`: one char per attempt (p pass, f fail, x broken-classified fail,
  s skipped), "" = did not run, leading `q` = quarantined at the time. Display rules in openapi `Cell`.
- Ingest headers (FIXED; Runs empty-state snippet must match): `Authorization: Bearer hsn_…`,
  `X-Heisen-Sha` (req, 7-40 hex), `X-Heisen-Branch` (req), `X-Heisen-Run-Id` (req, stable across retries),
  `X-Heisen-Attempt` (opt, default 1), `X-Heisen-Duration-Ms` (opt, CI job wall time),
  `Content-Type: application/xml`, body = raw JUnit XML <= 10 MB. The designer's curl and GitHub Actions
  snippets in design/spec.md 5.4 are correct as written.

## All endpoints
| # | Method | Path | Consumer | Purpose / key fields |
|---|---|---|---|---|
| 1 | GET | /api/v1/health | ops, SPA boot | `{status, database, version}`; 503 if DB down |
| 2 | POST | /api/v1/auth/session | Sign-in | `{email,password}` -> `Me` + Set-Cookie; 401 wrong creds, 429 + Retry-After |
| 3 | DELETE | /api/v1/auth/session | user menu | sign out, 204 |
| 4 | GET | /api/v1/me | app shell | `{user{id,email,display_name}, projects[{id,slug,name}]}`; 401 = session expired |
| 5 | GET | /api/v1/projects/{p} | shell, empty states, Runs setup | `runs_count, tests_count, last_run_at, stats_computed_at, ingest_tokens[{id,prefix,last_used_at}]` |
| 6 | POST | /api/v1/projects/{p}/ingest-tokens | Runs empty state step 1 | returns `{token}` plaintext once (`hsn_…`) |
| 7 | GET | /api/v1/projects/{p}/overview | Overview KPIs | `kpis.{flaky_tests,broken_tests,reruns_caused,ci_ms_lost}{value,previous,series[]}, runs, evidence_pairs, computed_at` |
| 8 | GET | /api/v1/projects/{p}/matrix | Overview matrix | `runs[]` (columns oldest first) + `rows[{test_id,suite,name,status,quarantined,flip_rate,cells[]}]` worst first |
| 9 | GET | /api/v1/projects/{p}/policy | Overview simulator, Quarantine apply drawer | saved policy or defaults `{min_flip_rate,min_evidence_pairs,window_days,expires_in_days,applied_at}` |
| 10 | POST | /api/v1/projects/{p}/policy/preview | simulator (live) | in: draft; out: `impact{would_quarantine,currently_quarantined,delta,reruns_saved,ci_ms_saved,risk_hidden_failures}`, `changes[{test_id,change in/out/stay,risk_hidden_failures,hidden_failure_run_ids}]` |
| 11 | POST | /api/v1/projects/{p}/policy/apply | Overview + Quarantine "Apply policy" confirm | draft + `expires_in_days`; creates policy quarantines, releases policy "out"; `{quarantined,released,expires_at}` |
| 12 | GET | /api/v1/projects/{p}/tests | Tests table | `q, status[], suite[], owner[], sort, offset, limit` -> `{total,matched,next_offset,items[TestRow]}` |
| 13 | GET | /api/v1/projects/{p}/tests/facets | Tests filter chips, owner select suggestions | `statuses[], suites[], owners[]` each `{value,count}` |
| 14 | GET | /api/v1/projects/{p}/tests/{testId} | Test detail | `stats{flip_rate,ci,evidence_pairs,reruns_caused,…}, broken{since_sha,since_at,consecutive_failures} or null, quarantine or null, history[60]` |
| 15 | PATCH | /api/v1/projects/{p}/tests/{testId} | Test detail owner select | `{owner: string or null}` |
| 16 | GET | /api/v1/projects/{p}/tests/{testId}/evidence | Test detail evidence cards | `{total, items[{sha,branch,attempts,pass{run_id,attempt,at,duration_ms},fail{…}}]}` |
| 17 | GET | /api/v1/projects/{p}/tests/{testId}/failure-groups | Test detail failure groups | `items[{normalized,count,last_seen_at,sample_message,sample_stack}]` |
| 18 | GET | /api/v1/projects/{p}/runs | Runs table, empty-state poll (5 s) | `branch, offset, limit` -> `{total,next_offset,items[Run]}` |
| 19 | POST | /api/v1/projects/{p}/runs | CI ingest (bearer) | headers above; 201 `{run_id,attempt,tests,failures,skipped,new_tests,stats_computed_at}`; 400/413/415/422 |
| 20 | GET | /api/v1/projects/{p}/runs/{runId} | Run drawer (Runs, matrix cell click, evidence link) | `Run + attempt_details[{attempt,failures,failed_tests[{test_id,retry_passed,quarantined,message}]}]` |
| 21 | GET | /api/v1/projects/{p}/quarantines | Quarantine tabs | `state=active,expiring,expired (one)` -> `{counts{active,expiring,expired}, items[Quarantine]}` |
| 22 | POST | /api/v1/projects/{p}/quarantines | Test detail "Quarantine…", Tests `q`, Undo release | `{test_ids[],owner,reason<=140,expires_at<=now+90d}`; 409 if already open |
| 23 | POST | /api/v1/projects/{p}/quarantines/extend | Extend (row, bulk, test detail), Undo extend | `{ids[],expires_at,reason?}` |
| 24 | POST | /api/v1/projects/{p}/quarantines/release | Release (row, bulk, test detail) | `{ids[]}` -> `{released}` |
| 25 | GET | /api/v1/projects/{p}/quarantine | CI (bearer) | open, unexpired only: `tests[{suite,name,owner,expires_at}]` |
