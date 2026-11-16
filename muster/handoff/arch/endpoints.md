# Muster API endpoints (34) — read this first; openapi.yaml is the source of truth

Auth: cookie `muster_session` on everything except login and agent check-in. Unsafe methods need a same-origin `Origin` header (403 `bad_origin`).
Errors: `application/problem+json` with `code` (unauthorized, invalid_credentials, bad_origin, not_found, invalid_state, name_taken, validation_failed, rate_limited, internal). Lists: `?cursor=&limit=` (default 50, max 500) -> `{items, next_cursor, total}`.

## Auth
- POST /api/auth/login — sign in, sets cookie — {email, password} -> Me {user, session_expires_at}; 401 invalid_credentials, 429 after 5 fails (Retry-After 60)
- POST /api/auth/logout — delete session, clear cookie — 204
- GET /api/auth/me — boot check + slides session — Me

## Fleet
- GET /api/fleet — full snapshot (initial load + 10 s polling fallback) — {seq, generated_at, sample_interval_seconds, summary, tags[], devices: DeviceTile[]}
- GET /api/fleet/stream — SSE, all live updates for every screen — events: hello, fleet.delta {devices: DeviceLive[], summary}, alert.opened, alert.updated {alert}, run.result {run_id, device_id, status, status_counts}, rollout.progress {rollout}, resync (refetch snapshot); `: ping` every 15 s

## Clients & devices
- GET /api/clients — clients for filters + section headers — {items: [{id, name, slug, device_count, worst_health, tally}]}
- GET /api/devices — palette search, run device picker — ?q, client_id, os, status, tag -> DevicePage (DeviceTile, total for "Select all 41")
- GET /api/devices/{device_id} — Device page + Fleet drawer — DeviceTile + client_name, agent_version, uptime_seconds, open_alerts[], recent_runs[10], pending_patches[]
- GET /api/devices/{device_id}/samples — charts and sparklines — ?window=1h|6h|24h&points=12..720 -> {bucket_seconds, points[{ts,cpu,mem,disk_free}], thresholds[]} (cpu/mem bucket max, disk_free bucket min; gaps = offline)

## Alerts
- GET /api/alerts — inbox — ?state=open (repeatable), severity (repeatable), client_id, q -> AlertPage, sorted severity then opened_at desc
- GET /api/alerts/{alert_id} — "Why this alert" pane — AlertSummary + rule{text}, hysteresis{breach_count, clear_count, consecutive_healthy, text}, evidence[{ts,value,breached}], timeline[]
- POST /api/alerts/{alert_id}/ack — acknowledge (a key) — AlertSummary; 409 if resolved
- POST /api/alerts/{alert_id}/resolve — manual resolve (r key) — AlertSummary, resolved_by=user
- POST /api/alerts/{alert_id}/reopen — toast "Undo" for ack or manual resolve — AlertSummary; 409 if auto-resolved or a newer alert is open

## Automation
- GET /api/monitors — monitors tab — {items: Monitor[], sample_interval_seconds}
- POST /api/monitors — new monitor — MonitorInput {name, metric, comparator, threshold, breach_count, clear_count, severity, scope, scope_client_id, scope_tag, enabled} -> 201 Monitor (+ rule_text)
- PUT /api/monitors/{monitor_id} — edit drawer save (whole form) — MonitorInput -> Monitor
- GET /api/scripts — library, bodies included — {items: Script[]}
- POST /api/scripts — new script (n key) — {name, language, description, body} -> 201 Script; 409 name_taken
- PUT /api/scripts/{script_id} — editor save (Cmd+S) — ScriptInput -> Script
- GET /api/runs — runs tab, newest first — RunPage of RunSummary {script_name, target_count, status_counts, finished}
- POST /api/runs — run script on devices (all "Run script" entry points) — {script_id, device_ids[1..500]} -> 201 RunSummary
- GET /api/runs/{run_id} — results table — RunSummary + language, results[{device_id, hostname, status, exit_code, duration_ms, stderr_tail}]
- GET /api/runs/{run_id}/results/{device_id} — output pane — {stdout, stderr, exit_code, truncated}

## Patches
- GET /api/patches — catalogue — {items: [{id, kb, title, severity, os, released_at, devices_needing, status, latest_rollout_id}]}
- GET /api/rollouts — rollouts list — RolloutPage of Rollout (rings included)
- POST /api/rollouts — "Approve" -> draft rollout with ring assignment — {patch_id} -> 201 RolloutDetail; 409 if an active rollout exists
- GET /api/rollouts/{rollout_id} — rollout view (lanes, failed devices) — RolloutDetail {state, current_ring, halt_reason, halt_count, rings[3], failed_devices[]}
- PATCH /api/rollouts/{rollout_id} — per-ring threshold editor (draft/paused/halted) — {rings: [{ring, failure_threshold_pct}]} -> RolloutDetail
- POST /api/rollouts/{rollout_id}/start — Start (s) — draft -> running
- POST /api/rollouts/{rollout_id}/pause — Pause (p) — running -> paused
- POST /api/rollouts/{rollout_id}/resume — Resume (p / halt banner) — paused|halted -> running; from halted the ring's breaker re-baselines
- POST /api/rollouts/{rollout_id}/cancel — "Cancel rollout" — draft|paused|halted -> cancelled

## Agent
- POST /api/agent/checkin — bearer device token; one sample + job results in, jobs out — {agent_version, uptime_seconds, metrics{cpu,mem,disk_free}, pending_patches[kb], results[{job_id, status, exit_code, stdout, stderr}]} -> {server_time, next_checkin_seconds, jobs[{job_id, kind script|patch, patch_kb, language, body}]}
