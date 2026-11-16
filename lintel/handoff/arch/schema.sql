-- Lintel schema, migration 0001_init.sql (sqlx migrate). PostgreSQL 16.
-- Numeric representation (explicit):
--   * Every entity id is `uuid` holding a UUID v7, generated in Rust (`uuid` crate, v7 feature) — time-ordered,
--     so B-tree inserts stay append-mostly and (created_at, id) cursors are cheap. No serial/bigint ids.
--   * Policy version numbers are `integer` (1, 2, 3 … per policy), never reused.
--   * Every timestamp is `timestamptz` (stored UTC, API emits RFC 3339 `Z`).
--   * Counters are `integer`; nothing here approaches 2^31.
--   * Secrets are never stored: passwords = argon2id PHC string; session tokens, auth codes and client secrets
--     (all >= 256-bit random) = SHA-256 digest `bytea` (32 bytes).

BEGIN;

-- ---------------------------------------------------------------- directory
CREATE TABLE users (
    id                  uuid PRIMARY KEY,
    email               text NOT NULL CHECK (email = lower(email) AND length(email) <= 254),
    display_name        text NOT NULL CHECK (length(display_name) BETWEEN 1 AND 120),
    department          text NOT NULL DEFAULT '' CHECK (length(department) <= 80),
    country             char(2) NOT NULL CHECK (country ~ '^[A-Z]{2}$'),
    status              text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'suspended')),
    is_admin            boolean NOT NULL DEFAULT false,
    password_hash       text,                                  -- argon2id PHC string; NULL = cannot sign in yet
    totp_enrolled_at    timestamptz,                           -- factor flags (demo: no real ceremony)
    webauthn_enrolled_at timestamptz,
    last_signin_at      timestamptz,                           -- denormalised for the People table; set by /oidc/authorize + console login
    created_at          timestamptz NOT NULL DEFAULT now(),
    updated_at          timestamptz NOT NULL DEFAULT now()
);
-- Unique email; app lower-cases before insert (CHECK enforces), so plain unique is enough.
CREATE UNIQUE INDEX users_email_key ON users (email);
-- People table default sort + keyset cursor (lower(display_name), id).
CREATE INDEX users_name_idx ON users (lower(display_name), id);
-- No trigram index: q search is ILIKE over <= 5k rows (10x) — a seq scan is < 2 ms.

CREATE TABLE groups (
    id          uuid PRIMARY KEY,
    name        text NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    description text NOT NULL DEFAULT '' CHECK (length(description) <= 500),
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now()
);
-- Case-insensitive unique group names (409 name-taken).
CREATE UNIQUE INDEX groups_name_key ON groups (lower(name));

CREATE TABLE memberships (
    group_id   uuid NOT NULL REFERENCES groups (id) ON DELETE CASCADE,
    user_id    uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    added_at   timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (group_id, user_id)                            -- members of a group (Members tab, impact rows)
);
-- Groups of a user (drawer, engine user snapshot, People group filter).
CREATE INDEX memberships_user_idx ON memberships (user_id);

-- ---------------------------------------------------------------- network zones
CREATE TABLE network_zones (
    id          uuid PRIMARY KEY,
    name        text NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    cidrs       cidr[] NOT NULL DEFAULT '{}',
    is_default  boolean NOT NULL DEFAULT false,               -- zone used when no CIDR matches ("Anywhere")
    created_at  timestamptz NOT NULL DEFAULT now()
);
-- Unique zone names (seed/config upserts by name).
CREATE UNIQUE INDEX network_zones_name_key ON network_zones (lower(name));
-- At most one default zone.
CREATE UNIQUE INDEX network_zones_one_default ON network_zones (is_default) WHERE is_default;
-- No GiST index on cidrs: zones are loaded into memory (a handful of rows) and matched longest-prefix in Rust.

-- ---------------------------------------------------------------- policies
CREATE TABLE policies (
    id                 uuid PRIMARY KEY,
    name               text NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    published_version  integer NOT NULL DEFAULT 1 CHECK (published_version >= 1),  -- every policy always has a published version
    created_at         timestamptz NOT NULL DEFAULT now(),
    updated_at         timestamptz NOT NULL DEFAULT now()
);
-- Unique policy names.
CREATE UNIQUE INDEX policies_name_key ON policies (lower(name));

-- Immutable published versions. rules = JSON array of Rule (openapi #/components/schemas/Rule),
-- default_action = Action. Validated by the Rust policy module before insert.
CREATE TABLE policy_versions (
    policy_id       uuid NOT NULL REFERENCES policies (id) ON DELETE RESTRICT,
    version         integer NOT NULL CHECK (version >= 1),
    rules           jsonb NOT NULL CHECK (jsonb_typeof(rules) = 'array'),
    default_action  jsonb NOT NULL CHECK (jsonb_typeof(default_action) = 'object'),
    summary         text NOT NULL DEFAULT '',                  -- joined change summaries for the History drawer
    change_count    integer NOT NULL DEFAULT 0,
    source_version  integer,                                   -- set when this version re-publishes an older one (revert)
    published_by    uuid REFERENCES users (id) ON DELETE SET NULL,
    published_at    timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (policy_id, version)                           -- fetch one version; history list in version DESC order
);
ALTER TABLE policies
    ADD CONSTRAINT policies_published_fk FOREIGN KEY (id, published_version)
    REFERENCES policy_versions (policy_id, version) DEFERRABLE INITIALLY DEFERRED;  -- policy + v1 inserted in one tx

CREATE FUNCTION forbid_mutation() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION '% is append-only', TG_TABLE_NAME;
END $$;
CREATE TRIGGER policy_versions_immutable BEFORE UPDATE OR DELETE ON policy_versions
    FOR EACH ROW EXECUTE FUNCTION forbid_mutation();

-- One working draft per policy (shared by all admins). No row = draft equals published.
CREATE TABLE policy_drafts (
    policy_id         uuid PRIMARY KEY REFERENCES policies (id) ON DELETE CASCADE,
    based_on_version  integer NOT NULL,
    revision          integer NOT NULL DEFAULT 1 CHECK (revision >= 1),  -- optimistic concurrency for PUT draft
    rules             jsonb NOT NULL CHECK (jsonb_typeof(rules) = 'array'),
    default_action    jsonb NOT NULL CHECK (jsonb_typeof(default_action) = 'object'),
    updated_by        uuid REFERENCES users (id) ON DELETE SET NULL,
    updated_at        timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (policy_id, based_on_version) REFERENCES policy_versions (policy_id, version)
);

-- ---------------------------------------------------------------- apps
CREATE TABLE apps (
    id                  uuid PRIMARY KEY,
    display_name        text NOT NULL CHECK (length(display_name) BETWEEN 1 AND 80),
    client_id           text NOT NULL,                         -- "lnt_" + 10 base62 chars, public
    client_secret_hash  bytea NOT NULL CHECK (length(client_secret_hash) = 32),  -- SHA-256 of the 256-bit secret
    redirect_uris       text[] NOT NULL CHECK (cardinality(redirect_uris) BETWEEN 1 AND 10),
    policy_id           uuid NOT NULL REFERENCES policies (id) ON DELETE RESTRICT,  -- app -> policy (exactly one)
    created_at          timestamptz NOT NULL DEFAULT now(),
    updated_at          timestamptz NOT NULL DEFAULT now()
);
-- /oidc/authorize and /oidc/token look the client up by client_id.
CREATE UNIQUE INDEX apps_client_id_key ON apps (client_id);
-- Unique app names (409 name-taken).
CREATE UNIQUE INDEX apps_name_key ON apps (lower(display_name));
-- "Applies to N apps" + impact columns: apps guarded by a policy.
CREATE INDEX apps_policy_idx ON apps (policy_id);

CREATE TABLE app_groups (
    app_id    uuid NOT NULL REFERENCES apps (id) ON DELETE CASCADE,
    group_id  uuid NOT NULL REFERENCES groups (id) ON DELETE CASCADE,
    added_at  timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (app_id, group_id)                             -- groups assigned to an app (app edit, authorize assignment check)
);
-- Apps assigned to a group (Group Apps tab, user access).
CREATE INDEX app_groups_group_idx ON app_groups (group_id);

-- ---------------------------------------------------------------- sessions (console + hosted sign-in)
CREATE TABLE sessions (
    id                uuid PRIMARY KEY,
    token_hash        bytea NOT NULL CHECK (length(token_hash) = 32),   -- SHA-256 of the cookie value
    user_id           uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_at        timestamptz NOT NULL DEFAULT now(),
    last_seen_at      timestamptz NOT NULL DEFAULT now(),
    expires_at        timestamptz NOT NULL,                    -- sliding: now() + 12h idle, bumped at most every 5 min
    absolute_expires_at timestamptz NOT NULL,                  -- hard cap: created_at + 7 days
    mfa_verified_at   timestamptz,                             -- last simulated MFA approval (frequency checks)
    mfa_factor        text CHECK (mfa_factor IN ('totp', 'webauthn')),
    ip                inet,
    user_agent        text
);
-- Every authenticated request resolves the cookie by hash.
CREATE UNIQUE INDEX sessions_token_key ON sessions (token_hash);
-- Suspend / password change deletes all of a user's sessions.
CREATE INDEX sessions_user_idx ON sessions (user_id);
-- Hourly cleanup job deletes expired rows.
CREATE INDEX sessions_expires_idx ON sessions (expires_at);

-- ---------------------------------------------------------------- OIDC
-- One row per /authorize request that got past client validation: pending MFA interaction, then issued code.
CREATE TABLE oidc_authorizations (
    id                     uuid PRIMARY KEY,                   -- also the MFA `interaction` id
    app_id                 uuid NOT NULL REFERENCES apps (id) ON DELETE CASCADE,
    user_id                uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    session_id             uuid REFERENCES sessions (id) ON DELETE SET NULL,
    status                 text NOT NULL CHECK (status IN ('pending_mfa', 'code_issued', 'redeemed', 'denied')),
    redirect_uri           text NOT NULL,
    scope                  text NOT NULL,
    state                  text,
    nonce                  text,
    code_challenge         text NOT NULL CHECK (length(code_challenge) BETWEEN 43 AND 128),  -- PKCE S256 only
    required_factor        text CHECK (required_factor IN ('any', 'totp', 'webauthn')),
    code_hash              bytea CHECK (length(code_hash) = 32),                 -- SHA-256 of the code; set at code_issued
    created_at             timestamptz NOT NULL DEFAULT now(),
    expires_at             timestamptz NOT NULL,               -- pending_mfa: +5 min; code_issued: +60 s
    redeemed_at            timestamptz
);
-- /oidc/token looks the code up by hash (single use enforced by status update ... WHERE status = 'code_issued').
CREATE UNIQUE INDEX oidc_authorizations_code_key ON oidc_authorizations (code_hash) WHERE code_hash IS NOT NULL;
-- Cleanup job deletes expired rows.
CREATE INDEX oidc_authorizations_expires_idx ON oidc_authorizations (expires_at);

-- Ed25519 signing keys. One active key, generated at first boot. Private key sealed with
-- XChaCha20-Poly1305 using a key derived (HKDF-SHA256) from env LINTEL_SECRET_KEY.
CREATE TABLE signing_keys (
    kid                    text PRIMARY KEY,                   -- e.g. "2026-11-02-a1b2"
    alg                    text NOT NULL DEFAULT 'EdDSA' CHECK (alg = 'EdDSA'),
    public_key             bytea NOT NULL CHECK (length(public_key) = 32),
    private_key_sealed     bytea NOT NULL,                     -- nonce || ciphertext || tag
    status                 text NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'retired')),
    created_at             timestamptz NOT NULL DEFAULT now(),
    retired_at             timestamptz
);
-- Exactly one active key (first-boot insert uses ON CONFLICT DO NOTHING, so concurrent boots are safe).
CREATE UNIQUE INDEX signing_keys_one_active ON signing_keys (status) WHERE status = 'active';

-- ---------------------------------------------------------------- audit (append-only)
CREATE TABLE audit_events (
    id                 uuid PRIMARY KEY,
    occurred_at        timestamptz NOT NULL DEFAULT now(),
    type               text NOT NULL CHECK (type IN ('signin', 'admin')),
    action             text NOT NULL,                          -- 'signin' or e.g. 'policy.published', 'user.suspended'
    actor_id           uuid REFERENCES users (id) ON DELETE SET NULL,   -- admin who acted (admin events)
    user_id            uuid REFERENCES users (id) ON DELETE SET NULL,   -- sign-in subject / target user
    app_id             uuid REFERENCES apps (id) ON DELETE SET NULL,
    policy_id          uuid REFERENCES policies (id) ON DELETE SET NULL,
    policy_version     integer,
    outcome            text CHECK (outcome IN ('allow', 'mfa', 'deny')),
    reason             text CHECK (reason IN ('rule', 'default_rule', 'user_suspended', 'not_assigned', 'factor_not_enrolled')),
    matched_rule_id    uuid,                                   -- rule ids live inside policy_versions.rules JSON
    matched_rule_name  text,                                   -- snapshot: rule names change between versions
    context            jsonb,                                  -- {ip, zone_id, zone_name, country, platform, risk, user_agent}
    trace              jsonb,                                  -- Trace (openapi), 1-4 KB
    details            jsonb NOT NULL DEFAULT '{}',            -- admin action specifics
    CHECK (type <> 'signin' OR (user_id IS NOT NULL AND outcome IS NOT NULL AND trace IS NOT NULL))
);
-- Overview 24h chart (range scan) and the unfiltered newest-first list / cursor.
CREATE INDEX audit_events_time_idx ON audit_events (occurred_at DESC, id DESC);
-- Drawer Activity tab: one person's sign-ins newest first.
CREATE INDEX audit_events_user_time_idx ON audit_events (user_id, occurred_at DESC, id DESC);
-- Overview "Recent denials": small partial index, denials are a minority of rows.
CREATE INDEX audit_events_denials_idx ON audit_events (occurred_at DESC, id DESC) WHERE type = 'signin' AND outcome = 'deny';
CREATE TRIGGER audit_events_immutable BEFORE UPDATE OR DELETE ON audit_events
    FOR EACH ROW EXECUTE FUNCTION forbid_mutation();
-- Note: the trigger also blocks ON DELETE SET NULL from users/apps; v1 has no user/app delete (suspend instead).
-- Retention (deleting old audit rows) is out of scope for v1; at 100k-1M rows these indexes stay well under 100 MB.

COMMIT;
