-- Generated from handoff/arch/schema.sql (frozen contract). BEGIN/COMMIT removed: sqlx runs each migration in a transaction.
-- Muster schema, Postgres 16. Intended as migrations/0001_init.sql (sqlx migrate).
-- Conventions:
--   * Domain ids are UUID (gen_random_uuid(), built in since PG13). High-volume, never-addressed
--     rows (samples, alert_events) use composite keys or bigint identity.
--   * Enumerations are text + CHECK (cheap to evolve in a migration; map to Rust enums with
--     #[sqlx(type_name = "text", rename_all = "snake_case")]).
--   * Metrics are REAL percent 0..100, rounded to 1 decimal at ingest. Timestamps are timestamptz.
--   * Small tables (clients, monitors, scripts, patches, rollouts) get no secondary indexes:
--     at tens to hundreds of rows a sequential scan is faster than an index lookup.


-- ---------------------------------------------------------------- auth
CREATE TABLE users (
    id              uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    email           text NOT NULL,
    display_name    text NOT NULL,
    password_hash   text NOT NULL,                 -- argon2id PHC string
    failed_logins   integer NOT NULL DEFAULT 0,
    locked_until    timestamptz,
    created_at      timestamptz NOT NULL DEFAULT now()
);
-- Login lookup by email, case-insensitive; also enforces one account per email.
CREATE UNIQUE INDEX users_email_lower_uq ON users (lower(email));

CREATE TABLE sessions (
    token_hash          bytea PRIMARY KEY,          -- sha256(cookie token); the raw token is never stored
    user_id             uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_at          timestamptz NOT NULL DEFAULT now(),
    last_seen_at        timestamptz NOT NULL DEFAULT now(),
    expires_at          timestamptz NOT NULL,       -- sliding: last_seen_at + 12 h
    absolute_expires_at timestamptz NOT NULL        -- hard cap: created_at + 7 d
);
-- Hourly prune of expired sessions without scanning the table.
CREATE INDEX sessions_expires_at_idx ON sessions (expires_at);

-- ---------------------------------------------------------------- fleet
CREATE TABLE clients (
    id      uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    name    text NOT NULL UNIQUE,
    slug    text NOT NULL UNIQUE
);

CREATE TABLE devices (
    id                uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    client_id         uuid NOT NULL REFERENCES clients (id),
    hostname          text NOT NULL,
    os                text NOT NULL CHECK (os IN ('windows', 'macos', 'linux')),
    role              text NOT NULL CHECK (role IN ('workstation', 'server')),
    tags              text[] NOT NULL DEFAULT '{}',
    agent_token_hash  bytea NOT NULL,               -- sha256 of a 32-byte random token
    agent_version     text NOT NULL DEFAULT '',
    uptime_seconds    bigint NOT NULL DEFAULT 0,
    status            text NOT NULL DEFAULT 'offline' CHECK (status IN ('online', 'degraded', 'offline')),
    -- latest metrics, denormalised from the last sample so the fleet snapshot is one table scan
    cpu               real CHECK (cpu BETWEEN 0 AND 100),
    mem               real CHECK (mem BETWEEN 0 AND 100),
    disk_free         real CHECK (disk_free BETWEEN 0 AND 100),
    last_seen         timestamptz,
    created_at        timestamptz NOT NULL DEFAULT now()
);
-- Hostnames are unique case-insensitively (palette search and seeding rely on it).
CREATE UNIQUE INDEX devices_hostname_lower_uq ON devices (lower(hostname));
-- Every agent check-in authenticates by token hash: must be an index lookup, and unique.
CREATE UNIQUE INDEX devices_agent_token_hash_uq ON devices (agent_token_hash);
-- Client filter / per-client tallies, and the FK from devices to clients.
CREATE INDEX devices_client_id_idx ON devices (client_id);
-- No GIN on tags: ~2,400 rows max; a seq scan with `tags @> ARRAY[$1]` is sub-millisecond.

-- One row per check-in. Bounded: rows older than 24 h are deleted in batches every hour.
-- ~30 s check-ins -> 2,880 rows/device/day (~690k/day at 240 devices, ~6.9M at 2,400).
CREATE TABLE samples (
    device_id   uuid NOT NULL REFERENCES devices (id) ON DELETE CASCADE,
    ts          timestamptz NOT NULL,
    cpu         real NOT NULL CHECK (cpu BETWEEN 0 AND 100),
    mem         real NOT NULL CHECK (mem BETWEEN 0 AND 100),
    disk_free   real NOT NULL CHECK (disk_free BETWEEN 0 AND 100),
    -- The PK index on (device_id, ts) serves every read (per-device range scans for charts,
    -- evidence look-back) and rejects duplicate check-ins; no surrogate id is needed.
    PRIMARY KEY (device_id, ts)
);
-- Retention prune `DELETE ... WHERE ts < now() - interval '24 hours'`: rows arrive in ts order,
-- so a BRIN index is a few pages and lets the prune skip everything newer than the cutoff.
CREATE INDEX samples_ts_brin ON samples USING brin (ts);

-- ---------------------------------------------------------------- monitors and alerts
CREATE TABLE monitors (
    id               uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    name             text NOT NULL UNIQUE,
    metric           text NOT NULL CHECK (metric IN ('cpu', 'mem', 'disk_free')),
    comparator       text NOT NULL CHECK (comparator IN ('gt', 'lt')),
    threshold        real NOT NULL CHECK (threshold BETWEEN 0 AND 100),
    breach_count     integer NOT NULL CHECK (breach_count BETWEEN 1 AND 60),   -- N: open after N breaches in a row
    clear_count      integer NOT NULL CHECK (clear_count BETWEEN 1 AND 60),    -- M: auto-resolve after M healthy in a row
    severity         text NOT NULL CHECK (severity IN ('critical', 'warning', 'info')),
    scope            text NOT NULL CHECK (scope IN ('all', 'client', 'tag')),
    scope_client_id  uuid REFERENCES clients (id),
    scope_tag        text,
    enabled          boolean NOT NULL DEFAULT true,
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    CHECK ((scope = 'all'    AND scope_client_id IS NULL     AND scope_tag IS NULL)
        OR (scope = 'client' AND scope_client_id IS NOT NULL AND scope_tag IS NULL)
        OR (scope = 'tag'    AND scope_client_id IS NULL     AND scope_tag IS NOT NULL))
);

-- Hysteresis counters per (device, monitor), updated in the ingest transaction.
CREATE TABLE monitor_state (
    device_id             uuid NOT NULL REFERENCES devices (id) ON DELETE CASCADE,
    monitor_id            uuid NOT NULL REFERENCES monitors (id) ON DELETE CASCADE,
    consecutive_breaches  integer NOT NULL DEFAULT 0,
    consecutive_healthy   integer NOT NULL DEFAULT 0,
    updated_at            timestamptz NOT NULL DEFAULT now(),
    -- Ingest reads/upserts by device; the PK covers it.
    PRIMARY KEY (device_id, monitor_id)
);
-- Monitor edits reset counters `WHERE monitor_id = $1`; also backs the FK cascade.
CREATE INDEX monitor_state_monitor_id_idx ON monitor_state (monitor_id);

CREATE TABLE alerts (
    id                  uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    device_id           uuid NOT NULL REFERENCES devices (id) ON DELETE CASCADE,
    monitor_id          uuid NOT NULL REFERENCES monitors (id),
    -- rule snapshot at open time, so the explanation stays true after the monitor is edited
    monitor_name        text NOT NULL,
    metric              text NOT NULL CHECK (metric IN ('cpu', 'mem', 'disk_free')),
    comparator          text NOT NULL CHECK (comparator IN ('gt', 'lt')),
    threshold           real NOT NULL,
    breach_count        integer NOT NULL,
    clear_count         integer NOT NULL,
    severity            text NOT NULL CHECK (severity IN ('critical', 'warning', 'info')),
    state               text NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'acknowledged', 'resolved')),
    last_value          real NOT NULL,
    opened_at           timestamptz NOT NULL DEFAULT now(),
    acknowledged_at     timestamptz,
    acknowledged_by     uuid REFERENCES users (id),
    resolved_at         timestamptz,
    resolved_by         text CHECK (resolved_by IN ('auto', 'user')),
    resolved_by_user    uuid REFERENCES users (id),
    CHECK ((state = 'resolved') = (resolved_at IS NOT NULL AND resolved_by IS NOT NULL))
);
-- Hysteresis invariant: at most one unresolved alert per (device, monitor). Also serves
-- "open alerts for this device" (device detail, fleet tile counts) via the device_id prefix.
CREATE UNIQUE INDEX alerts_one_unresolved_uq ON alerts (device_id, monitor_id) WHERE state <> 'resolved';
-- Inbox default view (open/acknowledged), sorted severity then age; stays small however much history grows.
CREATE INDEX alerts_inbox_idx ON alerts (severity, opened_at DESC, id) WHERE state <> 'resolved';
-- Resolved/all-states browsing with keyset pagination on (opened_at, id) as history grows to 100k+.
CREATE INDEX alerts_opened_at_idx ON alerts (opened_at DESC, id);

-- Evidence copied at open (up to 10 samples before + the N breaches) and at auto-resolve
-- (the M healthy samples). Copied because samples are pruned after 24 h.
CREATE TABLE alert_evidence (
    alert_id  uuid NOT NULL REFERENCES alerts (id) ON DELETE CASCADE,
    ts        timestamptz NOT NULL,
    value     real NOT NULL,
    breached  boolean NOT NULL,
    -- Evidence is always read whole, per alert, in ts order: the PK is exactly that scan.
    PRIMARY KEY (alert_id, ts)
);

CREATE TABLE alert_events (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    alert_id   uuid NOT NULL REFERENCES alerts (id) ON DELETE CASCADE,
    at         timestamptz NOT NULL DEFAULT now(),
    kind       text NOT NULL CHECK (kind IN ('opened', 'acknowledged', 'reopened', 'resolved')),
    actor_user uuid REFERENCES users (id)          -- NULL = auto
);
-- Timeline for one alert in order.
CREATE INDEX alert_events_alert_id_idx ON alert_events (alert_id, at);

-- ---------------------------------------------------------------- automation
CREATE TABLE scripts (
    id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    name         text NOT NULL UNIQUE,
    language     text NOT NULL CHECK (language IN ('powershell', 'bash')),
    description  text NOT NULL DEFAULT '',
    body         text NOT NULL CHECK (length(body) <= 65536),
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE runs (
    id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    script_id    uuid NOT NULL REFERENCES scripts (id),
    -- snapshot: a run keeps the body it was started with
    script_name  text NOT NULL,
    language     text NOT NULL CHECK (language IN ('powershell', 'bash')),
    body         text NOT NULL,
    created_by   uuid NOT NULL REFERENCES users (id),
    created_at   timestamptz NOT NULL DEFAULT now()
);
-- Runs list, newest first, keyset on (created_at, id).
CREATE INDEX runs_created_at_idx ON runs (created_at DESC, id);

-- One row per (run, device). Its id is the agent job_id.
CREATE TABLE run_results (
    id             uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    run_id         uuid NOT NULL REFERENCES runs (id) ON DELETE CASCADE,
    device_id      uuid NOT NULL REFERENCES devices (id) ON DELETE CASCADE,
    status         text NOT NULL DEFAULT 'queued' CHECK (status IN ('queued', 'running', 'succeeded', 'failed')),
    dispatched_at  timestamptz,                    -- handed to the agent in a check-in response
    started_at     timestamptz,
    finished_at    timestamptz,
    exit_code      integer,
    stdout         text NOT NULL DEFAULT '',       -- capped at 64 KiB at write
    stderr         text NOT NULL DEFAULT '',       -- capped at 64 KiB at write
    truncated      boolean NOT NULL DEFAULT false,
    queued_at      timestamptz NOT NULL DEFAULT now(),
    -- Run detail lists results of one run; also one result per device per run.
    UNIQUE (run_id, device_id)
);
-- Device page "Recent runs" (last 10 for a device).
CREATE INDEX run_results_device_recent_idx ON run_results (device_id, queued_at DESC);
-- Check-in job pickup: undispatched jobs for this device. Partial, so it holds only the backlog.
CREATE INDEX run_results_pending_idx ON run_results (device_id) WHERE status = 'queued' AND dispatched_at IS NULL;

-- ---------------------------------------------------------------- patches
CREATE TABLE patches (
    id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    kb           text NOT NULL UNIQUE,              -- invented KB-style id, e.g. KB5041-3
    title        text NOT NULL,
    severity     text NOT NULL CHECK (severity IN ('critical', 'important', 'moderate', 'low')),
    os           text NOT NULL CHECK (os IN ('windows', 'macos', 'linux')),
    released_at  timestamptz NOT NULL
);

-- Which device still needs which patch (replaced from each check-in's pending_patches).
CREATE TABLE device_patches (
    device_id  uuid NOT NULL REFERENCES devices (id) ON DELETE CASCADE,
    patch_id   uuid NOT NULL REFERENCES patches (id) ON DELETE CASCADE,
    -- Device page "Pending patches" and per-check-in replace use the device_id prefix.
    PRIMARY KEY (device_id, patch_id)
);
-- Catalogue "devices needing it" counts and rollout target snapshot by patch.
CREATE INDEX device_patches_patch_id_idx ON device_patches (patch_id);

CREATE TABLE rollouts (
    id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    patch_id      uuid NOT NULL REFERENCES patches (id),
    state         text NOT NULL DEFAULT 'draft'
                  CHECK (state IN ('draft', 'running', 'paused', 'halted', 'completed', 'cancelled')),
    current_ring  text CHECK (current_ring IN ('canary', 'early', 'broad')),
    halt_reason   text,
    halt_count    integer NOT NULL DEFAULT 0,
    created_by    uuid NOT NULL REFERENCES users (id),
    created_at    timestamptz NOT NULL DEFAULT now(),
    started_at    timestamptz,
    completed_at  timestamptz
);
-- Business rule: one active (not completed/cancelled) rollout per patch; createRollout returns 409.
CREATE UNIQUE INDEX rollouts_one_active_per_patch_uq ON rollouts (patch_id)
    WHERE state IN ('draft', 'running', 'paused', 'halted');

CREATE TABLE rollout_rings (
    rollout_id               uuid NOT NULL REFERENCES rollouts (id) ON DELETE CASCADE,
    ring                     text NOT NULL CHECK (ring IN ('canary', 'early', 'broad')),
    share_pct                integer NOT NULL,                 -- 5, 25, 70
    failure_threshold_pct    real NOT NULL DEFAULT 10 CHECK (failure_threshold_pct BETWEEN 0 AND 100),
    breaker_baseline_failed  integer NOT NULL DEFAULT 0,       -- failures before the last resume-from-halt
    state                    text NOT NULL DEFAULT 'waiting'
                             CHECK (state IN ('waiting', 'running', 'completed', 'halted')),
    started_at               timestamptz,
    completed_at             timestamptz,
    -- Rings are always read per rollout (3 rows).
    PRIMARY KEY (rollout_id, ring)
);

-- Device set snapshotted at approval. Its id is the agent job_id for kind=patch.
CREATE TABLE rollout_targets (
    id             uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    rollout_id     uuid NOT NULL REFERENCES rollouts (id) ON DELETE CASCADE,
    device_id      uuid NOT NULL REFERENCES devices (id) ON DELETE CASCADE,
    ring           text NOT NULL CHECK (ring IN ('canary', 'early', 'broad')),
    -- pending: ring not released; queued: released by ticker, awaiting check-in;
    -- installing: handed to agent; installed / failed: final
    status         text NOT NULL DEFAULT 'pending'
                   CHECK (status IN ('pending', 'queued', 'installing', 'installed', 'failed')),
    error          text,
    dispatched_at  timestamptz,
    finished_at    timestamptz,
    UNIQUE (rollout_id, device_id)                 -- a device is in exactly one ring per rollout
);
-- Ticker and lanes: per-ring status counts for one rollout (GROUP BY ring, status) and release of the next ring.
CREATE INDEX rollout_targets_progress_idx ON rollout_targets (rollout_id, ring, status);
-- Check-in job pickup for patch installs; partial, holds only released-but-undelivered jobs.
CREATE INDEX rollout_targets_queued_idx ON rollout_targets (device_id) WHERE status = 'queued';

