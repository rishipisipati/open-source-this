# Muster — brief

An open-source alternative inspired by **RMM (remote monitoring & management) consoles for MSPs / IT teams**.
Never use any vendor's name, logo, copy or assets. Describe it only as "an open-source RMM inspired by MSP fleet consoles".

## The core experience
An IT technician responsible for a few hundred endpoints across several client organisations opens one screen
and immediately sees which machines are unhealthy, why, and what to do about it. They triage alerts, run a script
on one or many devices and watch output come back, and roll patches out in stages without breaking everyone at once.

What customers of commercial RMMs pay for:
- an always-on agent that reports CPU / memory / disk / uptime / pending patches;
- threshold monitors that raise alerts; an alert queue technicians work through;
- remote script execution ("procedures") against devices or groups;
- patch management with approval and deployment.

Agents need real endpoints, so Muster ships a **built-in fleet simulator** (a Tokio task in the API) that drives
~240 simulated devices through the SAME ingest code path a real agent would use (`POST /api/agent/checkin`
with a per-device token). Real agents are out of scope, but the protocol is documented and exercised.

## Why Muster is better (put these in the README)
1. **Explainable alerts.** Every alert shows the monitor rule, the exact samples that tripped it, and the hysteresis
   that prevents flapping (an alert opens after N consecutive breaches and auto-resolves after M healthy samples).
   No mystery alerts, no alert storms.
2. **Patch rings with a circuit breaker.** Approve a patch → it deploys ring by ring (Canary → Early → Broad);
   each ring has a failure-rate threshold and the rollout halts automatically if it is exceeded, with the reason shown.
3. **Self-hosted, no per-endpoint licence, keyboard-first.** One `docker compose up`; j/k/a/r triage in the alert
   inbox; command palette (⌘K) to jump to any device.

## Name
**Muster** — "muster your fleet". Slug: `muster`.

## Domain model (keep it this small)
- **Client** (an MSP customer org, e.g. "Harbor Dental", "Northwind Logistics") — 6 seeded clients.
- **Device**: hostname, client, OS (windows/macos/linux), role (workstation/server), tags, last_seen, status
  (online / offline / degraded), latest metrics (cpu %, mem %, disk free %), agent token hash.
- **Sample**: per-device time series (cpu, mem, disk_free, ts). Keep 24 h; prune older in the simulator tick.
- **Monitor**: name, metric, comparator, threshold, breach_count (N), clear_count (M), severity, scope (all / client / tag).
- **Alert**: device, monitor, severity, state (open / acknowledged / resolved), opened_at, evidence (the samples),
  resolved_by (auto / user).
- **Script**: name, language label (powershell/bash), body, description. Seeded library of ~8 scripts.
- **Run**: script × device set → per-device result (queued / running / succeeded / failed, exit code, output).
  The simulator "executes" runs deterministically with realistic output after a short delay.
- **Patch**: KB-style id (invented), title, severity, OS, released_at; **Rollout**: patch, rings, state
  (draft / running / halted / completed), per-ring progress (installed / failed / pending), halt reason.
  Rings are fixed: Canary (5 %), Early (25 %), Broad (rest) with per-ring failure threshold (default 10 %).

All domain logic (simulation, monitor evaluation + hysteresis, run execution, rollout progression and circuit
breaker, fleet aggregations) lives in the **Rust API**. The frontend never re-implements it.

## SCOPE BOX (hard caps)
- **≤ 40 API endpoints** — a ceiling, only what the screens need. **5 screens + sign-in**:
  1. **Fleet** (main screen, SIGNATURE): live health grid of all devices — one tile per device, grouped by client,
     coloured by worst live metric, pulsing when an alert opens; filter by client/OS/status/tag; hover shows metrics,
     click opens a device drawer with sparklines. Live via one SSE stream (`/api/fleet/stream`) emitting compact
     deltas every ~2 s; fall back to polling if SSE drops.
  2. **Device** detail: header + 24 h metric charts, open alerts, recent runs, pending patches, "Run script" action.
  3. **Alerts** inbox: keyboard-first triage (j/k move, a ack, r resolve, Enter open), filter by severity/state/client,
     right pane shows the explanation (rule, evidence samples chart, hysteresis).
  4. **Automation**: script library (view/create/edit), run a script on a selection (device picker by client/tag),
     live run results table with per-device output; monitors list with edit form (thresholds, N/M).
  5. **Patches**: patch catalogue + rollouts; a rollout view shows the three rings as progress lanes that fill live;
     approve / start / pause / resume; halted state shows the circuit-breaker reason.
- ONE signature interaction: the **live fleet grid** (with the patch ring lanes as a secondary live view).
- Realistic seed data: 6 clients, ~240 devices with believable hostnames (e.g. `HD-FRONTDESK-03`, `nw-db-01`),
  8 monitors, 8 scripts, ~12 patches, one completed and one halted rollout, ~30 historical alerts.
- Simulator: tunable via env (`MUSTER_SIMULATOR=on`, tick seconds). Injects incidents (a disk filling, a CPU-pegged
  server, a site going offline) so the demo always has something happening.
- Auth: users table + argon2id + server-side sessions (HttpOnly cookie). One seeded demo admin.

## OUT of scope
Real agents/installers, remote desktop, ticketing/PSA, billing, imports/exports, user/role management,
multi-tenancy (single MSP instance; clients are data, not tenants), notifications (email/Slack), SSO,
software inventory beyond pending patches, mobile layouts beyond "doesn't break".

## Stack
Rust (Axum + Tokio, sqlx, Postgres) · Svelte 5 runes + TS strict + Tailwind 4 (Vite) · docker compose · AWS docs.
Distinctive, dense, calm "operations console" UI; excellent dark mode (technicians live in it); good empty states.
