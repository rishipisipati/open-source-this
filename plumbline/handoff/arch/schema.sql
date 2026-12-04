-- Plumbline schema v1 — contract frozen 2026-12-03. Backend copies this into api/migrations/0001_init.sql unchanged.
-- Conventions
--   * bigint identity PKs; every timestamp is timestamptz (UTC on the wire).
--   * Statistics (p, r_pb, ...) are double precision, stored unrounded; the API rounds to 4 dp (half away from zero).
--   * Scores, counts, cut scores are integer. Config ratios that must be exact are stored as integers
--     (weight_bp = basis points summing to 10000; time_multiplier_pct = 100..300) so sqlx needs no decimal crate.
--   * Status columns are text + CHECK (simpler sqlx mapping and migrations than PG enums).
--   * Published forms are immutable: enforced by the API AND by triggers below (defence in depth).

-- Single program (one certification program; multi-program is out of scope).
CREATE TABLE program (
    id                 smallint PRIMARY KEY DEFAULT 1 CHECK (id = 1),
    name               text    NOT NULL,
    form_length        integer NOT NULL DEFAULT 60 CHECK (form_length BETWEEN 1 AND 300),
    default_cut_score  integer NOT NULL DEFAULT 42 CHECK (default_cut_score >= 0),
    target_p_min       double precision NOT NULL DEFAULT 0.40,
    target_p_max       double precision NOT NULL DEFAULT 0.85,
    kr20_target        double precision NOT NULL DEFAULT 0.85 CHECK (kr20_target BETWEEN 0 AND 1),
    max_exposure       integer NOT NULL DEFAULT 500 CHECK (max_exposure > 0),
    min_n_for_stats    integer NOT NULL DEFAULT 30 CHECK (min_n_for_stats > 0),
    CHECK (default_cut_score <= form_length),
    CHECK (0 <= target_p_min AND target_p_min < target_p_max AND target_p_max <= 1)
);

CREATE TABLE domains (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    code        text     NOT NULL UNIQUE,
    name        text     NOT NULL,
    weight_bp   integer  NOT NULL CHECK (weight_bp BETWEEN 1 AND 10000),  -- API weight = weight_bp / 10000
    position    smallint NOT NULL UNIQUE,                                  -- display order + chart colour index
    prior_p     double precision NOT NULL CHECK (prior_p BETWEEN 0 AND 1),
    prior_r_pb  double precision NOT NULL CHECK (prior_r_pb BETWEEN -1 AND 1)
);

CREATE TABLE users (
    id             bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    email          text NOT NULL,
    name           text NOT NULL,
    password_hash  text NOT NULL,                     -- argon2id PHC string
    created_at     timestamptz NOT NULL DEFAULT now()
);
-- Login lookup by email, case-insensitive; also enforces one account per address.
CREATE UNIQUE INDEX users_email_lower_uq ON users (lower(email));

CREATE TABLE items (
    id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    code         text GENERATED ALWAYS AS
                   ('PL-' || CASE WHEN id < 10000 THEN lpad(id::text, 4, '0') ELSE id::text END) STORED,
    domain_id    bigint NOT NULL REFERENCES domains (id),
    level        text   NOT NULL CHECK (level IN ('recall', 'application', 'analysis')),
    status       text   NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'in_review', 'approved', 'retired')),
    stem         text   NOT NULL CHECK (length(stem) BETWEEN 1 AND 4000),
    option_a     text   NOT NULL CHECK (length(option_a) BETWEEN 1 AND 1000),
    option_b     text   NOT NULL CHECK (length(option_b) BETWEEN 1 AND 1000),
    option_c     text   NOT NULL CHECK (length(option_c) BETWEEN 1 AND 1000),
    option_d     text   NOT NULL CHECK (length(option_d) BETWEEN 1 AND 1000),
    answer_key   text   NOT NULL CHECK (answer_key IN ('A', 'B', 'C', 'D')),  -- API field `key`; never sent to /api/delivery
    rationale    text   NOT NULL DEFAULT '',
    version      integer NOT NULL DEFAULT 1,           -- optimistic concurrency (PATCH / transitions)
    created_by   bigint REFERENCES users (id),
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now()
);
-- `q` exact-code search and uniqueness of the human id.
CREATE UNIQUE INDEX items_code_uq ON items (code);
-- Bank filters (domain + status) and the auto-fill scan of approved items per domain.
CREATE INDEX items_domain_status_idx ON items (domain_id, status);
-- Status-only filter (e.g. "in_review" queue across domains).
CREATE INDEX items_status_idx ON items (status);
-- No trigram index on stem: at <= 2,400 items an ILIKE seq scan is ~1-3 ms. Add pg_trgm only if the bank passes ~50k.

-- Enemy pairs: one row per unordered pair (lo < hi), symmetric by construction.
CREATE TABLE enemy_pairs (
    item_lo     bigint NOT NULL REFERENCES items (id),
    item_hi     bigint NOT NULL REFERENCES items (id),
    created_at  timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (item_lo, item_hi),                    -- lookups from the lower id side
    CHECK (item_lo < item_hi)
);
-- Lookups from the higher id side (enemies of X = lo-side PK scan UNION hi-side index scan).
CREATE INDEX enemy_pairs_hi_idx ON enemy_pairs (item_hi);

-- Review workflow audit trail; every transition carries a comment.
CREATE TABLE item_events (
    id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    item_id      bigint NOT NULL REFERENCES items (id),
    from_status  text   NOT NULL,
    to_status    text   NOT NULL,
    comment      text   NOT NULL CHECK (length(btrim(comment)) > 0),
    actor_id     bigint NOT NULL REFERENCES users (id),
    created_at   timestamptz NOT NULL DEFAULT now()
);
-- Drawer history: latest 20 events for one item.
CREATE INDEX item_events_item_idx ON item_events (item_id, created_at DESC);

CREATE TABLE forms (
    id            bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name          text    NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    status        text    NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'published')),
    length        integer NOT NULL CHECK (length BETWEEN 1 AND 300),
    cut_score     integer NOT NULL CHECK (cut_score >= 0),
    version       integer NOT NULL DEFAULT 1,
    published_at  timestamptz,
    published_by  bigint REFERENCES users (id),
    created_at    timestamptz NOT NULL DEFAULT now(),
    updated_at    timestamptz NOT NULL DEFAULT now(),
    CHECK (cut_score <= length),
    CHECK ((status = 'published') = (published_at IS NOT NULL))
);
-- Duplicate form names return 409 on create; names are what pickers show.
CREATE UNIQUE INDEX forms_name_lower_uq ON forms (lower(name));

CREATE TABLE form_items (
    form_id   bigint  NOT NULL REFERENCES forms (id) ON DELETE CASCADE,
    position  integer NOT NULL CHECK (position >= 1),
    item_id   bigint  NOT NULL REFERENCES items (id),
    -- Frozen copy taken at publish: {"stem", "options":[{"label","text"} x4], "key", "domain_id", "level"}.
    -- Delivery, scoring and results read ONLY this, so later item edits never change a published form.
    snapshot  jsonb,
    PRIMARY KEY (form_id, position),                   -- ordered read of a form; draft save = delete + insert
    UNIQUE (form_id, item_id)                          -- an item appears at most once per form
);
-- Reverse lookup "forms containing item X" (per-form stats history, exposure, FK checks on items).
CREATE INDEX form_items_item_idx ON form_items (item_id);

CREATE TABLE sittings (
    id                bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name              text    NOT NULL CHECK (length(name) BETWEEN 1 AND 120),
    form_id           bigint  NOT NULL REFERENCES forms (id),
    opens_at          timestamptz NOT NULL,
    closes_at         timestamptz NOT NULL,
    capacity          integer NOT NULL CHECK (capacity BETWEEN 1 AND 10000),
    duration_minutes  integer NOT NULL CHECK (duration_minutes BETWEEN 1 AND 600),
    created_at        timestamptz NOT NULL DEFAULT now(),
    CHECK (closes_at > opens_at)
);
-- Upcoming (closes_at >= now) / past (closes_at < now) tabs.
CREATE INDEX sittings_closes_idx ON sittings (closes_at);
-- FK from forms; "sittings of this form" for the results sitting filter.
CREATE INDEX sittings_form_idx ON sittings (form_id);

CREATE TABLE candidates (
    id                   bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    sitting_id           bigint   NOT NULL REFERENCES sittings (id) ON DELETE CASCADE,
    name                 text     NOT NULL,
    email                text,                                    -- NULL only for simulated candidates
    access_code          text,                                    -- canonical 'PLX-XXXX-XXXX'; NULL only for simulated
    time_multiplier_pct  smallint NOT NULL DEFAULT 100
                           CHECK (time_multiplier_pct BETWEEN 100 AND 300 AND time_multiplier_pct % 25 = 0),
    simulated            boolean  NOT NULL DEFAULT false,
    created_at           timestamptz NOT NULL DEFAULT now(),
    CHECK (simulated OR (email IS NOT NULL AND access_code IS NOT NULL))
);
-- Redeem lookup on every /api/delivery/session call; codes are globally unique.
CREATE UNIQUE INDEX candidates_access_code_uq ON candidates (access_code) WHERE access_code IS NOT NULL;
-- 409 candidate-exists: one registration per email per sitting (real candidates only).
CREATE UNIQUE INDEX candidates_sitting_email_uq ON candidates (sitting_id, lower(email)) WHERE NOT simulated;
-- Roster (real candidates) and seat / simulated counts per sitting.
CREATE INDEX candidates_sitting_idx ON candidates (sitting_id, simulated);

CREATE TABLE attempts (
    id             bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    candidate_id   bigint  NOT NULL UNIQUE REFERENCES candidates (id) ON DELETE CASCADE,  -- one attempt per candidate
    form_id        bigint  NOT NULL REFERENCES forms (id),   -- denormalised from the sitting for results queries
    started_at     timestamptz NOT NULL,
    deadline_at    timestamptz NOT NULL,                     -- started_at + duration x multiplier, fixed at start
    submitted_at   timestamptz,
    submit_reason  text CHECK (submit_reason IN ('candidate', 'timeout', 'simulated')),
    score          integer CHECK (score >= 0),               -- number correct, graded from the snapshot
    passed         boolean,
    CHECK (deadline_at > started_at),
    CHECK ((submitted_at IS NULL) = (submit_reason IS NULL)
       AND (submitted_at IS NULL) = (score IS NULL)
       AND (score IS NULL) = (passed IS NULL))
);
-- Results: all submitted attempts of a form, plus the cache fingerprint (count, max(submitted_at)).
CREATE INDEX attempts_form_submitted_idx ON attempts (form_id, submitted_at) WHERE submitted_at IS NOT NULL;
-- Finaliser sweep: open attempts whose deadline has passed.
CREATE INDEX attempts_open_deadline_idx ON attempts (deadline_at) WHERE submitted_at IS NULL;

CREATE TABLE responses (
    attempt_id  bigint   NOT NULL REFERENCES attempts (id) ON DELETE CASCADE,
    position    smallint NOT NULL CHECK (position >= 1),
    choice      text CHECK (choice IN ('A', 'B', 'C', 'D')),   -- NULL = cleared / unanswered
    flagged     boolean  NOT NULL DEFAULT false,
    saved_at    timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (attempt_id, position)                  -- PUT upsert target; per-attempt read and results bulk load
);

-- Per-form item statistics written by the engine (after simulate, and when results are recomputed).
CREATE TABLE item_form_stats (
    item_id      bigint  NOT NULL REFERENCES items (id),
    form_id      bigint  NOT NULL REFERENCES forms (id) ON DELETE CASCADE,
    n            integer NOT NULL CHECK (n >= 0),
    p            double precision,
    r_pb         double precision,
    computed_at  timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (item_id, form_id)                      -- pooling reads all rows of one item; list joins by item_id
);
-- FK cascade when a draft form is deleted; "stats of form X" rewrite.
CREATE INDEX item_form_stats_form_idx ON item_form_stats (form_id);

-- Pooled bank stats: n-weighted mean across forms. exposure = n (submitted attempts that saw the item).
-- Items with n < program.min_n_for_stats (or no row) use their domain priors and are marked estimated by the API.
CREATE VIEW item_bank_stats AS
SELECT item_id,
       sum(n)::integer                                   AS n,
       sum(n * p)    / nullif(sum(n) FILTER (WHERE p IS NOT NULL), 0)    AS p,
       sum(n * r_pb) / nullif(sum(n) FILTER (WHERE r_pb IS NOT NULL), 0) AS r_pb
FROM item_form_stats
GROUP BY item_id;

-- Memoised engine output for GET /forms/{id}/results (+ item detail). Valid while (attempts_n, last_submitted_at)
-- still match the live attempts; submitted attempts are never deleted, so the fingerprint is sufficient.
CREATE TABLE form_analysis_cache (
    form_id            bigint  NOT NULL REFERENCES forms (id) ON DELETE CASCADE,
    sitting_id         bigint  NOT NULL DEFAULT 0,      -- 0 = all sittings (avoids NULL in the PK)
    attempts_n         integer NOT NULL,
    last_submitted_at  timestamptz,
    payload            jsonb   NOT NULL,
    computed_at        timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (form_id, sitting_id)                   -- single-row lookup per results request
);

-- Server-side sessions for staff (pl_session) and candidates (pl_attempt). Only SHA-256 of the token is stored.
CREATE TABLE sessions (
    token_hash    bytea PRIMARY KEY,                    -- looked up on every authenticated request
    kind          text  NOT NULL CHECK (kind IN ('staff', 'attempt')),
    user_id       bigint REFERENCES users (id) ON DELETE CASCADE,
    candidate_id  bigint REFERENCES candidates (id) ON DELETE CASCADE,
    created_at    timestamptz NOT NULL DEFAULT now(),
    last_seen_at  timestamptz NOT NULL DEFAULT now(),
    expires_at    timestamptz NOT NULL,
    CHECK ((kind = 'staff') = (user_id IS NOT NULL)),
    CHECK ((kind = 'attempt') = (candidate_id IS NOT NULL))
);
-- Hourly purge of expired sessions.
CREATE INDEX sessions_expires_idx ON sessions (expires_at);
-- Cascade when a candidate is removed (their attempt session must die immediately).
CREATE INDEX sessions_candidate_idx ON sessions (candidate_id) WHERE candidate_id IS NOT NULL;
-- Cascade on user deletion / "sign out everywhere".
CREATE INDEX sessions_user_idx ON sessions (user_id) WHERE user_id IS NOT NULL;

-- ---------------------------------------------------------------------------------------------------------------
-- Immutability of published forms (defence in depth; the API already returns 409 form-published).
-- Publish order inside one transaction: UPDATE form_items SET snapshot = ...; then UPDATE forms SET status='published'.
CREATE FUNCTION forbid_published_form_change() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF TG_TABLE_NAME = 'forms' THEN
        IF TG_OP = 'DELETE' AND OLD.status = 'published' THEN
            RAISE EXCEPTION 'form % is published and cannot be deleted', OLD.id USING ERRCODE = 'check_violation';
        END IF;
        IF TG_OP = 'UPDATE' AND OLD.status = 'published' THEN
            RAISE EXCEPTION 'form % is published and immutable', OLD.id USING ERRCODE = 'check_violation';
        END IF;
        IF TG_OP = 'UPDATE' AND NEW.status = 'published'
           AND EXISTS (SELECT 1 FROM form_items WHERE form_id = NEW.id AND snapshot IS NULL) THEN
            RAISE EXCEPTION 'form % has items without a snapshot', NEW.id USING ERRCODE = 'check_violation';
        END IF;
        RETURN CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
    END IF;
    -- form_items
    IF EXISTS (SELECT 1 FROM forms
               WHERE id = CASE WHEN TG_OP = 'INSERT' THEN NEW.form_id ELSE OLD.form_id END
                 AND status = 'published') THEN
        RAISE EXCEPTION 'items of a published form are immutable' USING ERRCODE = 'check_violation';
    END IF;
    RETURN CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
END $$;

CREATE TRIGGER forms_immutable BEFORE UPDATE OR DELETE ON forms
    FOR EACH ROW EXECUTE FUNCTION forbid_published_form_change();
CREATE TRIGGER form_items_immutable BEFORE INSERT OR UPDATE OR DELETE ON form_items
    FOR EACH ROW EXECUTE FUNCTION forbid_published_form_change();

-- Sittings may only reference published forms.
CREATE FUNCTION require_published_form() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM forms WHERE id = NEW.form_id AND status = 'published') THEN
        RAISE EXCEPTION 'sitting form % is not published', NEW.form_id USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END $$;

CREATE TRIGGER sittings_published_form BEFORE INSERT OR UPDATE OF form_id ON sittings
    FOR EACH ROW EXECUTE FUNCTION require_published_form();
