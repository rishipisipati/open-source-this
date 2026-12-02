-- Split from handoff/arch/schema.sql (migrate: 0004_rules). Do not edit; add a new migration instead.
CREATE TABLE rule_sets (
    id                   bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    version              integer NOT NULL CHECK (version >= 1),
    status               text NOT NULL CHECK (status IN ('live','draft','archived')),
    rules                jsonb NOT NULL CHECK (jsonb_typeof(rules) = 'array' AND jsonb_array_length(rules) <= 20),
    revision             integer NOT NULL DEFAULT 1 CHECK (revision >= 1),  -- optimistic concurrency for draft saves/publish
    base_version         integer,
    note                 text CHECK (note IS NULL OR length(note) BETWEEN 1 AND 140),
    author_user_id       bigint NOT NULL REFERENCES users (id),             -- last saver (draft) / publisher (live, archived)
    updated_at           timestamptz NOT NULL,
    published_at         timestamptz,
    CHECK ((status = 'draft') = (published_at IS NULL)),
    CHECK (status = 'draft' OR note IS NOT NULL),
    CONSTRAINT rule_sets_version_key UNIQUE (version)                        -- index: GET /rules/versions/{version}, history order
);
CREATE UNIQUE INDEX rule_sets_one_live_idx ON rule_sets ((true)) WHERE status = 'live';   -- index: invariant, at most one live version
CREATE UNIQUE INDEX rule_sets_one_draft_idx ON rule_sets ((true)) WHERE status = 'draft'; -- index: invariant, at most one draft

ALTER TABLE sample_requests
    ADD FOREIGN KEY (decided_by_rule_version) REFERENCES rule_sets (version),
    ADD FOREIGN KEY (arrival_rule_version) REFERENCES rule_sets (version);
