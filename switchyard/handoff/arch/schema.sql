-- 0002: Switchyard domain tables (users/sessions are in 0001). BACKEND: copy to api/migrations/0002_domain.sql.
-- Conventions: bigint identity ids, timestamptz everywhere, counts are integers, every index names the query it serves.
-- Scale target: ~100k profiles, a few million events (10x of the seed). No partitioning, no extra services.

CREATE EXTENSION IF NOT EXISTS pg_trgm;  -- profile search (contrib; available on RDS and the postgres image)

-- ---------------------------------------------------------------- profiles
CREATE TABLE profiles (
    id            bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    external_id   text        NOT NULL CHECK (length(external_id) BETWEEN 1 AND 128),
    email         text        CHECK (email IS NULL OR position('@' in email) > 1),
    phone         text,
    first_name    text,
    last_name     text,
    display_name  text        GENERATED ALWAYS AS (
                      coalesce(nullif(trim(coalesce(first_name, '') || ' ' || coalesce(last_name, '')), ''), external_id)
                  ) STORED,
    timezone      text        NOT NULL DEFAULT 'UTC',          -- IANA name, validated by the API (chrono-tz)
    signed_up_at  timestamptz,
    attributes    jsonb       NOT NULL DEFAULT '{}' CHECK (jsonb_typeof(attributes) = 'object'), -- plan, country, unsubscribed, ...
    created_at    timestamptz NOT NULL DEFAULT now(),
    updated_at    timestamptz NOT NULL DEFAULT now(),
    last_event_at timestamptz
);
-- Ingest upserts profiles by external id (ON CONFLICT target); one profile per external id.
CREATE UNIQUE INDEX profiles_external_id_uq ON profiles (external_id);
-- Profiles table default order (name, id) with OFFSET paging; keeps page N cheap without a sort of 100k rows.
CREATE INDEX profiles_display_name_idx ON profiles (lower(display_name), id);
-- `q` search: ILIKE '%q%' over name + email + external id, served by a trigram index instead of a seq scan.
CREATE INDEX profiles_search_trgm ON profiles USING gin (
    (lower(display_name || ' ' || coalesce(email, '') || ' ' || external_id)) gin_trgm_ops);

-- ---------------------------------------------------------------- events
CREATE TABLE events (
    id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    profile_id   bigint      NOT NULL REFERENCES profiles (id) ON DELETE CASCADE,
    name         text        NOT NULL CHECK (name ~ '^[a-z][a-z0-9_]{0,63}$'),
    ts           timestamptz NOT NULL,
    props        jsonb       NOT NULL DEFAULT '{}' CHECK (jsonb_typeof(props) = 'object'),
    client_id    text        CHECK (length(client_id) <= 64),   -- idempotency key from the sender
    received_at  timestamptz NOT NULL DEFAULT now(),
    processed_at timestamptz                                     -- set by the live runner once entries/waits/goals saw it
);
-- Simulate replay + segment preview: one range scan of the window, index-only (no props), grouped per profile in Rust.
CREATE INDEX events_ts_idx ON events (ts) INCLUDE (profile_id, name);
-- Profile detail "recent events", per-profile trace/segment checks in the runner; also covers the FK.
CREATE INDEX events_profile_ts_idx ON events (profile_id, ts DESC);
-- Runner picks unprocessed events (FOR UPDATE SKIP LOCKED); partial so it stays tiny. Avoids the id-cursor gap
-- problem (identity values commit out of order under concurrent ingest).
CREATE INDEX events_unprocessed_idx ON events (id) WHERE processed_at IS NULL;
-- Idempotent ingest: a repeated client_id is a duplicate (ON CONFLICT DO NOTHING).
CREATE UNIQUE INDEX events_client_id_uq ON events (client_id) WHERE client_id IS NOT NULL;

-- Catalog of event names, upserted once per ingest batch (GET /api/catalog without a GROUP BY over millions of rows).
CREATE TABLE event_types (
    name         text        PRIMARY KEY CHECK (name ~ '^[a-z][a-z0-9_]{0,63}$'),
    total        bigint      NOT NULL DEFAULT 0 CHECK (total >= 0),
    last_seen_at timestamptz NOT NULL
);

-- ---------------------------------------------------------------- segments, templates
CREATE TABLE segments (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name        text        NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    description text        CHECK (length(description) <= 200),
    rules       jsonb       NOT NULL CHECK (jsonb_typeof(rules) = 'object'), -- RuleGroup, validated by domain::segment
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now()
);
-- Unique names (409 on create/rename); case-insensitive so "Cart active" and "cart active" collide.
CREATE UNIQUE INDEX segments_name_uq ON segments (lower(name));

CREATE TABLE templates (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name       text        NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    channel    text        NOT NULL CHECK (channel IN ('email', 'sms', 'push')),
    subject    text        CHECK (length(subject) <= 200),
    body       text        NOT NULL CHECK (length(body) BETWEEN 1 AND 10000),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CHECK ((channel = 'sms') = (subject IS NULL))   -- email subject / push title required; sms has none
);
-- Unique names per channel (409); the Messages tabs list by channel, which this index also orders.
CREATE UNIQUE INDEX templates_channel_name_uq ON templates (channel, lower(name));

-- ---------------------------------------------------------------- journeys + immutable versions
CREATE TABLE journeys (
    id             bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name           text        NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    status         text        NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'live', 'paused')),
    draft_graph    jsonb       NOT NULL DEFAULT '{"goal": null, "nodes": [], "edges": []}',
    draft_revision integer     NOT NULL DEFAULT 1 CHECK (draft_revision > 0),  -- optimistic concurrency (409)
    live_version   integer,                                                     -- version new entries use
    created_at     timestamptz NOT NULL DEFAULT now(),
    updated_at     timestamptz NOT NULL DEFAULT now(),
    updated_by     bigint      REFERENCES users (id) ON DELETE SET NULL,
    CHECK ((status = 'draft') = (live_version IS NULL))
);
-- Unique journey names (409 on create).
CREATE UNIQUE INDEX journeys_name_uq ON journeys (lower(name));

CREATE TABLE journey_versions (
    journey_id   bigint      NOT NULL REFERENCES journeys (id) ON DELETE CASCADE,
    version      integer     NOT NULL CHECK (version > 0),
    graph        jsonb       NOT NULL,
    published_at timestamptz NOT NULL DEFAULT now(),
    published_by bigint      REFERENCES users (id) ON DELETE SET NULL,
    PRIMARY KEY (journey_id, version)   -- version list/get and FK target; no extra index needed
);
ALTER TABLE journeys ADD CONSTRAINT journeys_live_version_fk
    FOREIGN KEY (id, live_version) REFERENCES journey_versions (journey_id, version);

-- Versions are immutable: enrollments are pinned to them and traces must stay explainable.
CREATE FUNCTION journey_versions_immutable() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'journey_versions rows are immutable';
END $$;
CREATE TRIGGER journey_versions_no_update BEFORE UPDATE ON journey_versions
    FOR EACH ROW EXECUTE FUNCTION journey_versions_immutable();

-- ---------------------------------------------------------------- live state
CREATE TABLE enrollments (
    id             bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    journey_id     bigint      NOT NULL,
    version        integer     NOT NULL,
    profile_id     bigint      NOT NULL REFERENCES profiles (id) ON DELETE CASCADE,
    status         text        NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'completed')),
    node_id        text        NOT NULL,          -- current node (exit node once completed)
    wake_at        timestamptz,                   -- delay end, wait timeout or quiet-hours deferral; NULL = event-driven
    waiting_event  text,                          -- set while at a wait node
    holdout_arm    text        CHECK (holdout_arm IN ('treat', 'held')),
    entered_at     timestamptz NOT NULL,
    completed_at   timestamptz,
    converted_at   timestamptz,                   -- first goal event within goal.within_days of entry
    updated_at     timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (journey_id, version) REFERENCES journey_versions (journey_id, version) ON DELETE CASCADE,
    CHECK ((status = 'completed') = (completed_at IS NOT NULL))
);
-- At most one active enrollment per (journey, profile); also the entry-time "already in?" check.
CREATE UNIQUE INDEX enrollments_active_uq ON enrollments (journey_id, profile_id) WHERE status = 'active';
-- Runner tick: due enrollments (wake_at <= now) ... FOR UPDATE SKIP LOCKED, in wake order.
CREATE INDEX enrollments_due_idx ON enrollments (wake_at) WHERE status = 'active' AND wake_at IS NOT NULL;
-- Runner: match a new event to profiles waiting for it.
CREATE INDEX enrollments_waiting_idx ON enrollments (profile_id, waiting_event)
    WHERE status = 'active' AND waiting_event IS NOT NULL;
-- Profile detail memberships, trace lookup (latest per journey), re_entry=never check, goal matching by profile.
CREATE INDEX enrollments_profile_idx ON enrollments (profile_id, journey_id, entered_at DESC);
-- Journeys list: entered/converted 7d + daily sparkline; active_enrollments per version (FK also covered).
CREATE INDEX enrollments_journey_entered_idx ON enrollments (journey_id, version, entered_at);

-- Append-only step journal per enrollment: the live explain-trace (same TraceStep shape the simulator emits).
CREATE TABLE enrollment_steps (
    enrollment_id bigint      NOT NULL REFERENCES enrollments (id) ON DELETE CASCADE,
    seq           integer     NOT NULL CHECK (seq >= 0),
    at            timestamptz NOT NULL,
    node_id       text        NOT NULL,
    outcome       text        NOT NULL CHECK (outcome IN ('entered', 'sent', 'suppressed', 'deferred', 'delayed',
                                  'waiting', 'branched', 'timed_out', 'exited', 'converted')),
    port          text,
    detail        jsonb       NOT NULL DEFAULT '{}',  -- {text, predicates[], reason, caused_by_outbox_id, deferred_until}
    PRIMARY KEY (enrollment_id, seq)                  -- trace read is a PK range scan
);

-- Delivery integration point. Providers are out of scope; a built-in no-op dispatcher marks queued -> sent.
CREATE TABLE outbox (
    id            bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    enrollment_id bigint      NOT NULL REFERENCES enrollments (id) ON DELETE CASCADE,
    journey_id    bigint      NOT NULL REFERENCES journeys (id) ON DELETE CASCADE,
    node_id       text        NOT NULL,
    profile_id    bigint      NOT NULL REFERENCES profiles (id) ON DELETE CASCADE,
    template_id   bigint      REFERENCES templates (id) ON DELETE SET NULL,
    template_name text        NOT NULL,                 -- snapshot for display after edits
    channel       text        NOT NULL CHECK (channel IN ('email', 'sms', 'push')),
    status        text        NOT NULL CHECK (status IN ('queued', 'sent', 'suppressed')),
    reason        text        CHECK (reason IN ('frequency_cap', 'no_contact', 'unsubscribed', 'render_error')),
    reason_text   text,
    subject       text,                                 -- rendered
    body          text,                                 -- rendered (NULL when suppressed before rendering)
    created_at    timestamptz NOT NULL DEFAULT now(),
    sent_at       timestamptz,
    CHECK ((status = 'suppressed') = (reason IS NOT NULL)),
    CHECK ((status = 'sent') = (sent_at IS NOT NULL))
);
-- Idempotency: a message node fires at most once per enrollment (graphs are acyclic), so a re-run tick after a
-- crash hits ON CONFLICT DO NOTHING instead of double-sending.
CREATE UNIQUE INDEX outbox_enrollment_node_uq ON outbox (enrollment_id, node_id);
-- Profile detail outbox (latest 50) AND the frequency-cap window count (profile, created_at >= now - window).
CREATE INDEX outbox_profile_created_idx ON outbox (profile_id, created_at DESC);
-- Dispatcher picks queued rows; partial so it only holds the backlog.
CREATE INDEX outbox_queued_idx ON outbox (id) WHERE status = 'queued';
-- Simulation seeds the cap ledger with OTHER journeys' real sends in the window; FK cascade on journey delete.
CREATE INDEX outbox_journey_created_idx ON outbox (journey_id, created_at);

-- ---------------------------------------------------------------- guardrails (singleton)
CREATE TABLE guardrails (
    id                 boolean     PRIMARY KEY DEFAULT true CHECK (id),   -- exactly one row
    cap_enabled        boolean     NOT NULL DEFAULT true,
    cap_max_messages   integer     NOT NULL DEFAULT 2  CHECK (cap_max_messages BETWEEN 1 AND 50),
    cap_window_hours   integer     NOT NULL DEFAULT 24 CHECK (cap_window_hours BETWEEN 1 AND 168),
    quiet_enabled      boolean     NOT NULL DEFAULT true,
    quiet_start        time        NOT NULL DEFAULT '22:00',
    quiet_end          time        NOT NULL DEFAULT '08:00',               -- start > end wraps midnight
    quiet_channels     text[]      NOT NULL DEFAULT '{sms,push}'
                       CHECK (quiet_channels <@ ARRAY['email', 'sms', 'push']),
    default_timezone   text        NOT NULL DEFAULT 'UTC',
    updated_at         timestamptz NOT NULL DEFAULT now(),
    updated_by         bigint      REFERENCES users (id) ON DELETE SET NULL
);
INSERT INTO guardrails DEFAULT VALUES;
