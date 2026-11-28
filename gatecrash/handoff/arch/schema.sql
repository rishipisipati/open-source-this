-- 0002_domain.sql : Gatecrash domain tables (users + sessions already exist from 0001_auth.sql).
-- BACKEND: copy verbatim to api/migrations/0002_domain.sql. Every index states the query it serves.
-- Numbers: theta / b / se are double precision (EAP + JMLE run in f64; no rounding in storage).
-- Points, score, health, streak, ms, km/h, metres are integer. Ratings are derived, never stored.

CREATE TABLE banks (
    id                 bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    user_id            bigint      NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name               text        NOT NULL CHECK (length(btrim(name)) BETWEEN 1 AND 80),
    created_at         timestamptz NOT NULL DEFAULT now(),
    last_calibrated_at timestamptz
);
-- 409 name-taken on import + bank list for a user (GET /api/banks sorts by name in memory; tens of rows).
CREATE UNIQUE INDEX banks_user_name_uq ON banks (user_id, lower(name));

CREATE TABLE items (
    id            bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    bank_id       bigint           NOT NULL REFERENCES banks (id) ON DELETE CASCADE,
    seq           integer          NOT NULL CHECK (seq >= 1),            -- import row number
    stem          text             NOT NULL CHECK (length(stem) BETWEEN 1 AND 240),
    options       text[]           NOT NULL CHECK (cardinality(options) = 4 AND array_position(options, NULL) IS NULL),
    correct       smallint         NOT NULL CHECK (correct BETWEEN 0 AND 3), -- index into options (import order)
    topic         text             CHECK (topic IS NULL OR length(topic) BETWEEN 1 AND 60),
    explanation   text             CHECK (explanation IS NULL OR length(explanation) <= 400),
    prior_b       double precision NOT NULL CHECK (prior_b BETWEEN -3 AND 3),  -- as imported
    b             double precision NOT NULL CHECK (b BETWEEN -4 AND 4),        -- current estimate
    calibrated    boolean          NOT NULL DEFAULT false,               -- last recalibration had >= 20 responses
    n_responses   integer          NOT NULL DEFAULT 0 CHECK (n_responses >= 0),  -- maintained per answer
    n_correct     integer          NOT NULL DEFAULT 0 CHECK (n_correct BETWEEN 0 AND n_responses),
    CHECK (char_length(array_to_string(options, '')) <= 320)
);
-- Items table default order (bank_id, seq), selection pool load (WHERE bank_id), FK cascade from banks.
CREATE UNIQUE INDEX items_bank_seq_uq ON items (bank_id, seq);

CREATE TABLE rides (
    id            bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    user_id       bigint           NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    bank_id       bigint           NOT NULL REFERENCES banks (id) ON DELETE CASCADE,
    status        text             NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'ended')),
    end_reason    text             CHECK (end_reason IN ('health', 'quit', 'abandoned')),
    seed          bigint           NOT NULL,   -- randomesque selection + option shuffle rng (per seq stream)
    pips          smallint         NOT NULL CHECK (pips BETWEEN 1 AND 10),
    health        smallint         NOT NULL CHECK (health BETWEEN 0 AND pips),
    score         integer          NOT NULL DEFAULT 0 CHECK (score >= 0),
    streak        integer          NOT NULL DEFAULT 0 CHECK (streak >= 0),
    best_streak   integer          NOT NULL DEFAULT 0 CHECK (best_streak >= streak),
    gates         integer          NOT NULL DEFAULT 0 CHECK (gates >= 0),
    correct_count integer          NOT NULL DEFAULT 0 CHECK (correct_count BETWEEN 0 AND gates),
    theta         double precision NOT NULL DEFAULT 0,
    se            double precision NOT NULL DEFAULT 1 CHECK (se > 0),
    started_at    timestamptz      NOT NULL DEFAULT now(),
    ended_at      timestamptz,
    CHECK ((status = 'active') = (end_reason IS NULL AND ended_at IS NULL)),
    CHECK (status = 'active' OR ended_at >= started_at)
);
-- Invariant "at most one active ride per user"; startRide finds and abandons it via this index.
CREATE UNIQUE INDEX rides_one_active_per_user_uq ON rides (user_id) WHERE status = 'active';
-- Progress (user, bank, ORDER BY started_at), bank list aggregates (best/last rating per bank),
-- latest ride of the user (ORDER BY started_at DESC LIMIT 1 over this user's few thousand rows at 10x).
CREATE INDEX rides_user_bank_started_idx ON rides (user_id, bank_id, started_at);
-- FK cascade from banks and calibration's "all rides of bank" scan.
CREATE INDEX rides_bank_idx ON rides (bank_id);

-- One row per served gate. The answer columns stay NULL until answered; the open presentation of an
-- ended ride stays unanswered forever and is never shown (results list only answered rows).
CREATE TABLE presentations (
    id              bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    ride_id         bigint           NOT NULL REFERENCES rides (id) ON DELETE CASCADE,
    item_id         bigint           NOT NULL REFERENCES items (id) ON DELETE CASCADE,
    seq             integer          NOT NULL CHECK (seq >= 1),
    -- option_order[lane+1] = index into items.options shown in that lane (a permutation of 0..3).
    option_order    smallint[]       NOT NULL CHECK (cardinality(option_order) = 4
                                      AND option_order @> ARRAY[0,1,2,3]::smallint[]),
    correct_lane    smallint         NOT NULL CHECK (correct_lane BETWEEN 0 AND 3), -- denormalised from order + items.correct
    b_served        double precision NOT NULL,  -- b at serve time (scoring + speed limit stay stable across recalibration)
    speed_limit_kmh smallint         NOT NULL CHECK (speed_limit_kmh BETWEEN 50 AND 130 AND speed_limit_kmh % 10 = 0),
    gate_distance_m smallint         NOT NULL CHECK (gate_distance_m BETWEEN 260 AND 520),
    served_at       timestamptz      NOT NULL DEFAULT now(),
    -- answer (all NULL or all set)
    lane            smallint         CHECK (lane BETWEEN 0 AND 3),
    commit_kind     text             CHECK (commit_kind IN ('boost', 'timeout')),
    correct         boolean,
    response_ms     integer          CHECK (response_ms BETWEEN 0 AND 600000), -- client game-time, clamped to wall time
    points          integer          CHECK (points >= 0),
    early_bonus     integer          CHECK (early_bonus BETWEEN 0 AND 50),
    theta_after     double precision,
    se_after        double precision CHECK (se_after > 0),
    answered_at     timestamptz,
    CHECK (num_nulls(lane, commit_kind, correct, response_ms, points, early_bonus, theta_after, se_after, answered_at) IN (0, 9))
);
-- Ride results / trace (WHERE ride_id ORDER BY seq), next seq, "no repeats within a ride" and least-recently-seen
-- (item_id, max(seq) per ride), FK cascade from rides. Also guarantees one row per gate number.
CREATE UNIQUE INDEX presentations_ride_seq_uq ON presentations (ride_id, seq);
-- FK cascade from items (bank delete) without a full scan.
CREATE INDEX presentations_item_idx ON presentations (item_id);
-- The open presentation of a ride: at most one unanswered row per ride (answer + quit + idempotency rely on it).
CREATE UNIQUE INDEX presentations_open_uq ON presentations (ride_id) WHERE answered_at IS NULL;
