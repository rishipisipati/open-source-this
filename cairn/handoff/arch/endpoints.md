# Cairn API: endpoints (read this first)

22 endpoints, all under `/api/v1`, JSON. The contract is `openapi.yaml`; the rules are in `ADR.md`.
Auth: cookie `cairn_session`. Unsafe methods need a matching `Origin` header. Errors are `application/problem+json` with `type = urn:cairn:problem:<slug>`.
Every authed call can return **401 unauthenticated**; on that, send the user to sign-in. A record outside a teacher's classes returns **404**. Admin-only calls return **403 forbidden** to teachers.

| # | Method | Path | Purpose | Key fields / errors |
|---|---|---|---|---|
| 1 | POST | /auth/login | Sign in; sets the session cookie | `{email,password}` → User. 401 invalid-credentials, 429 rate-limited (Retry-After) |
| 2 | POST | /auth/logout | Delete the session and clear the cookie (idempotent) | 204 |
| 3 | GET | /auth/me | Current user for the shell chip and route guard | `{id,email,name,role: teacher\|admin}` |
| 4 | GET | /classes | Classes visible to the user | `classes[]: {id,name,grade,school_name,student_count}` |
| 5 | GET | /classes/{classId}/overview?window_id= | Class overview in ONE call | `window_id` (default: the open window, else the latest past one), `windows[]` (switcher, with `status`), `progress{tested,total}`, `distribution{on_track,watch,support,intensive,not_tested}`, `rows[]: {student_id,names,result{session_id,cs,cs_se,percentile,tier,tested_at}\|null, sparkline[≤8 CS], last_tested_at, open_session_id}`. Tier filter and search run client-side |
| 6 | GET | /students/{studentId} | Student screen in ONE call | `student`, `current` (latest counted screening), `windows[]` (chart bands), `goal` (the aim line runs baseline→target), `goal_baseline`, `trend{start/end date+cs, slope_per_week, n_points, provisional}`, `decision{verdict, rule, explanation, probes_count, probes_needed, last_points[{date,cs,aim_cs,position}], trend_slope, aim_slope, slope_tolerance}`, `interventions[]`, `tests[]` (history; the chart plots rows where `counted`) |
| 7 | PUT | /students/{studentId}/goal | Set or update the active goal | `{target_cs, end_date, rebaseline?}` → Goal; then refetch #6. 422 (no baseline yet, end < baseline+14 d) |
| 8 | POST | /students/{studentId}/interventions | Start an intervention | `{name,start_date}` → 201 Intervention. 409 intervention-active |
| 9 | POST | /interventions/{interventionId}/end | Stop an intervention | `{end_date}` → Intervention. 409 intervention-ended, 422 date before start |
| 10 | POST | /test-sessions | Create, resume or restart a test; returns the first item | `{student_id, kind: screening\|probe, window_id?, restart?}` → 201 new / 200 resumed SessionState. 422 no-open-window |
| 11 | GET | /test-sessions/{id} | Student-facing state (reload or resync after a 409) | SessionState: `{status, answer_mode, items_answered, next_seq, item{id,stem,choices[4],visual}\|null}`. Never includes b, θ, SE or the key |
| 12 | POST | /test-sessions/{id}/responses?include=trace | Answer the current item | `{seq(=next_seq), item_id, choice_index 0..3}` → SessionState (next item or `completed`); with `include=trace` it adds `steps[1]`. 409 stale-submission / session-not-active / mode-conflict (simulated session). An exact resend returns 200 and writes nothing |
| 13 | GET | /test-sessions/{id}/trace | Teacher ability trace + result (panel open, result page replay) | `engine{prior_mean,prior_sd,prior_source,start_theta,se_target,min_items,max_items}`, `steps[]` (answered only), `stop{reason,message}`, `result{theta,se,cs,cs_se,percentile,tier}` |
| 14 | POST | /test-sessions/{id}/simulate | The server answers as a simulated student | `{true_theta -4..4, mode: step\|run, seed?}` → SessionState + `steps[]` (each has `choice_index` for the 400 ms highlight). 409 mode-conflict (live answers exist), session-not-active |
| 15 | GET | /items | Item bank table | `domain[]`, `grade[]`, `b_min`, `b_max`, `q`, `sort` (`code\|b\|administered\|p_value`, `-` = desc), `page`, `page_size≤200` → `{items[], total, page, page_size}` |
| 16 | GET | /items/histogram | Difficulty histogram (24 bins of 0.25 on [-3,3], stacked by domain) | `domain[]`, `grade[]` (ignores the b range on purpose) → `bins[{lo,hi,by_domain}]` |
| 17 | GET | /items/{itemId} | Item preview drawer | stem, choices, `answer_index`, visual, template, params, b, administered, correct, p_value |
| 18 | GET | /item-templates | Templates for the "Generate more" modal | `templates[]: {id,name,domain,grade_min,grade_max,description,difficulty_model,item_count}` |
| 19 | POST | /item-templates/{templateId}/generate | Generate items from a template (admin) | `{count 1..50, seed?}` → 201 `{requested, created, items[]}` (duplicates skipped) |
| 20 | GET | /settings | Windows, tier cuts, decision rule, defaults, `editable` | `version` (for #21), `windows[3]`, `tier_cuts[grade×season]`, `decision_rule`, `rule_text`, `defaults` |
| 21 | PUT | /settings | Save everything atomically (admin) | `{version, windows[], tier_cuts[], decision_rule}` → Settings. 409 stale-settings, 422 `errors` map (e.g. `tier_cuts[3].watch_min`, `windows[1].start_date`) |
| 22 | POST | /settings/tier-cuts/preview | Live "N students move tier" preview (admin; debounce 150 ms, abort the previous call) | `{tier_cuts[]}` (rows that are left out keep their saved cuts) → `{total, moved, up, down, matrix[{from,to,count}]}` |

Problem slugs: `validation` (422 + `errors`), `unauthenticated`, `invalid-credentials`, `forbidden`, `bad-origin`, `not-found`, `rate-limited`, `stale-submission`, `session-not-active`, `mode-conflict`, `intervention-active`, `intervention-ended`, `stale-settings`, `no-open-window` (422), `no-baseline` (422).

Not in the contract: `GET /healthz` (an ops liveness probe for compose/k8s that returns `ok`; the contract test ignores it).
