-- Coffer schema, Postgres 16. Ship as api/migrations/0001_init.sql (sqlx migrate; runs in one transaction).
-- Conventions: uuid ids via gen_random_uuid() (core since PG 13, no extension), timestamptz everywhere,
-- bigint for sizes and versions, enums for closed vocabularies whose ORDER matters (role) or that the
-- reach engine matches on; text + CHECK for audit actions (easier to extend in a later migration).
-- Every index carries a one-line reason. No index exists without a query that needs it.

-- =========================================================================================
-- 1. Types
-- =========================================================================================
CREATE TYPE principal_kind AS ENUM ('user', 'group', 'agent');
-- Declaration order IS the role order: max(role) and role >= 'viewer' work natively.
CREATE TYPE grant_role     AS ENUM ('previewer', 'viewer', 'editor', 'manager');
CREATE TYPE label_name     AS ENUM ('public', 'internal', 'confidential', 'restricted');
CREATE TYPE rule_effect    AS ENUM ('allow', 'block');
CREATE TYPE item_kind      AS ENUM ('folder', 'file');
CREATE TYPE source_kind    AS ENUM ('local', 's3');
CREATE TYPE link_access    AS ENUM ('org', 'anyone');
CREATE TYPE scan_status    AS ENUM ('running', 'succeeded', 'failed');
CREATE TYPE receipt_via    AS ENUM ('api', 'console');

-- =========================================================================================
-- 2. Org state: one row. policy_version is bumped by triggers whenever a reach input changes;
--    previews return it, commits send it back as if_policy_version (409 stale_policy on mismatch).
-- =========================================================================================
CREATE TABLE org_state (
    id             boolean     PRIMARY KEY DEFAULT true CHECK (id),
    policy_version bigint      NOT NULL DEFAULT 1,
    updated_at     timestamptz NOT NULL DEFAULT now()
);
INSERT INTO org_state DEFAULT VALUES;

CREATE FUNCTION bump_policy_version() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    UPDATE org_state SET policy_version = policy_version + 1, updated_at = now();
    RETURN NULL;
END $$;

-- =========================================================================================
-- 3. Principals: one id space for users, groups and agents (grants reference principals.id).
--    Subtype tables carry a constant kind and a composite FK so a row can only attach to a
--    principal of the matching kind.
-- =========================================================================================
CREATE TABLE principals (
    id         uuid           PRIMARY KEY DEFAULT gen_random_uuid(),
    kind       principal_kind NOT NULL,
    name       text           NOT NULL CHECK (length(name) BETWEEN 1 AND 120),
    created_at timestamptz    NOT NULL DEFAULT now(),
    UNIQUE (id, kind)  -- target of the composite FKs below
);
-- Reason: principal pickers filter by kind and prefix-match on name (GET /principals?kind&q).
CREATE INDEX principals_kind_name_idx ON principals (kind, lower(name) text_pattern_ops);

CREATE TABLE users (
    principal_id  uuid           PRIMARY KEY,
    kind          principal_kind NOT NULL DEFAULT 'user' CHECK (kind = 'user'),
    email         text           NOT NULL CHECK (position('@' IN email) > 1),
    password_hash text,          -- argon2id PHC string; NULL = cannot sign in (e.g. seeded guests)
    is_admin      boolean        NOT NULL DEFAULT false,
    is_external   boolean        NOT NULL DEFAULT false,
    organization  text,          -- guests' client firm
    disabled_at   timestamptz,
    FOREIGN KEY (principal_id, kind) REFERENCES principals (id, kind) ON DELETE CASCADE,
    CHECK (NOT (is_admin AND is_external))
);
-- Reason: login looks users up by case-insensitive email; also enforces uniqueness.
CREATE UNIQUE INDEX users_email_lower_key ON users (lower(email));

CREATE TABLE groups (
    principal_id uuid           PRIMARY KEY,
    kind         principal_kind NOT NULL DEFAULT 'group' CHECK (kind = 'group'),
    description  text,
    FOREIGN KEY (principal_id, kind) REFERENCES principals (id, kind) ON DELETE CASCADE
);

CREATE TABLE group_members (
    group_id uuid NOT NULL REFERENCES groups (principal_id) ON DELETE CASCADE,
    user_id  uuid NOT NULL REFERENCES users (principal_id) ON DELETE CASCADE,
    PRIMARY KEY (group_id, user_id)  -- also serves "members of a group"
);
-- Reason: resolve a user's groups (subject expansion, session group_names).
CREATE INDEX group_members_user_idx ON group_members (user_id);

CREATE TABLE agents (
    principal_id uuid           PRIMARY KEY,
    kind         principal_kind NOT NULL DEFAULT 'agent' CHECK (kind = 'agent'),
    owner_id     uuid           NOT NULL REFERENCES users (principal_id),
    token_hash   bytea          NOT NULL CHECK (length(token_hash) = 32),  -- sha256 of the full token
    token_prefix text           NOT NULL,                                  -- 'cfr_7Hq2', shown in lists
    created_by   uuid           REFERENCES users (principal_id) ON DELETE SET NULL,
    created_at   timestamptz    NOT NULL DEFAULT now(),
    FOREIGN KEY (principal_id, kind) REFERENCES principals (id, kind) ON DELETE CASCADE
);
-- Reason: bearer-token authentication looks the agent up by token hash on every agent API call.
CREATE UNIQUE INDEX agents_token_hash_key ON agents (token_hash);
-- Reason: non-admins list the agents they own (GET /agents).
CREATE INDEX agents_owner_idx ON agents (owner_id);

-- =========================================================================================
-- 4. Sources and items (index-in-place). Each source has exactly one root folder item
--    (parent_id NULL, key ''). Keys are relative to the source root; folder keys end in '/'.
--    Soft delete stamps the item AND its descendants with the same deleted_at, so live queries
--    only test deleted_at IS NULL (no ancestor walks).
-- =========================================================================================
CREATE TABLE sources (
    id         uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    name       text        NOT NULL,
    kind       source_kind NOT NULL,
    root       text        NOT NULL,  -- local directory path, or s3://bucket/prefix
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE items (
    id             uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    source_id      uuid        NOT NULL REFERENCES sources (id) ON DELETE CASCADE,
    parent_id      uuid        REFERENCES items (id),
    kind           item_kind   NOT NULL,
    name           text        NOT NULL CHECK (length(name) BETWEEN 1 AND 255 AND position('/' IN name) = 0),
    key            text        COLLATE "C" NOT NULL,  -- byte order: scan merge-joins sorted listings
    label          label_name,           -- own label; NULL = inherit from parent
    size_bytes     bigint      CHECK (size_bytes >= 0),
    mime           text,
    etag           text,                 -- backend etag (S3 ETag; local: mtime_ns-size)
    content_hash   bytea       CHECK (content_hash IS NULL OR length(content_hash) = 32),  -- sha256
    text_content   text        CHECK (text_content IS NULL OR octet_length(text_content) <= 262144),
    text_truncated boolean     NOT NULL DEFAULT false,
    search         tsvector    GENERATED ALWAYS AS (
                       setweight(to_tsvector('english', name), 'A') ||
                       setweight(to_tsvector('english', coalesce(text_content, '')), 'B')
                   ) STORED,
    modified_at    timestamptz NOT NULL DEFAULT now(),  -- storage last-modified
    indexed_at     timestamptz,                         -- last time text/hash were extracted
    created_by     uuid        REFERENCES principals (id) ON DELETE SET NULL,
    created_at     timestamptz NOT NULL DEFAULT now(),
    deleted_at     timestamptz,
    deleted_reason text        CHECK (deleted_reason IN ('trashed', 'removed_from_source')),
    CHECK ((kind = 'file') = (size_bytes IS NOT NULL)),
    CHECK (parent_id IS NOT NULL OR (kind = 'folder' AND key = '')),
    CHECK ((deleted_at IS NULL) = (deleted_reason IS NULL))
);
-- Reason: exactly one live root folder per source (tree entry point, GET /sources root_item_id).
CREATE UNIQUE INDEX items_source_root_key ON items (source_id) WHERE parent_id IS NULL AND deleted_at IS NULL;
-- Reason: scan merge-joins the sorted object listing with rows ORDER BY key (added/changed/removed); one live row per key.
CREATE UNIQUE INDEX items_source_key_key ON items (source_id, key) WHERE deleted_at IS NULL;
-- Reason: sibling names are unique case-insensitively (upload/rename/new folder conflict checks).
CREATE UNIQUE INDEX items_parent_name_key ON items (parent_id, lower(name)) WHERE deleted_at IS NULL;
-- Reason: children listing, folders first by name, keyset-paginated (GET /items/{id}/children default sort).
CREATE INDEX items_children_idx ON items (parent_id, kind, lower(name), id) WHERE deleted_at IS NULL;
-- Reason: reach engine aggregate "files per folder per own label" served as an index-only scan.
CREATE INDEX items_engine_files_idx ON items (parent_id, label) WHERE kind = 'file' AND deleted_at IS NULL;
-- Reason: full-text search over names and extracted text (global search, agent search).
CREATE INDEX items_search_idx ON items USING gin (search) WHERE deleted_at IS NULL;

-- Reach inputs changed: new/removed items, label changes, trash.
CREATE TRIGGER items_bump_policy
    AFTER INSERT OR DELETE OR UPDATE OF label, parent_id, deleted_at ON items
    FOR EACH STATEMENT EXECUTE FUNCTION bump_policy_version();

-- =========================================================================================
-- 5. Access: grants, label rules, share links, agent scopes
-- =========================================================================================
CREATE TABLE grants (
    id             uuid           PRIMARY KEY DEFAULT gen_random_uuid(),
    principal_id   uuid           NOT NULL,
    principal_kind principal_kind NOT NULL CHECK (principal_kind IN ('user', 'group')),  -- never agents
    item_id        uuid           NOT NULL REFERENCES items (id) ON DELETE CASCADE,
    role           grant_role     NOT NULL,
    created_by     uuid           REFERENCES principals (id) ON DELETE SET NULL,
    created_at     timestamptz    NOT NULL DEFAULT now(),
    updated_at     timestamptz    NOT NULL DEFAULT now(),
    FOREIGN KEY (principal_id, principal_kind) REFERENCES principals (id, kind) ON DELETE CASCADE,
    UNIQUE (principal_id, item_id)  -- one grant per pair (POST /grants upserts); also "grants of a principal"
);
-- Reason: access list and trace read the grants on an item and its ancestors.
CREATE INDEX grants_item_idx ON grants (item_id);

CREATE TRIGGER grants_bump_policy
    AFTER INSERT OR UPDATE OR DELETE ON grants
    FOR EACH STATEMENT EXECUTE FUNCTION bump_policy_version();
CREATE TRIGGER group_members_bump_policy
    AFTER INSERT OR UPDATE OR DELETE ON group_members
    FOR EACH STATEMENT EXECUTE FUNCTION bump_policy_version();

CREATE TABLE label_rules (
    label           label_name  PRIMARY KEY,
    external_access rule_effect NOT NULL,
    agent_access    rule_effect NOT NULL,
    share_links     rule_effect NOT NULL,
    updated_at      timestamptz NOT NULL DEFAULT now(),
    updated_by      uuid        REFERENCES principals (id) ON DELETE SET NULL
);
-- The label vocabulary is fixed, so its four rules ship with the schema (defaults; editable).
INSERT INTO label_rules (label, external_access, agent_access, share_links) VALUES
    ('public',       'allow', 'allow', 'allow'),
    ('internal',     'allow', 'allow', 'allow'),
    ('confidential', 'block', 'allow', 'block'),
    ('restricted',   'block', 'block', 'block');

CREATE TRIGGER label_rules_bump_policy
    AFTER UPDATE ON label_rules
    FOR EACH STATEMENT EXECUTE FUNCTION bump_policy_version();

CREATE TABLE share_links (
    id           uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    item_id      uuid        NOT NULL REFERENCES items (id) ON DELETE CASCADE,
    token_hash   bytea       NOT NULL CHECK (length(token_hash) = 32),  -- sha256; URL shown once
    token_prefix text        NOT NULL,
    access       link_access NOT NULL,
    expires_at   timestamptz,
    created_by   uuid        REFERENCES principals (id) ON DELETE SET NULL,
    created_at   timestamptz NOT NULL DEFAULT now(),
    revoked_at   timestamptz
    -- status (active | blocked | expired | revoked) is computed at read time from revoked_at,
    -- expires_at and the item's effective label rule; never stored, so it cannot drift.
);
-- Reason: resolving a link by token (reserved /s/{token}) must be a point lookup.
CREATE UNIQUE INDEX share_links_token_key ON share_links (token_hash);
-- Reason: Links tab lists an item's links; the engine loads unrevoked links for exposures.
CREATE INDEX share_links_item_idx ON share_links (item_id) WHERE revoked_at IS NULL;

CREATE TRIGGER share_links_bump_policy
    AFTER INSERT OR UPDATE OR DELETE ON share_links
    FOR EACH STATEMENT EXECUTE FUNCTION bump_policy_version();

CREATE TABLE agent_scopes (
    agent_id  uuid NOT NULL REFERENCES agents (principal_id) ON DELETE CASCADE,
    folder_id uuid NOT NULL REFERENCES items (id) ON DELETE CASCADE,
    PRIMARY KEY (agent_id, folder_id)  -- serves "scope of an agent"; no reverse lookup is needed
);

-- =========================================================================================
-- 6. Scans
-- =========================================================================================
CREATE TABLE scans (
    id           uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    source_id    uuid        NOT NULL REFERENCES sources (id) ON DELETE CASCADE,
    status       scan_status NOT NULL DEFAULT 'running',
    started_at   timestamptz NOT NULL DEFAULT now(),
    finished_at  timestamptz,
    added        integer     NOT NULL DEFAULT 0 CHECK (added >= 0),
    changed      integer     NOT NULL DEFAULT 0 CHECK (changed >= 0),
    removed      integer     NOT NULL DEFAULT 0 CHECK (removed >= 0),
    error        text,
    triggered_by uuid        REFERENCES principals (id) ON DELETE SET NULL,
    CHECK ((status = 'running') = (finished_at IS NULL))
);
-- Reason: at most one running scan per source (POST /sources/{id}/scan -> 409 scan_in_progress).
CREATE UNIQUE INDEX scans_one_running_key ON scans (source_id) WHERE status = 'running';
-- Reason: GET /sources shows the latest scan per source.
CREATE INDEX scans_source_started_idx ON scans (source_id, started_at DESC);

-- =========================================================================================
-- 7. Auth: sessions and login attempts
-- =========================================================================================
CREATE TABLE sessions (
    id           uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    token_hash   bytea       NOT NULL CHECK (length(token_hash) = 32),  -- sha256 of the cookie value
    user_id      uuid        NOT NULL REFERENCES users (principal_id) ON DELETE CASCADE,
    created_at   timestamptz NOT NULL DEFAULT now(),
    last_seen_at timestamptz NOT NULL DEFAULT now(),  -- touched at most once a minute
    expires_at   timestamptz NOT NULL,                -- absolute cap: created_at + 30 days
    ip           inet,
    user_agent   text
    -- valid while now() < expires_at AND now() < last_seen_at + interval '24 hours' (sliding idle)
);
-- Reason: every UI request resolves its cookie to a session by token hash.
CREATE UNIQUE INDEX sessions_token_key ON sessions (token_hash);
-- Reason: revoke all sessions of a user (disable, password change).
CREATE INDEX sessions_user_idx ON sessions (user_id);
-- Reason: hourly purge of expired sessions.
CREATE INDEX sessions_expires_idx ON sessions (expires_at);

CREATE TABLE login_attempts (
    id           bigint      GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    email_lower  text        NOT NULL,
    ip           inet,
    attempted_at timestamptz NOT NULL DEFAULT now(),
    succeeded    boolean     NOT NULL
);
-- Reason: rate limit counts recent failures per email (5 per 15 min).
CREATE INDEX login_attempts_email_idx ON login_attempts (email_lower, attempted_at DESC);
-- Reason: rate limit counts recent failures per client IP (20 per 15 min); also purge by age.
CREATE INDEX login_attempts_ip_idx ON login_attempts (ip, attempted_at DESC);

-- =========================================================================================
-- 8. Audit events and agent receipts (append-only; the API never updates or deletes them)
-- =========================================================================================
CREATE TABLE audit_events (
    id             uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    occurred_at    timestamptz NOT NULL DEFAULT now(),
    actor_id       uuid        REFERENCES principals (id) ON DELETE SET NULL,  -- NULL = system
    actor_display  text,                                                       -- snapshot of actor name
    action         text        NOT NULL CHECK (action IN (
                       'auth.login', 'auth.login_failed', 'auth.logout',
                       'item.upload', 'item.create_folder', 'item.rename', 'item.trash', 'item.download',
                       'grant.create', 'grant.update', 'grant.delete',
                       'label.set', 'label.clear', 'label_rule.update',
                       'link.create', 'link.revoke', 'access.blocked',
                       'agent.create', 'agent.query', 'source.scan')),
    target_kind    text        NOT NULL CHECK (target_kind IN
                       ('item', 'principal', 'label', 'link', 'agent', 'source', 'session')),
    target_id      uuid,
    target_display text        NOT NULL,          -- snapshot: path, name or label at event time
    summary        text        NOT NULL,          -- "Granted Viewer on /Finance to Contractors"
    detail         jsonb       NOT NULL DEFAULT '{}'::jsonb,
    request_id     text
);
-- Reason: default audit listing, newest first, keyset cursor (occurred_at, id).
CREATE INDEX audit_events_time_idx ON audit_events (occurred_at DESC, id DESC);
-- Reason: action filter (multiselect) with the same keyset order.
CREATE INDEX audit_events_action_idx ON audit_events (action, occurred_at DESC, id DESC);
-- Reason: actor filter with the same keyset order.
CREATE INDEX audit_events_actor_idx ON audit_events (actor_id, occurred_at DESC, id DESC) WHERE actor_id IS NOT NULL;

CREATE TABLE receipts (
    id                          uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    agent_id                    uuid        NOT NULL REFERENCES agents (principal_id),  -- evidence: no cascade
    query                       text        NOT NULL CHECK (length(query) BETWEEN 1 AND 500),
    via                         receipt_via NOT NULL,
    invoked_by                  uuid        REFERENCES users (principal_id) ON DELETE SET NULL,  -- console only
    returned                    jsonb       NOT NULL DEFAULT '[]'::jsonb,  -- [{id, path, kind, label}] snapshot
    returned_count              integer     GENERATED ALWAYS AS (jsonb_array_length(returned)) STORED,
    withheld_label_blocks_agents integer    NOT NULL DEFAULT 0 CHECK (withheld_label_blocks_agents >= 0),
    withheld_outside_agent_scope integer    NOT NULL DEFAULT 0 CHECK (withheld_outside_agent_scope >= 0),
    withheld_owner_lacks_access  integer    NOT NULL DEFAULT 0 CHECK (withheld_owner_lacks_access >= 0),
    policy_version              bigint      NOT NULL,
    created_at                  timestamptz NOT NULL DEFAULT now(),
    CHECK (jsonb_typeof(returned) = 'array'),
    CHECK (via = 'console' OR invoked_by IS NULL)  -- api receipts have no invoking user
);
-- Reason: receipts of one agent newest first (Receipts tab filter) and the 7-day query count per agent.
CREATE INDEX receipts_agent_time_idx ON receipts (agent_id, created_at DESC, id DESC);
-- Reason: all receipts newest first, keyset cursor (admin Receipts tab).
CREATE INDEX receipts_time_idx ON receipts (created_at DESC, id DESC);
