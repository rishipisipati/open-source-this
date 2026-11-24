-- Church of Zero Memory: domain schema (ARCH, frozen). BACKEND copies this as
-- api/migrations/0002_personas_voices.sql (0001_auth.sql = users + sessions, from the template).
-- Every index states the query it serves.
--
-- There is NO table for calls, messages, turns, transcripts, captions, audio, receipts or tickets,
-- and there never will be: those live only in the call actor's RAM (see ADR.md "State ownership").
--
-- TABLE ALLOWLIST (exact set of tables/views in every non-system schema; asserted by
-- api/tests/privacy.rs and shown live by GET /api/vow):
--   _sqlx_migrations, personas, sessions, users, voices
-- COLUMN ALLOWLIST (asserted too, so nobody can add `personas.last_transcript`):
--   _sqlx_migrations: version, description, installed_on, success, checksum, execution_time
--   users:    id, email, name, password_hash, created_at
--   sessions: token_hash, user_id, created_at, last_seen_at, expires_at, user_agent
--   voices:   id, owner_id, kind, name, exaggeration, cfg_weight, conditioning, conditioning_sha256,
--             conditioned_by, clip_duration_ms, is_fallback, created_at, updated_at
--   personas: id, owner_id, name, tagline, greeting, system_prompt, model, temperature,
--             expressiveness, voice_id, created_at, updated_at
-- Query used by both: SELECT table_schema, table_name FROM information_schema.tables
--   WHERE table_schema NOT IN ('pg_catalog', 'information_schema') (temp schemas included);
--   columns from information_schema.columns with the same filter.

-- Voices: built-in presets (owner_id NULL, shared, read-only, no blob) and cloned voices (owned,
-- with a conditioning blob). The uploaded clip itself is never stored anywhere.
CREATE TABLE voices (
    id                  bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    owner_id            bigint REFERENCES users (id) ON DELETE CASCADE,   -- NULL = built-in preset
    kind                text        NOT NULL CHECK (kind IN ('builtin', 'cloned')),
    name                text        NOT NULL CHECK (name = btrim(name) AND length(name) BETWEEN 1 AND 60),
    exaggeration        double precision NOT NULL DEFAULT 0.5 CHECK (exaggeration BETWEEN 0.25 AND 2.0),
    cfg_weight          double precision NOT NULL DEFAULT 0.5 CHECK (cfg_weight BETWEEN 0.0 AND 1.0),
    -- Chatterbox conditionals (local) or a derived fingerprint (sim). Cap 2 MiB: real Chatterbox
    -- conditionals serialize to a few hundred KB; the cap bounds 20 clones/user to <= 40 MiB.
    conditioning        bytea       CHECK (octet_length(conditioning) BETWEEN 1 AND 2097152),
    conditioning_sha256 bytea       CHECK (octet_length(conditioning_sha256) = 32), -- voice-engine RAM cache key
    conditioned_by      text        CHECK (conditioned_by IN ('chatterbox', 'sim')),
    clip_duration_ms    integer     CHECK (clip_duration_ms BETWEEN 5000 AND 60000),
    is_fallback         boolean     NOT NULL DEFAULT false,
    created_at          timestamptz NOT NULL DEFAULT now(),
    updated_at          timestamptz NOT NULL DEFAULT now(),
    CHECK ((kind = 'builtin') = (owner_id IS NULL)),
    -- builtin <=> no blob, no hash, no engine, no clip duration; cloned <=> all four present.
    CHECK ((kind = 'builtin') = (conditioning IS NULL)),
    CHECK ((conditioning IS NULL) = (conditioning_sha256 IS NULL)
       AND (conditioning IS NULL) = (conditioned_by IS NULL)
       AND (conditioning IS NULL) = (clip_duration_ms IS NULL)),
    CHECK (NOT is_fallback OR kind = 'builtin')
);
-- Floats compress badly; EXTERNAL = out-of-line, uncompressed TOAST, so list queries (which never
-- select the blob) do not touch it and octet_length() reads the TOAST pointer only.
ALTER TABLE voices ALTER COLUMN conditioning SET STORAGE EXTERNAL;
-- GET /api/voices lists the user's clones by name; also enforces unique clone names per user (409).
CREATE UNIQUE INDEX voices_owner_name_uq ON voices (owner_id, lower(name)) WHERE owner_id IS NOT NULL;
-- Preset names are unique; makes the preset seed below idempotent and the preset list ordered.
CREATE UNIQUE INDEX voices_builtin_name_uq ON voices (lower(name)) WHERE owner_id IS NULL;
-- Exactly one fallback preset; DELETE /api/voices/{id} looks it up to reassign personas.
CREATE UNIQUE INDEX voices_one_fallback_uq ON voices ((true)) WHERE is_fallback;

-- Built-in presets are product, not demo data: Chatterbox's default voice with different settings.
INSERT INTO voices (kind, name, exaggeration, cfg_weight, is_fallback) VALUES
    ('builtin', 'Hushed',  0.30, 0.60, false),
    ('builtin', 'Warm',    0.50, 0.50, true),
    ('builtin', 'Bright',  0.70, 0.40, false),
    ('builtin', 'Fervent', 1.20, 0.30, false);

-- Personas ("vessels"): configuration only. Nothing said in a call is ever written here.
CREATE TABLE personas (
    id             bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    owner_id       bigint      NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name           text        NOT NULL CHECK (name = btrim(name) AND length(name) BETWEEN 1 AND 60),
    tagline        text        NOT NULL DEFAULT '' CHECK (length(tagline) <= 120),
    greeting       text        NOT NULL DEFAULT '' CHECK (length(greeting) <= 300),
    system_prompt  text        NOT NULL CHECK (length(system_prompt) BETWEEN 1 AND 8000),
    model          text        NOT NULL CHECK (length(model) BETWEEN 1 AND 200),
    temperature    double precision NOT NULL DEFAULT 0.8 CHECK (temperature BETWEEN 0.0 AND 2.0),
    expressiveness double precision NOT NULL DEFAULT 0.5 CHECK (expressiveness BETWEEN 0.0 AND 1.0),
    -- RESTRICT is a safety net: the store reassigns to the fallback preset before deleting a voice.
    -- "Voice is a preset or owned by the same user" is enforced in the store's INSERT/UPDATE.
    voice_id       bigint      NOT NULL REFERENCES voices (id) ON DELETE RESTRICT,
    created_at     timestamptz NOT NULL DEFAULT now(),
    updated_at     timestamptz NOT NULL DEFAULT now()
);
-- GET /api/personas lists the user's personas ordered by name; also enforces unique names per user (409).
CREATE UNIQUE INDEX personas_owner_name_uq ON personas (owner_id, lower(name));
-- Voice delete reassigns "personas WHERE voice_id = $1", persona_count per voice, and the FK check.
CREATE INDEX personas_voice_id_idx ON personas (voice_id);
