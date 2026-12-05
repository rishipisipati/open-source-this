-- 0002: graphs and version history. Backend copies this file to api/migrations/0002_graphs.sql.
-- Every index states the query it serves. Sizes: ~500 users, ~100k graphs + versions in total.

CREATE TABLE graphs (
    id                 bigint      GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    owner_id           bigint      NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    title              text        NOT NULL CHECK (length(btrim(title)) BETWEEN 1 AND 120),
    -- GraphState JSON (openapi components.schemas.GraphState); validated in Rust, shape-checked here.
    state              jsonb       NOT NULL CHECK (
                                       jsonb_typeof(state) = 'object'
                                       AND jsonb_typeof(state -> 'expressions') = 'array'
                                       AND jsonb_array_length(state -> 'expressions') <= 100
                                       AND pg_column_size(state) <= 1048576),
    revision           bigint      NOT NULL DEFAULT 1 CHECK (revision >= 1),  -- optimistic concurrency
    share_slug         text        CHECK (share_slug ~ '^[A-Za-z0-9_-]{16}$'), -- NULL = private
    sample             boolean     NOT NULL DEFAULT false,                    -- "Sample" badge
    next_version_seq   integer     NOT NULL DEFAULT 1 CHECK (next_version_seq >= 1), -- seq allocator, read under the row lock
    -- Lazily rendered thumbnail body (theme-neutral; theme <style> injected when served).
    thumbnail_svg      text,
    thumbnail_revision bigint,
    created_at         timestamptz NOT NULL DEFAULT now(),
    updated_at         timestamptz NOT NULL DEFAULT now(),
    CHECK ((thumbnail_svg IS NULL) = (thumbnail_revision IS NULL)),
    CHECK (updated_at >= created_at)
);
-- Library: WHERE owner_id = $1 [AND title ILIKE $q] ORDER BY updated_at DESC, id DESC with keyset cursor.
-- (A user's graphs are few hundred at most, so ILIKE over this range needs no trigram index.)
CREATE INDEX graphs_owner_updated_idx ON graphs (owner_id, updated_at DESC, id DESC);
-- Public view / embed: WHERE share_slug = $1; also guarantees slug uniqueness. Partial: most graphs are private.
CREATE UNIQUE INDEX graphs_share_slug_uq ON graphs (share_slug) WHERE share_slug IS NOT NULL;

CREATE TABLE graph_versions (
    graph_id   bigint      NOT NULL REFERENCES graphs (id) ON DELETE CASCADE,
    seq        integer     NOT NULL CHECK (seq >= 1),          -- "Version 4"; never reused per graph
    kind       text        NOT NULL CHECK (kind IN ('manual', 'auto')),
    label      text        CHECK (label IS NULL OR length(btrim(label)) BETWEEN 1 AND 80),
    state      jsonb       NOT NULL CHECK (
                               jsonb_typeof(state) = 'object'
                               AND jsonb_typeof(state -> 'expressions') = 'array'),
    created_at timestamptz NOT NULL DEFAULT now(),
    -- History list (ORDER BY seq DESC), get/rename/restore by (graph_id, seq), "newest version" for the
    -- 10-minute checkpoint rule, oldest-auto pruning (<= 200 rows per graph) and the FK cascade all use this.
    PRIMARY KEY (graph_id, seq)
);
