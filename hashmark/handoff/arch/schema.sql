-- 0002: Hashmark domain tables. Backend copies this to api/migrations/0002_domain.sql.
-- The analysis "session" of the UI is `matches` (auth `sessions` already exists in 0001).
-- All times are integer milliseconds (bigint). Every index states the query it serves.
-- One team per install: no tenant column; created_by is for attribution only.

CREATE EXTENSION IF NOT EXISTS btree_gist; -- equality on bigint/text inside the toggle exclusion constraint

-- ---------------------------------------------------------------- code windows
CREATE TABLE code_windows (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name        text        NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    version     integer     NOT NULL DEFAULT 1 CHECK (version >= 1), -- optimistic concurrency for PUT
    archived_at timestamptz,                                           -- "delete" = archive; instances keep their codes
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now()
);
-- No extra index: tens of windows per install; the list is a seq scan.

CREATE TABLE label_groups (
    id             bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    code_window_id bigint  NOT NULL REFERENCES code_windows (id) ON DELETE CASCADE,
    name           text    NOT NULL CHECK (length(name) BETWEEN 1 AND 40),
    position       integer NOT NULL CHECK (position >= 0),
    archived_at    timestamptz
);
-- Loading a window document fetches its groups.
CREATE INDEX label_groups_window_idx ON label_groups (code_window_id);

-- Instance, toggle and label buttons share one table so instances and labels have one FK target.
CREATE TABLE buttons (
    id              bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    code_window_id  bigint  NOT NULL REFERENCES code_windows (id) ON DELETE CASCADE,
    kind            text    NOT NULL CHECK (kind IN ('instance', 'toggle', 'label')),
    name            text    NOT NULL CHECK (length(name) BETWEEN 1 AND 40),
    hotkey          text    CHECK (hotkey ~ '^(Shift\+)?[A-Z0-9]$' AND hotkey NOT IN ('J', 'K', 'L')),
    color_token     text    NOT NULL CHECK (color_token ~ '^code-([1-9]|10)$'),
    lead_ms         integer NOT NULL DEFAULT 0 CHECK (lead_ms BETWEEN 0 AND 120000),
    lag_ms          integer NOT NULL DEFAULT 0 CHECK (lag_ms BETWEEN 0 AND 120000),
    exclusive_group text    CHECK (length(exclusive_group) BETWEEN 1 AND 40),
    sim_event       text    CHECK (sim_event IN ('shot','goal','corner','free_kick','throw_in','foul','offside','cross','tackle','save')),
    label_group_id  bigint  REFERENCES label_groups (id),
    position        integer NOT NULL CHECK (position >= 0),
    archived_at     timestamptz,
    CHECK ((kind = 'label') = (label_group_id IS NOT NULL)),      -- labels belong to exactly one group
    CHECK (exclusive_group IS NULL OR kind = 'toggle'),          -- exclusivity is a toggle concept
    CHECK (sim_event IS NULL OR kind = 'instance'),              -- practice scoring matches point events
    UNIQUE (id, label_group_id)                                  -- target of instance_labels' composite FK
);
-- Loading a window document fetches its buttons in order.
CREATE INDEX buttons_window_idx ON buttons (code_window_id, position);
-- A hotkey means one thing per live window (the editor shows "S is already used by Shot").
CREATE UNIQUE INDEX buttons_hotkey_uq ON buttons (code_window_id, hotkey)
    WHERE hotkey IS NOT NULL AND archived_at IS NULL;

-- ---------------------------------------------------------------- matches (UI: sessions)
CREATE TABLE matches (
    id             bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name           text        NOT NULL CHECK (length(name) BETWEEN 1 AND 120),
    opponent       text        NOT NULL DEFAULT '' CHECK (length(opponent) <= 120),
    played_on      date        NOT NULL DEFAULT current_date,
    kind           text        NOT NULL CHECK (kind IN ('video', 'sim')),
    sim_variant    text        CHECK (sim_variant IN ('match', 'drill')),
    seed           bigint      CHECK (seed BETWEEN 0 AND 4294967295), -- u32: exact in JS numbers and in the PRNG
    code_window_id bigint      REFERENCES code_windows (id),          -- windows are archived, never hard-deleted
    duration_ms    bigint      CHECK (duration_ms > 0),               -- sim: derived from seed; video: client-reported
    video_file     text,                                              -- file name inside HASHMARK_MEDIA_DIR (never a path from the client)
    video_mime     text        CHECK (video_mime IN ('video/mp4', 'video/webm', 'video/quicktime')),
    video_bytes    bigint      CHECK (video_bytes > 0),
    created_by     bigint      REFERENCES users (id) ON DELETE SET NULL,
    created_at     timestamptz NOT NULL DEFAULT now(),
    CHECK (kind = 'sim' OR (seed IS NULL AND sim_variant IS NULL)),
    CHECK (kind = 'video' OR (seed IS NOT NULL AND sim_variant IS NOT NULL AND duration_ms IS NOT NULL AND video_file IS NULL)),
    CHECK ((video_file IS NULL) = (video_mime IS NULL) AND (video_file IS NULL) = (video_bytes IS NULL))
);
-- Library list sorts by played_on DESC over a few hundred rows; no index needed at 10x.
-- users FK (SET NULL on delete) is never exercised in-product (no user management).

-- ---------------------------------------------------------------- instances
CREATE TABLE instances (
    id              bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    match_id        bigint      NOT NULL REFERENCES matches (id) ON DELETE CASCADE,
    button_id       bigint      NOT NULL REFERENCES buttons (id),     -- RESTRICT: buttons are archived instead
    toggle          boolean     NOT NULL,                             -- snapshot of button kind at creation
    exclusive_group text,                                             -- snapshot of the toggle's group at creation
    t_ms            bigint      NOT NULL CHECK (t_ms >= 0),           -- press time (scoring)
    start_ms        bigint      NOT NULL CHECK (start_ms >= 0),
    end_ms          bigint,                                           -- NULL = toggle still running
    notes           text        NOT NULL DEFAULT '' CHECK (length(notes) <= 2000),
    created_at      timestamptz NOT NULL DEFAULT now(),
    CHECK (end_ms IS NULL OR end_ms > start_ms),
    CHECK (end_ms IS NOT NULL OR toggle),
    CHECK (exclusive_group IS NULL OR toggle),
    -- Toggles in the same exclusive group never overlap within a match. An open toggle's range is
    -- [start, +inf), so it blocks everything after it until the server closes it in the same transaction.
    -- The domain code (domain/windowing) closes/clamps first; this constraint is the backstop (-> 409).
    CONSTRAINT instances_toggle_exclusive EXCLUDE USING gist (
        match_id WITH =, exclusive_group WITH =, int8range(start_ms, end_ms) WITH &&
    ) WHERE (exclusive_group IS NOT NULL)
);
-- Timeline/list load: all instances of a match ordered by start (also serves "most recent instance",
-- which scans at most ~5000 rows of one match).
CREATE INDEX instances_match_start_idx ON instances (match_id, start_ms);
-- At most one running toggle per button per match (second press stops it).
CREATE UNIQUE INDEX instances_one_open_toggle_uq ON instances (match_id, button_id) WHERE end_ms IS NULL;
-- No index on button_id: buttons are never deleted, and matrix/sorter group in Rust per match.

CREATE TABLE instance_labels (
    instance_id    bigint NOT NULL REFERENCES instances (id) ON DELETE CASCADE,
    label_id       bigint NOT NULL,
    label_group_id bigint NOT NULL,
    PRIMARY KEY (instance_id, label_id),                 -- loading labels per instance (batch by instance_id)
    UNIQUE (instance_id, label_group_id),               -- invariant: at most one label per group per instance
    FOREIGN KEY (label_id, label_group_id) REFERENCES buttons (id, label_group_id) -- label really is in that group
);

-- ---------------------------------------------------------------- playlists
CREATE TABLE playlists (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name       text        NOT NULL CHECK (length(name) BETWEEN 1 AND 120),
    created_by bigint      REFERENCES users (id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()  -- bumped by every item change (list sorts by it)
);

CREATE TABLE playlist_items (
    id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    playlist_id  bigint  NOT NULL REFERENCES playlists (id) ON DELETE CASCADE,
    position     integer NOT NULL CHECK (position >= 0),
    instance_id  bigint  REFERENCES instances (id) ON DELETE SET NULL, -- clip survives instance delete
    match_id     bigint  NOT NULL REFERENCES matches (id) ON DELETE CASCADE, -- clip dies with its footage
    title        text    NOT NULL CHECK (length(title) BETWEEN 1 AND 120),
    start_ms     bigint  NOT NULL CHECK (start_ms >= 0),
    end_ms       bigint  NOT NULL,
    telestration jsonb   CHECK (telestration IS NULL OR jsonb_typeof(telestration) = 'object'), -- shape doc validated in Rust
    CHECK (end_ms > start_ms),
    -- Dense ordering; deferred so a reorder can rewrite positions in one transaction.
    CONSTRAINT playlist_items_position_uq UNIQUE (playlist_id, position) DEFERRABLE INITIALLY DEFERRED
);
-- (The unique constraint above also serves "items of a playlist in order".)
-- ON DELETE SET NULL from instances looks items up by instance.
CREATE INDEX playlist_items_instance_idx ON playlist_items (instance_id) WHERE instance_id IS NOT NULL;
-- ON DELETE CASCADE from matches looks items up by match.
CREATE INDEX playlist_items_match_idx ON playlist_items (match_id);
