-- Cairn initial migration (api/migrations/0001_init.sql). PostgreSQL 16.
--
-- Numeric representation (deliberate):
--   θ, b, SE, information, priors, slopes  -> double precision (float8). They are model
--     estimates computed in f64 in Rust; decimal exactness buys nothing and costs casts.
--   CS, cs_se                              -> integer. Rounded ONCE by the engine
--     (round half away from zero, clamped 100..900) and stored; never re-derived in SQL.
--   percentile cuts, grades, seq, counts   -> smallint.
--   windows, goals, interventions          -> date (district time zone, settings.timezone).
--   instants                               -> timestamptz (UTC).
-- Enumerations are text + CHECK (not PG enums): plain String/serde mapping in sqlx macros,
-- and adding a value is a one-line constraint swap.
-- IDs are uuid (gen_random_uuid(), core in PG13+). Item templates use a text slug id.

CREATE EXTENSION IF NOT EXISTS citext;

-- ---------------------------------------------------------------- identity & auth
CREATE TABLE users (
    id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    email         citext NOT NULL UNIQUE,                 -- login lookup (unique index)
    name          text NOT NULL,
    role          text NOT NULL CHECK (role IN ('teacher', 'admin')),
    password_hash text NOT NULL,                          -- argon2id PHC string
    created_at    timestamptz NOT NULL DEFAULT now()
);

-- Server-side sessions. The cookie holds 32 random bytes (base64url); only SHA-256 is stored,
-- so a DB leak does not leak live sessions. Named auth_sessions to avoid test_sessions confusion.
CREATE TABLE auth_sessions (
    token_hash          bytea PRIMARY KEY CHECK (octet_length(token_hash) = 32),
    user_id             uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_at          timestamptz NOT NULL DEFAULT now(),
    last_seen_at        timestamptz NOT NULL DEFAULT now(),
    expires_at          timestamptz NOT NULL,             -- sliding (idle) expiry
    absolute_expires_at timestamptz NOT NULL              -- hard cap, never extended
);
-- FK cascade on user delete; "sign out everywhere" later.
CREATE INDEX auth_sessions_user_idx ON auth_sessions (user_id);
-- Hourly purge task: DELETE ... WHERE expires_at < now().
CREATE INDEX auth_sessions_expires_idx ON auth_sessions (expires_at);

-- ---------------------------------------------------------------- district settings
-- Single row (no multi-tenancy). version = optimistic concurrency for PUT /settings.
CREATE TABLE settings (
    id                   smallint PRIMARY KEY DEFAULT 1 CHECK (id = 1),
    version              integer NOT NULL DEFAULT 1,
    district_name        text NOT NULL,
    timezone             text NOT NULL DEFAULT 'America/Chicago',  -- IANA; set at install
    consecutive_points   smallint NOT NULL DEFAULT 4 CHECK (consecutive_points BETWEEN 3 AND 6),
    min_probes_for_trend smallint NOT NULL DEFAULT 6 CHECK (min_probes_for_trend BETWEEN 4 AND 12),
    slope_tolerance      double precision NOT NULL DEFAULT 0.5
                         CHECK (slope_tolerance >= 0 AND slope_tolerance <= 5),  -- CS/week
    updated_at           timestamptz NOT NULL DEFAULT now(),
    updated_by           uuid REFERENCES users (id)
);

-- Screening windows. Exclusion constraint = "no overlap" enforced by the DB, deferred so the
-- atomic settings PUT can shift several windows in one transaction.
CREATE TABLE windows (
    id          uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    school_year text NOT NULL CHECK (school_year ~ '^\d{4}-\d{2}$'),   -- '2026-27'
    season      text NOT NULL CHECK (season IN ('fall', 'winter', 'spring')),
    name        text NOT NULL CHECK (length(name) BETWEEN 1 AND 40),
    start_date  date NOT NULL,
    end_date    date NOT NULL,                                       -- inclusive
    CHECK (end_date >= start_date),
    -- One window per season per year; also the lookup for "current year windows".
    CONSTRAINT windows_year_season_key UNIQUE (school_year, season) DEFERRABLE INITIALLY DEFERRED,
    CONSTRAINT windows_no_overlap EXCLUDE USING gist (daterange(start_date, end_date, '[]') WITH &&)
        DEFERRABLE INITIALLY DEFERRED
);

-- Percentile cuts per grade x season (persist across school years). Strictly decreasing.
CREATE TABLE tier_cuts (
    grade        smallint NOT NULL CHECK (grade BETWEEN 0 AND 6),
    season       text NOT NULL CHECK (season IN ('fall', 'winter', 'spring')),
    on_track_min smallint NOT NULL DEFAULT 40,
    watch_min    smallint NOT NULL DEFAULT 25,
    support_min  smallint NOT NULL DEFAULT 10,
    PRIMARY KEY (grade, season),
    CHECK (on_track_min <= 99 AND on_track_min > watch_min AND watch_min > support_min AND support_min >= 1)
);

-- ---------------------------------------------------------------- organisation & roster
CREATE TABLE schools (
    id   uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    name text NOT NULL UNIQUE
);

CREATE TABLE classes (
    id         uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    school_id  uuid NOT NULL REFERENCES schools (id),
    name       text NOT NULL,                                  -- 'Room 204'
    grade      smallint NOT NULL CHECK (grade BETWEEN 0 AND 6),
    teacher_id uuid REFERENCES users (id),                     -- one teacher (co-teaching: next)
    UNIQUE (school_id, name)                                   -- class list order + no dupes
);
-- Teacher's class list and the access check on every class/student request.
CREATE INDEX classes_teacher_idx ON classes (teacher_id);

-- One current class per student (no SIS/enrollment history in scope).
CREATE TABLE students (
    id         uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    class_id   uuid NOT NULL REFERENCES classes (id),
    first_name text NOT NULL,
    last_name  text NOT NULL,
    grade      smallint NOT NULL CHECK (grade BETWEEN 0 AND 6),  -- may differ from class grade
    local_id   text UNIQUE,                                      -- district student number, optional
    active     boolean NOT NULL DEFAULT true,
    created_at timestamptz NOT NULL DEFAULT now()
);
-- Roster query (class overview) and class-scoped access checks.
CREATE INDEX students_class_idx ON students (class_id, last_name, first_name);

-- ---------------------------------------------------------------- item bank
-- Templates are defined in Rust code; rows are upserted at startup so items can FK them.
CREATE TABLE item_templates (
    id               text PRIMARY KEY CHECK (id ~ '^[a-z0-9-]{1,64}$'),   -- 'fraction-of-set'
    code_prefix      text NOT NULL UNIQUE CHECK (code_prefix ~ '^[A-Z]{2,3}$'),  -- 'FS'
    name             text NOT NULL,
    domain           text NOT NULL CHECK (domain IN ('number_sense', 'operations', 'fractions', 'measurement', 'ratio')),
    grade_min        smallint NOT NULL CHECK (grade_min BETWEEN 0 AND 6),
    grade_max        smallint NOT NULL,
    description      text NOT NULL,
    difficulty_model text NOT NULL,
    CHECK (grade_max BETWEEN grade_min AND 6)
);

CREATE SEQUENCE item_code_seq;  -- items.code = code_prefix || '-' || lpad(nextval, 4, '0')

CREATE TABLE items (
    id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    code         text NOT NULL UNIQUE,                             -- 'FS-0412'; table ID column + sort
    template_id  text NOT NULL REFERENCES item_templates (id),
    params       jsonb NOT NULL,
    stem         text NOT NULL,
    choices      text[] NOT NULL CHECK (cardinality(choices) = 4),
    answer_index smallint NOT NULL CHECK (answer_index BETWEEN 0 AND 3),
    visual       jsonb,                                            -- {kind: ten_frame|number_line|fraction_bar,...}
    domain       text NOT NULL CHECK (domain IN ('number_sense', 'operations', 'fractions', 'measurement', 'ratio')),
    grade_min    smallint NOT NULL CHECK (grade_min BETWEEN 0 AND 6),
    grade_max    smallint NOT NULL,
    b            double precision NOT NULL CHECK (b BETWEEN -6 AND 6),  -- Rasch difficulty, logits
    active       boolean NOT NULL DEFAULT true,                    -- retire without deleting history
    created_at   timestamptz NOT NULL DEFAULT now(),
    CHECK (grade_max BETWEEN grade_min AND 6),
    -- Generate-from-template dedup (same params = same item) and per-template item_count.
    CONSTRAINT items_template_params_key UNIQUE (template_id, params)
);
-- CAT candidate pool (active items of the target domain, ordered near θ) and bank filter by domain/b.
-- Grade-band and stem filters are not indexed: the bank is ~1-10k rows, a seq scan is < 2 ms.
CREATE INDEX items_domain_b_idx ON items (domain, b) WHERE active;

-- ---------------------------------------------------------------- testing
CREATE TABLE test_sessions (
    id                uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    student_id        uuid NOT NULL REFERENCES students (id),
    kind              text NOT NULL CHECK (kind IN ('screening', 'probe')),
    window_id         uuid REFERENCES windows (id),
    grade             smallint NOT NULL CHECK (grade BETWEEN 0 AND 6),  -- snapshot = norm group
    status            text NOT NULL DEFAULT 'in_progress'
                      CHECK (status IN ('in_progress', 'completed', 'abandoned')),
    answer_mode       text CHECK (answer_mode IN ('live', 'simulated')),  -- fixed by first answer
    -- engine snapshot (settings/code changes never alter a running test)
    prior_mean        double precision NOT NULL,
    prior_sd          double precision NOT NULL DEFAULT 1.0,
    prior_source      text NOT NULL CHECK (prior_source IN ('grade_mean', 'last_screening')),
    start_theta       double precision NOT NULL,
    se_target         double precision NOT NULL,
    min_items         smallint NOT NULL,
    max_items         smallint NOT NULL,
    selection_seed    bigint NOT NULL,                     -- randomesque RNG seed
    sim_seed          bigint,                              -- simulator RNG seed (simulated only)
    -- pending (presented, unanswered) item; θ/SE are NOT stored here (derived from responses)
    next_seq          smallint NOT NULL DEFAULT 1,
    current_item_id   uuid REFERENCES items (id),
    current_selection jsonb,                               -- selection record copied into responses.reason
    -- write-once result, copied from the final response in the completing transaction
    stop_reason       text CHECK (stop_reason IN ('se_target', 'max_items', 'pool_exhausted')),
    theta             double precision,
    se                double precision,
    cs                integer CHECK (cs BETWEEN 100 AND 900),
    cs_se             integer,
    created_by        uuid NOT NULL REFERENCES users (id),
    created_at        timestamptz NOT NULL DEFAULT now(),
    last_activity_at  timestamptz NOT NULL DEFAULT now(),  -- idle > 24 h => abandoned on next create
    completed_at      timestamptz,
    completed_on      date,                                -- completed_at in district tz (chart x, rule dates)
    CHECK ((kind = 'screening') = (window_id IS NOT NULL)),
    CHECK (status = 'in_progress' OR current_item_id IS NULL),
    CHECK (status <> 'completed' OR (answer_mode IS NOT NULL AND stop_reason IS NOT NULL
           AND theta IS NOT NULL AND se IS NOT NULL AND cs IS NOT NULL AND cs_se IS NOT NULL
           AND completed_at IS NOT NULL AND completed_on IS NOT NULL))
);
-- One in-progress session per student and kind: resume semantics, and a double-clicked
-- "Start" cannot create two sessions (second INSERT fails -> return the existing one).
CREATE UNIQUE INDEX test_sessions_one_open_idx ON test_sessions (student_id, kind)
    WHERE status = 'in_progress';
-- Local norms, roster and tier-cut preview: counted screenings per window x grade, by CS.
-- Covering, so percentile window functions run as an index-only scan.
CREATE INDEX test_sessions_norms_idx ON test_sessions (window_id, grade, cs)
    INCLUDE (student_id, completed_at)
    WHERE status = 'completed' AND answer_mode = 'live' AND kind = 'screening';
-- Student page (history, growth, probes for the decision rule), sparklines, latest result,
-- and the CAT exposure rule (items this student saw in the last 90 days).
CREATE INDEX test_sessions_student_idx ON test_sessions (student_id, created_at);

-- One row per answered item. Source of truth for a session's θ/SE (EAP over all rows).
-- theta_after/se_after are the engine's audit record and must equal a recomputation.
CREATE TABLE responses (
    session_id     uuid NOT NULL REFERENCES test_sessions (id) ON DELETE CASCADE,
    seq            smallint NOT NULL CHECK (seq >= 1),
    item_id        uuid NOT NULL REFERENCES items (id),
    choice_index   smallint NOT NULL CHECK (choice_index BETWEEN 0 AND 3),
    correct        boolean NOT NULL,
    theta_before   double precision NOT NULL,          -- θ̂ at selection
    se_before      double precision NOT NULL,
    info           double precision NOT NULL,          -- P(1-P) at theta_before
    theta_after    double precision NOT NULL,
    se_after       double precision NOT NULL,
    reason         jsonb NOT NULL,                     -- {rule, pick_rank, top_k, pool_size, target_domain, previous_domain}
    sim_true_theta double precision,                   -- non-null iff answered by the simulator
    answered_at    timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (session_id, seq),                     -- trace order; double-submit backstop
    CONSTRAINT responses_no_repeat_key UNIQUE (session_id, item_id)  -- no item twice in a test
);
-- Item stats (administered, p-value) over live answers: index-only aggregate per item.
CREATE INDEX responses_item_live_idx ON responses (item_id) INCLUDE (correct, answered_at)
    WHERE sim_true_theta IS NULL;

-- ---------------------------------------------------------------- progress monitoring
CREATE TABLE goals (
    id                  uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    student_id          uuid NOT NULL REFERENCES students (id),
    baseline_session_id uuid NOT NULL REFERENCES test_sessions (id),
    baseline_cs         integer NOT NULL CHECK (baseline_cs BETWEEN 100 AND 900),
    baseline_date       date NOT NULL,
    target_cs           integer NOT NULL CHECK (target_cs BETWEEN 100 AND 900),
    end_date            date NOT NULL,
    created_by          uuid NOT NULL REFERENCES users (id),
    created_at          timestamptz NOT NULL DEFAULT now(),
    updated_at          timestamptz NOT NULL DEFAULT now(),
    closed_at           timestamptz,                     -- set by rebaseline; history kept
    CHECK (end_date >= baseline_date + 14)
);
-- At most one active goal per student; also the student-page lookup.
CREATE UNIQUE INDEX goals_one_active_idx ON goals (student_id) WHERE closed_at IS NULL;

CREATE TABLE interventions (
    id         uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    student_id uuid NOT NULL REFERENCES students (id),
    name       text NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    start_date date NOT NULL,
    end_date   date,                                     -- null = active
    created_by uuid NOT NULL REFERENCES users (id),
    created_at timestamptz NOT NULL DEFAULT now(),
    CHECK (end_date IS NULL OR end_date >= start_date)
);
-- At most one active intervention per student (409 intervention-active otherwise).
CREATE UNIQUE INDEX interventions_one_active_idx ON interventions (student_id) WHERE end_date IS NULL;
-- Student page phase bands, oldest first.
CREATE INDEX interventions_student_idx ON interventions (student_id, start_date);
