# ADR-001: Muster architecture and API contract (frozen v1.0.0)

Status: accepted (ARCH, 2026-11-15). Contract: `openapi.yaml` (34 endpoints), `endpoints.md`, `schema.sql`. Changes only via `changes.md`.

## 1. Boundaries
One Rust process (`muster-api`, Axum + Tokio + sqlx) and Postgres 16. nginx serves the Svelte build and proxies `/api`. No queue, cache, Redis or worker service: 2,400 devices at 30 s check-ins is ~80 writes/s, well inside one Postgres.
- **Ingest service** (`ingest::checkin(device_id, CheckinRequest) -> CheckinResponse`) is the only write path for device data. `POST /api/agent/checkin` resolves the bearer token (sha256 lookup) and calls it; the **simulator** calls the same function in-process. One transaction per check-in: insert sample, update device latest metrics/status/last_seen, replace `device_patches`, apply job results (run_results, rollout_targets), **evaluate monitors + hysteresis**, open/auto-resolve alerts (copying evidence), pick up queued jobs. After commit it publishes events to the broadcaster.
- **Simulator** (`MUSTER_SIMULATOR=on`, `MUSTER_TICK_SECONDS=2`, `MUSTER_CHECKIN_SECONDS=30`): a Tokio task; each tick 1/15 of the ~240 devices check in (staggered so every device samples every 30 s). It runs incident scripts (disk filling, CPU-pegged server, a site going offline = those devices stop checking in), executes jobs deterministically after 2-8 s and reports results on its next check-in. It honours `next_checkin_seconds` (server returns 5 while a device has jobs in flight). `POST /api/runs` only nudges simulated targets to check in on the next tick; it never writes results itself.
- **Ticker** (Tokio interval, every tick): marks devices offline after 3 missed intervals; fails run results queued > 10 min ("device offline"); prunes samples > 24 h and expired sessions hourly in batches of 10k; **rollout progression + circuit breaker** (below).
- **SSE fan-out**: one `tokio::sync::broadcast` channel (capacity 1024) of `Arc<StreamEvent>`. Ingest marks changed devices in a dirty set; the ticker coalesces them into one `fleet.delta` per tick (latest value wins) plus summary. Each `/api/fleet/stream` connection is a receiver; `RecvError::Lagged` -> send `resync` and continue. No replay buffer: on reconnect the client refetches `GET /api/fleet` if `hello.seq` jumped.
- **Rollouts**: approve snapshots targets from `device_patches` and assigns rings deterministically (sort by hash(device_id); first ceil(5%) Canary, next 25% Early, rest Broad). Ticker for each running rollout: release the current ring (pending -> queued), compute `(failed - breaker_baseline_failed) / ring.device_count`; if > threshold -> state halted, ring halted, `halt_reason` "Rollout halted at Early: 4 of 30 devices failed (13.3%), over the 10% limit.", halt_count+1. If the ring has no pending/queued/installing -> ring completed, next ring running; after Broad -> rollout completed. Pause stops releasing; in-flight installs finish. Resume from halted sets `breaker_baseline_failed = failed` for the current ring. Each change emits `rollout.progress`.
- **Monitor evaluation**: monitors cached in memory (`Arc<RwLock<Vec<Monitor>>>`, reloaded on write). For each applicable monitor: breach -> breaches+1, healthy=0; else healthy+1, breaches=0. Open when breaches == N and no unresolved alert (partial unique index enforces it); auto-resolve when an unresolved alert exists and healthy == M. Manual resolve resets counters. Offline devices produce no samples, so they neither open nor clear metric alerts.

## 2. Auth
- `users` (argon2id PHC hash, default params m=19 MiB, t=2, p=1) + `sessions` (sha256 of a 32-byte random token as PK). Cookie `muster_session`: HttpOnly, SameSite=Lax, Path=/, Secure when `MUSTER_COOKIE_SECURE=true` (default true outside dev).
- Sliding expiry 12 h idle, absolute cap 7 d. `last_seen_at`/`expires_at` are written at most once per minute per session to avoid a write per request.
- CSRF: SameSite=Lax plus an **Origin check** on POST/PUT/PATCH/DELETE for cookie routes (Origin must equal `MUSTER_PUBLIC_ORIGIN`, else 403 `bad_origin`). `/api/agent/checkin` is bearer-only and exempt.
- Login throttle: 5 consecutive failures per email -> `locked_until = now()+60s`, 429 + Retry-After. Same 401 copy for unknown email and wrong password; a dummy argon2 verify runs for unknown emails (timing).
- Device tokens: 32 random bytes, stored as sha256 (not argon2: high-entropy, verified ~80x/s).

## 3. State ownership
Server owns all domain state and all derived values: health band, status, tallies, summary, rule/hysteresis text, ring math, run status counts. The client owns UI state only (filters, selection, density, theme, sidebar collapse, drawer open, palette recents — localStorage). The client patches its fleet store from SSE but never computes health or alert state itself; on any doubt it refetches.

## 4. Representation
- Metrics: `real` percent 0-100, rounded to 1 decimal at ingest; JSON numbers. Disk is stored as `disk_free`; health uses `100 - disk_free`. `real` is exact enough for 1-decimal percents and halves row width vs `double`/`numeric` on the largest table.
- Timestamps: `timestamptz`, serialized RFC 3339 UTC (`time` crate). Durations as integers with unit suffix (`_seconds`, `_ms`).
- IDs: **UUID v4** (`gen_random_uuid()`) for every addressable entity: safe to expose in URLs, generated without round-trips, no enumeration, and index locality is irrelevant at ~100k rows. Samples use the natural key `(device_id, ts)`; `alert_events` uses bigint identity (never addressed). SSE `seq` is an in-memory u64 (resets on restart -> clients resync).
- Enums: text + CHECK in SQL, snake_case strings in JSON, Rust enums via serde/sqlx.
- Pagination: keyset cursor = base64 of `(sort key, id)`; never offset.

## 5. Top 3 risks at 10x (2,400 devices, ~50 browser tabs) and mitigations
1. **Samples volume** (~6.9M rows/day, 80 inserts/s). Mitigations: narrow rows (uuid + ts + 3 real), PK `(device_id, ts)` as the only btree, BRIN on ts for the hourly batched prune, server-side bucketing (`points` <= 720) so chart reads touch one device's range only. Escape hatch if prune I/O hurts: daily range partitions + `DROP PARTITION` (no API change).
2. **SSE fan-out and payload size.** A per-device event stream would be 80 events/s x 50 tabs. Mitigations: coalesced one delta per tick with only changed devices (~160 per tick at 10x, ~15 KB), `Arc` shared payload serialized once, bounded broadcast + `resync` on lag instead of unbounded buffers, 15 s ping so nginx (`proxy_buffering off`, `proxy_read_timeout 1h`) keeps the stream open.
3. **Ingest write amplification and lock contention** (sample + device row + monitor_state x applicable monitors + alerts in one tx, while users ack the same alerts). Mitigations: monitors cached in memory, monitor_state upserted only when counters change, the simulator batches its tick's check-ins with bounded concurrency (pool of 10 connections), alert user actions are single-row updates guarded by state (`WHERE state = ...`) returning 409 rather than blocking, alert evidence copied once at open/resolve.

## 6. FLOW -> ENDPOINT
| Screen | Action | Endpoint(s) |
|---|---|---|
| Sign-in | load app / decide route | GET /api/auth/me |
| Sign-in | submit, error, lockout | POST /api/auth/login (401, 429) |
| Shell | sign out | POST /api/auth/logout |
| Shell | Live / Polling / Offline dot, Alerts badge | GET /api/fleet/stream (summary in fleet.delta); polling GET /api/fleet |
| Shell | Cmd+K palette device search | GET /api/devices?q= |
| Shell | palette "Run script on ..." | GET /api/scripts, POST /api/runs |
| Fleet | initial grid, summary strip, Tag filter values | GET /api/fleet |
| Fleet | client filter + section headers/tallies | GET /api/clients |
| Fleet | live tiles, pulse on new alert, aria-live critical | GET /api/fleet/stream (fleet.delta, alert.opened) |
| Fleet | stream drop fallback (10 s) | GET /api/fleet |
| Fleet | hover card sparklines | GET /api/devices/{id}/samples?points=96 |
| Fleet | drawer (sparklines, alerts, quick actions) | GET /api/devices/{id}, GET /api/devices/{id}/samples |
| Fleet | selection bar "Run script" / Shift+R | GET /api/scripts, POST /api/runs |
| Device | header, open alerts, recent runs, pending patches | GET /api/devices/{id} |
| Device | 24 h charts + threshold lines, live update | GET /api/devices/{id}/samples; refetch on fleet.delta for this id |
| Device | Run script (r) | GET /api/scripts, POST /api/runs |
| Alerts | list + filters (severity, state, client, search) | GET /api/alerts |
| Alerts | explanation pane (rule, evidence, hysteresis, timeline) | GET /api/alerts/{id} |
| Alerts | a / r / Shift+A on selection | POST /api/alerts/{id}/ack, POST /api/alerts/{id}/resolve (one call per selected id) |
| Alerts | toast Undo | POST /api/alerts/{id}/reopen |
| Alerts | Enter / Open device | GET /api/devices/{id} |
| Alerts | "3 new alerts", live state changes | GET /api/fleet/stream (alert.opened, alert.updated) |
| Automation | scripts table + editor | GET /api/scripts |
| Automation | new script (n), save (Cmd+S) | POST /api/scripts, PUT /api/scripts/{id} |
| Automation | Run... modal device picker, "Select all 41" | GET /api/clients, GET /api/devices?client_id=&tag= |
| Automation | Run on N devices (Cmd+Enter) | POST /api/runs |
| Automation | runs table | GET /api/runs |
| Automation | results table, rows stream in | GET /api/runs/{id}; refetch on run.result |
| Automation | output pane | GET /api/runs/{id}/results/{device_id} |
| Automation | monitors table + N/M helper text | GET /api/monitors (sample_interval_seconds) |
| Automation | monitor edit drawer save / new | PUT /api/monitors/{id}, POST /api/monitors |
| Patches | catalogue | GET /api/patches |
| Patches | Approve modal ("Canary 5%, 12 devices") | POST /api/rollouts (ring sizes in 201) |
| Patches | rollouts list (j/k, Enter) | GET /api/rollouts |
| Patches | rollout view, lanes, failed devices | GET /api/rollouts/{id} |
| Patches | lanes fill live, halt banner | GET /api/fleet/stream (rollout.progress) |
| Patches | threshold editor | PATCH /api/rollouts/{id} |
| Patches | Start (s), Pause/Resume (p), Cancel rollout | POST /api/rollouts/{id}/start, /pause, /resume, /cancel |
| Agent | check-in (real agent + simulator) | POST /api/agent/checkin |

Reverse check (endpoint -> screen): all 34 endpoints appear in the table above; none is unused. Deliberately absent: delete for monitors/scripts (no screen action; monitors use `enabled`), bulk alert actions (Shift+A loops per id; <= tens of calls), separate fleet summary (in snapshot + every delta), script detail (list carries bodies).

Notes for lanes:
- Spec helper "about 6 minutes at 2 s ticks" is inconsistent; compute it as `N x sample_interval_seconds` (3 x 30 s = "about 90 seconds"). Design lead to adjust copy.
- Rollout states add `paused` and `cancelled` to the brief's draft/running/halted/completed (required by Pause and Cancel rollout).
- Status `degraded` = online with an open warning or critical alert; `offline` = 3 missed check-ins.

Freeze gate: passed (every screen action maps to an endpoint; every endpoint maps to a screen or the agent protocol).
