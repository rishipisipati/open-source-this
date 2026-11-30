-- 0003_v2.sql : Gatecrash v2 (Speedrun, server timing, rematch, fluency, streak). Additive over 0002.
-- BACKEND: copy verbatim to api/migrations/0003_v2.sql. Every index states the query it serves.
-- Design: courses are (bank_id, seed) - no table (items are immutable after import, so the order is a pure
-- function of the bank's items by seq + seed). Records, PB, medal, sum-of-best, ghost are DERIVED from finished
-- speedrun rides + their presentations (no records table, no ghost blobs). Fluency + streak are small tables.
-- All v1 rows backfill as Classic rides with server timing approximated from response_ms.

-- ---------------------------------------------------------------- rides
ALTER TABLE rides
    ADD COLUMN mode          text    NOT NULL DEFAULT 'classic' CHECK (mode IN ('classic', 'speedrun')),
    ADD COLUMN course_seed   integer CHECK (course_seed BETWEEN 1 AND 999999), -- speedrun only; 1 = default course
    ADD COLUMN par_ms        integer CHECK (par_ms > 0),                      -- speedrun only; frozen at start
    ADD COLUMN target_count  integer NOT NULL DEFAULT 0 CHECK (target_count >= 0), -- bank size (classic) / course size
    ADD COLUMN cleared_count integer NOT NULL DEFAULT 0,  -- distinct target items answered correctly at least once
    ADD COLUMN cleared_at    timestamptz,                 -- finish line crossed (classic: bank cleared; speedrun: finished)
    ADD COLUMN official_ms   integer NOT NULL DEFAULT 0 CHECK (official_ms >= 0), -- sum(gate_ms + penalty_ms)
    ADD COLUMN penalty_ms    integer NOT NULL DEFAULT 0 CHECK (penalty_ms >= 0),  -- sum(penalty_ms)
    ADD COLUMN split_ms      integer[] NOT NULL DEFAULT '{}' CHECK (cardinality(split_ms) <= 5), -- cumulative official_ms at each split
    ADD COLUMN titles        text[]  NOT NULL DEFAULT '{}'
        CHECK (titles <@ ARRAY['clean_run', 'blitz', 'comeback']::text[]),
    ADD COLUMN freeze_earned boolean NOT NULL DEFAULT false; -- at most one streak freeze per ride

-- Speedrun has no pips/health.
ALTER TABLE rides ALTER COLUMN pips DROP NOT NULL, ALTER COLUMN health DROP NOT NULL;
ALTER TABLE rides DROP CONSTRAINT rides_end_reason_check;
ALTER TABLE rides ADD CONSTRAINT rides_end_reason_check
    CHECK (end_reason IN ('health', 'quit', 'abandoned', 'finished'));

-- Backfill v1 rows (all classic): target = bank size, cleared = distinct correct items, official = clamped response_ms.
UPDATE rides r SET
    target_count  = (SELECT count(*) FROM items i WHERE i.bank_id = r.bank_id),
    cleared_count = (SELECT count(DISTINCT p.item_id) FROM presentations p WHERE p.ride_id = r.id AND p.correct),
    official_ms   = (SELECT COALESCE(sum(LEAST(GREATEST(p.response_ms, 300),
                         round(p.gate_distance_m * 3600.0 / p.speed_limit_kmh)::int + 1000)), 0)
                     FROM presentations p WHERE p.ride_id = r.id AND p.answered_at IS NOT NULL);
UPDATE rides SET cleared_at = COALESCE(ended_at, now())
WHERE target_count > 0 AND cleared_count = target_count;

ALTER TABLE rides
    ADD CONSTRAINT rides_mode_shape_check CHECK (
        (mode = 'classic'  AND pips IS NOT NULL AND health IS NOT NULL AND course_seed IS NULL AND par_ms IS NULL)
     OR (mode = 'speedrun' AND pips IS NULL AND health IS NULL AND course_seed IS NOT NULL AND par_ms IS NOT NULL
         AND end_reason IS DISTINCT FROM 'health')),
    ADD CONSTRAINT rides_cleared_check CHECK (
        cleared_count BETWEEN 0 AND target_count
        AND (cleared_at IS NULL OR cleared_count = target_count)
        AND penalty_ms <= official_ms),
    -- A finished speedrun is the only thing records read: it must be complete.
    ADD CONSTRAINT rides_finished_check CHECK (
        end_reason IS DISTINCT FROM 'finished' OR cleared_at IS NOT NULL);

-- Records per (user, bank, course): PB = min(official_ms), attempts = count, sum-of-best over split_ms,
-- ghost = the PB ride, trophy-room run chart, title counts (prefix user_id). Partial: abandoned/quit runs and
-- classic rides never appear in records, and stay out of the index.
CREATE INDEX rides_records_idx ON rides (user_id, bank_id, course_seed, official_ms)
    WHERE mode = 'speedrun' AND end_reason = 'finished';

-- ---------------------------------------------------------------- presentations
ALTER TABLE presentations
    ADD COLUMN opened_at      timestamptz, -- timing start = served_at + 1 s lead (see ADR v2 "Timing")
    ADD COLUMN timeout_ms     integer,     -- per-gate cap = cruise time to the gate + 1 s
    ADD COLUMN curve          real    NOT NULL DEFAULT 0 CHECK (curve BETWEEN -1 AND 1),
    ADD COLUMN is_rematch     boolean NOT NULL DEFAULT false, -- re-serve of an item missed earlier in this ride
    -- answer-time columns (NULL until answered, like the v1 answer columns)
    ADD COLUMN paused_ms      integer CHECK (paused_ms BETWEEN 0 AND 600000), -- client-reported pause inside the gate
    ADD COLUMN gate_ms        integer CHECK (gate_ms >= 300),                 -- official server time for this gate
    ADD COLUMN penalty_ms     integer CHECK (penalty_ms IN (0, 5000)),        -- speedrun wrong gate = 5000, else 0
    ADD COLUMN rematch_at_seq integer;     -- set on a wrong answer: the seq at which the item is due again (+3..5)

UPDATE presentations SET
    opened_at  = served_at,
    timeout_ms = round(gate_distance_m * 3600.0 / speed_limit_kmh)::int + 1000;
UPDATE presentations SET
    paused_ms  = 0,
    penalty_ms = 0,
    gate_ms    = LEAST(GREATEST(response_ms, 300), timeout_ms)
WHERE answered_at IS NOT NULL;

ALTER TABLE presentations
    ALTER COLUMN opened_at SET NOT NULL,
    ALTER COLUMN timeout_ms SET NOT NULL,
    ADD CONSTRAINT presentations_timeout_check CHECK (timeout_ms BETWEEN 1000 AND 60000),
    ADD CONSTRAINT presentations_opened_check CHECK (opened_at >= served_at),
    ADD CONSTRAINT presentations_v2_answer_check CHECK (
        num_nulls(answered_at, paused_ms, gate_ms, penalty_ms) IN (0, 4)
        AND (gate_ms IS NULL OR gate_ms <= timeout_ms)),
    ADD CONSTRAINT presentations_rematch_check CHECK (
        rematch_at_seq IS NULL OR (correct IS FALSE AND rematch_at_seq BETWEEN seq + 3 AND seq + 5));
-- (Rematch queue = per item, its latest presentation in the ride is wrong; read from the ride's rows, which the
-- answer tx already loads via presentations_ride_seq_uq. No extra index.)

-- ---------------------------------------------------------------- fluency (per player x item)
-- Level is derived: locked_at -> locked, fluent_at -> fluent, learned_at -> learned, no row -> new.
CREATE TABLE item_fluency (
    item_id           bigint      NOT NULL REFERENCES items (id) ON DELETE CASCADE,
    user_id           bigint      NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    bank_id           bigint      NOT NULL,  -- denormalised from items (rows go with the items' cascade)
    learned_at        timestamptz NOT NULL,  -- first correct answer
    fast_rides        smallint    NOT NULL DEFAULT 0 CHECK (fast_rides BETWEEN 0 AND 2), -- distinct rides with a fast correct (until fluent)
    last_fast_ride_id bigint,                -- so two fast answers in one ride count once
    fluent_at         timestamptz,           -- 2nd distinct fast ride
    locked_at         timestamptz,           -- fast correct >= 3 days after fluent_at
    updated_at        timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (item_id, user_id),
    CHECK (fluent_at IS NULL OR (fluent_at >= learned_at AND fast_rides = 2)),
    CHECK (locked_at IS NULL OR (fluent_at IS NOT NULL AND locked_at >= fluent_at + interval '3 days'))
);
-- PK (item_id, user_id): per-answer upsert, items-table LEFT JOIN, and the FK cascade from items (bank delete).
-- Fluency bar per bank (GET /banks, /trophies, run card "newly fluent": WHERE user_id AND bank_id).
CREATE INDEX item_fluency_user_bank_idx ON item_fluency (user_id, bank_id);

-- v1 backfill: every item a player has answered correctly is Learned (fast-ness needs server timing: not backfilled).
INSERT INTO item_fluency (item_id, user_id, bank_id, learned_at)
SELECT p.item_id, r.user_id, r.bank_id, min(p.answered_at)
FROM presentations p JOIN rides r ON r.id = p.ride_id
WHERE p.correct
GROUP BY p.item_id, r.user_id, r.bank_id;

-- ---------------------------------------------------------------- streak (one row per player)
CREATE TABLE player_streaks (
    user_id      bigint      PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE, -- PK serves every read/write
    tz           text        NOT NULL DEFAULT 'UTC', -- IANA name from the client, validated vs pg_timezone_names
    current_days integer     NOT NULL DEFAULT 0 CHECK (current_days >= 0),
    best_days    integer     NOT NULL DEFAULT 0 CHECK (best_days >= current_days),
    freezes      smallint    NOT NULL DEFAULT 0 CHECK (freezes BETWEEN 0 AND 3),
    last_day     date,                            -- last local day credited
    updated_at   timestamptz NOT NULL DEFAULT now()
);
