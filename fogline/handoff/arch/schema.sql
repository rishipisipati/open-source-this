-- Fogline schema, Postgres 16. Migration 0001 (copy to crates/api/migrations/0001_init.sql for sqlx).
-- Single local user: data tables carry no user_id (multi-tenancy is out of scope).
-- Sizing target ("10x"): 1,000 matches, about 2.5M ticks, on a laptop.
-- Rule of thumb: ticks are written once per game second and read by primary key only.
-- List, Trends and benchmarks never touch ticks; they read per-match aggregates stored at match end.

BEGIN;

-- ---------------------------------------------------------------- auth
CREATE TABLE users (
    id            bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    email         text        NOT NULL,
    password_hash text        NOT NULL,          -- argon2id PHC string ($argon2id$v=19$m=19456,t=2,p=1$...)
    created_at    timestamptz NOT NULL DEFAULT now()
);
-- Login looks up by lower(email); also enforces case-insensitive uniqueness.
CREATE UNIQUE INDEX users_email_lower_uq ON users (lower(email));

CREATE TABLE sessions (
    id_hash      bytea       PRIMARY KEY,         -- sha256(cookie token); the token itself is never stored
    user_id      bigint      NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at   timestamptz NOT NULL DEFAULT now(),
    last_seen_at timestamptz NOT NULL DEFAULT now(),
    expires_at   timestamptz NOT NULL,            -- sliding 30 days, bumped at most once per hour
    CHECK (octet_length(id_hash) = 32)
);
-- Expired-session sweep on login/startup (DELETE ... WHERE expires_at < now()).
-- No index on user_id: one user, a handful of sessions; the cascade scan is trivial.
CREATE INDEX sessions_expires_idx ON sessions (expires_at);

-- ---------------------------------------------------------------- settings (one row)
CREATE TABLE app_settings (
    id                   smallint    PRIMARY KEY DEFAULT 1 CHECK (id = 1),
    -- GSI token = base64url(HMAC-SHA256(server_secret, nonce)), 32 chars. Only the nonce and
    -- sha256(token) live here; a DB dump alone can't produce a working token.
    gsi_token_nonce      bytea       NOT NULL CHECK (octet_length(gsi_token_nonce) = 16),
    gsi_token_hash       bytea       NOT NULL CHECK (octet_length(gsi_token_hash) = 32),
    gsi_token_rotated_at timestamptz NOT NULL DEFAULT now(),
    -- Moment thresholds; validated by the API, missing keys fall back to engine defaults.
    thresholds           jsonb       NOT NULL DEFAULT '{}'::jsonb,
    updated_at           timestamptz NOT NULL DEFAULT now()
);
-- No secondary index: one row.

-- ---------------------------------------------------------------- matches
CREATE TYPE match_status AS ENUM ('live', 'complete', 'incomplete');
CREATE TYPE match_result AS ENUM ('win', 'loss', 'unknown');
CREATE TYPE team_side    AS ENUM ('radiant', 'dire');

CREATE TABLE matches (
    id               bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- map.matchid from GSI (text: u64 can exceed JS/i53). 'local-<uuid>' when the client sends 0/none,
    -- 'sim-<seed>' for simulator runs.
    dota_match_id    text         NOT NULL,
    status           match_status NOT NULL DEFAULT 'live',
    ended_reason     text         CHECK (ended_reason IN ('post_game', 'timeout', 'superseded')),
    simulated        boolean      NOT NULL DEFAULT false,
    sim_seed         bigint,
    hero_id          smallint     NOT NULL,       -- dotaconstants hero id
    hero_name        text         NOT NULL,       -- npc_dota_hero_*; display name comes from the embedded table
    team             team_side,
    steam_id         text,
    started_at       timestamptz  NOT NULL,       -- wall clock of the first in-game packet (injected for seed data)
    last_packet_at   timestamptz  NOT NULL,       -- drives timeout finalization
    ended_at         timestamptz,
    result           match_result NOT NULL DEFAULT 'unknown',
    duration_s       integer      NOT NULL DEFAULT 0,  -- last recorded clock_time (>= 0)

    -- Aggregates written once at finalization (NULL while live). Numbers are integers.
    kills            smallint, deaths smallint, assists smallint,
    last_hits        smallint, denies smallint,
    lh10             smallint,                    -- last_hits at clock 600 (NULL if the game ended earlier)
    dn10             smallint,
    gpm              smallint, xpm smallint,      -- final values reported by GSI
    net_worth_end    integer,
    nw_at_20         integer,                     -- net worth at clock 1200 (NULL if shorter)
    gold_lost_deaths integer,                     -- sum of per-death unreliable-gold drops
    buybacks         smallint,
    deaths_laning    smallint,                    -- deaths at t < 600
    deaths_mid       smallint,                    -- 600 <= t < 1500
    deaths_late      smallint,                    -- t >= 1500
    moments_count    smallint     NOT NULL DEFAULT 0,
    thresholds_used  jsonb,                       -- thresholds in force when moments were computed
    created_at       timestamptz  NOT NULL DEFAULT now(),
    CHECK (status = 'live' OR ended_at IS NOT NULL)
);
-- Idempotent start: duplicate/replayed packets upsert into the same row (ON CONFLICT DO NOTHING).
CREATE UNIQUE INDEX matches_dota_match_id_uq ON matches (dota_match_id);
-- Invariant "at most one live match"; also how ingest finds the live match after a restart.
CREATE UNIQUE INDEX matches_one_live_uq ON matches ((true)) WHERE status = 'live';
-- Matches list default order (newest first) with LIMIT/OFFSET.
CREATE INDEX matches_started_at_idx ON matches (started_at DESC);
-- Hero filter, Trends "last N on hero", benchmarks per hero. Partial: only finished games count.
CREATE INDEX matches_hero_started_idx ON matches (hero_id, started_at DESC) WHERE status = 'complete';
-- Timeout sweeper (every 30 s): finds a live match whose last packet is older than the timeout.
-- Covered by matches_one_live_uq (at most one row), so no extra index.

-- Per-minute curves for benchmark bands, written at finalization. Separate table keeps
-- matches rows narrow for list scans. Index i (1-based) holds the value at minute i-1.
CREATE TABLE match_curves (
    match_id      bigint     PRIMARY KEY REFERENCES matches(id) ON DELETE CASCADE,
    nw_per_min    integer[]  NOT NULL,            -- net worth at 0:00, 1:00, 2:00, ...
    lh_per_min    smallint[] NOT NULL             -- cumulative last hits at each minute
);
-- Lookup is always by match_id (joined from matches filtered by hero); PK suffices.

-- ---------------------------------------------------------------- ticks (the big table)
-- One row per match-second (game clock). Normalized numeric columns only; inventory and
-- abilities are change logs below. Columns ordered 8/4/2/1-byte to avoid alignment padding.
-- Measured on PG16: 126 bytes/row heap + 37 bytes/row PK, so 2.5M rows is about 315 MB + 90 MB.
CREATE TABLE ticks (
    match_id              bigint   NOT NULL REFERENCES matches(id) ON DELETE CASCADE,
    t                     integer  NOT NULL,      -- map.clock_time, negative before the horn
    game_time             integer  NOT NULL,      -- map.game_time
    gold                  integer  NOT NULL,
    gold_reliable         integer  NOT NULL,
    gold_unreliable       integer  NOT NULL,
    gold_from_hero_kills  integer  NOT NULL,
    gold_from_creep_kills integer  NOT NULL,
    gold_from_income      integer  NOT NULL,
    gold_from_shared      integer  NOT NULL,
    net_worth             integer  NOT NULL,      -- engine: gold + item costs (embedded table), at ingest
    buyback_cost          integer  NOT NULL,
    health                integer  NOT NULL,
    max_health            integer  NOT NULL,
    mana                  integer  NOT NULL,
    max_mana              integer  NOT NULL,
    kills                 smallint NOT NULL,
    deaths                smallint NOT NULL,
    assists               smallint NOT NULL,
    last_hits             smallint NOT NULL,
    denies                smallint NOT NULL,
    kill_streak           smallint NOT NULL,
    gpm                   smallint NOT NULL,
    xpm                   smallint NOT NULL,
    level                 smallint NOT NULL,
    respawn_seconds       smallint NOT NULL,
    buyback_cooldown      smallint NOT NULL,
    radiant_score         smallint NOT NULL,
    dire_score            smallint NOT NULL,
    alive                 boolean  NOT NULL,
    daytime               boolean  NOT NULL,
    PRIMARY KEY (match_id, t)
);
-- PK serves: dedupe/upsert per second (ON CONFLICT (match_id, t) DO UPDATE, last packet in the
-- second wins), snapshot (WHERE match_id=$1 AND t<=$2 ORDER BY t DESC LIMIT 1), series range
-- scan, cascade delete. No other index on purpose: every extra index costs about 90 MB at 10x.

-- Inventory change log: a row only when any slot changes (about 100-200 per match).
-- Arrays hold item_* names; NULL means empty. Names stay text so items from a newer patch survive.
CREATE TABLE inventory_states (
    match_id  bigint  NOT NULL REFERENCES matches(id) ON DELETE CASCADE,
    t         integer NOT NULL,
    slots     text[]  NOT NULL CHECK (cardinality(slots) = 9),   -- slot0..5 main, slot6..8 backpack
    stash     text[]  NOT NULL CHECK (cardinality(stash) = 6),
    teleport  text,                                             -- teleport0
    neutral   text,                                             -- neutral0
    PRIMARY KEY (match_id, t)
);
-- PK: snapshot takes the latest row with t <= $2 (backward index scan, LIMIT 1).

-- Ability levels change log ("store, don't analyze"): a row when any level changes.
CREATE TABLE ability_states (
    match_id  bigint  NOT NULL REFERENCES matches(id) ON DELETE CASCADE,
    t         integer NOT NULL,
    abilities jsonb   NOT NULL,                   -- GSI abilities section as received
    PRIMARY KEY (match_id, t)
);
-- PK only; nothing queries this yet.

-- Raw GSI payloads for re-normalization if the parser had a bug. One payload per game second
-- (the one that became the tick), lz4-compressed, kept only for the newest
-- FOGLINE_RAW_KEEP_MATCHES (default 5) matches; pruned at each finalization.
CREATE TABLE gsi_raw (
    match_id    bigint      NOT NULL REFERENCES matches(id) ON DELETE CASCADE,
    t           integer     NOT NULL,
    received_at timestamptz NOT NULL,
    payload     jsonb       NOT NULL,
    PRIMARY KEY (match_id, t)
);
ALTER TABLE gsi_raw ALTER COLUMN payload SET COMPRESSION lz4;
-- PK: replay in order per match; prune is DELETE WHERE match_id = ANY($1).

-- ---------------------------------------------------------------- derived per-match rows (written at finalization)
CREATE TABLE match_deaths (
    match_id   bigint  NOT NULL REFERENCES matches(id) ON DELETE CASCADE,
    t          integer NOT NULL,                  -- first tick with alive = false
    gold_lost  integer NOT NULL CHECK (gold_lost >= 0),
    respawn_t  integer,                           -- first tick alive again (NULL if the game ended)
    buyback_t  integer,                           -- tick where buyback_cooldown went 0 -> >0 while dead
    PRIMARY KEY (match_id, t)
);
-- PK: series reads all deaths of one match in time order.

CREATE TABLE match_items (
    match_id  bigint   NOT NULL REFERENCES matches(id) ON DELETE CASCADE,
    hero_id   smallint NOT NULL,                  -- denormalized from matches for the benchmark index
    item      text     NOT NULL,                  -- item_*
    t         integer  NOT NULL,                  -- first appearance anywhere in inventory/stash/TP/neutral
    cost      integer  NOT NULL,                  -- from the embedded cost table at finalization (0 if unknown)
    PRIMARY KEY (match_id, item)
);
-- PK: idempotent insert of first purchases; series reads one match's items.
-- Item-timing medians per hero (moments rule + Trends): WHERE hero_id=$1 AND item=$2, t from the index.
CREATE INDEX match_items_hero_item_idx ON match_items (hero_id, item) INCLUDE (t, match_id);

CREATE TABLE moments (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    match_id   bigint  NOT NULL REFERENCES matches(id) ON DELETE CASCADE,
    kind       text    NOT NULL CHECK (kind IN ('unspent_gold', 'farm_stall', 'death_no_buyback',
                                                'no_tp', 'death_streak', 'item_timing', 'lh10')),
    severity   text    NOT NULL CHECK (severity IN ('warn', 'bad', 'info')),
    title      text    NOT NULL,
    rule       text    NOT NULL,
    start_t    integer NOT NULL,
    end_t      integer NOT NULL CHECK (end_t >= start_t),
    actual     jsonb   NOT NULL,                  -- {"value": 2.0, "unit": "LH/min"}
    threshold  jsonb   NOT NULL,
    evidence   jsonb   NOT NULL,
    samples    jsonb   NOT NULL DEFAULT '[]'::jsonb
);
-- Idempotent finalization (re-running replaces the same keys) and the per-match read
-- ordered by start_t (leading match_id; at most a few dozen rows to sort).
CREATE UNIQUE INDEX moments_match_kind_start_uq ON moments (match_id, kind, start_t);

COMMIT;

-- Reference queries for ad-hoc checks (not part of the migration). The API loads the rows and
-- engine::bench computes medians/percentiles in Rust, so the definitions live in one tested place.
-- Benchmark band per minute for hero $1, excluding match $2, at least 3 values per minute:
--   SELECT m.i - 1 AS minute,
--          percentile_disc(ARRAY[0.25, 0.5, 0.75]) WITHIN GROUP (ORDER BY m.v) AS p
--   FROM matches x JOIN match_curves c ON c.match_id = x.id
--   CROSS JOIN LATERAL unnest(c.nw_per_min) WITH ORDINALITY AS m(v, i)
--   WHERE x.hero_id = $1 AND x.status = 'complete' AND x.id <> $2
--   GROUP BY m.i HAVING count(*) >= 3 ORDER BY m.i;
-- Medians for the benchmark table: percentile_cont(0.5) over matches grouped by hero_id.
