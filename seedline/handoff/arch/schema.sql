-- Seedline schema, Postgres 16.
-- Use as sqlx migrations by splitting at the `-- migrate:` markers into
--   migrations/0001_auth.sql, 0002_catalog.sql, 0003_requests.sql, 0004_rules.sql, 0005_outreach.sql, 0006_views.sql
-- (or ship the whole file as 0001_init.sql; order is already dependency-safe).
--
-- Conventions
-- * Money: bigint cents. Rates/ROI: integer basis points (10000 = 100% / 1.00x).
-- * Enumerations: text + CHECK (no PG enums: painless to extend, sqlx maps to String/serde enums).
-- * Clocks: every domain `*_at` column that the API exposes is SIM time, written by Rust from SimClock
--   (sim_state.epoch + current_day). No DB `now()` defaults on those. Only users/sessions use wall clock.
-- * Rules DSL JSON is validated by typed serde structs in Rust before write; CHECKs here are backstops.

-- migrate: 0001_auth ---------------------------------------------------------------------------

CREATE TABLE users (
    id            bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    email         text NOT NULL CHECK (email = lower(email) AND length(email) BETWEEN 3 AND 254 AND position('@' IN email) > 1),
    password_hash text NOT NULL CHECK (password_hash LIKE '$argon2id$%'),
    display_name  text NOT NULL CHECK (length(display_name) BETWEEN 1 AND 80),
    created_at    timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT users_email_key UNIQUE (email)              -- index: login lookup by (lowercased) email
);

CREATE TABLE sessions (
    id                  bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    token_hash          bytea NOT NULL CHECK (octet_length(token_hash) = 32),  -- SHA-256 of the 256-bit cookie token
    user_id             bigint NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_at          timestamptz NOT NULL DEFAULT now(),
    last_seen_at        timestamptz NOT NULL DEFAULT now(),
    expires_at          timestamptz NOT NULL,              -- sliding idle expiry (7 d), bumped on refresh
    absolute_expires_at timestamptz NOT NULL,              -- hard cap (30 d), never extended
    user_agent          text CHECK (length(user_agent) <= 512),
    CHECK (expires_at <= absolute_expires_at),
    CONSTRAINT sessions_token_hash_key UNIQUE (token_hash) -- index: per-request session lookup by hash
);
CREATE INDEX sessions_user_id_idx ON sessions (user_id);      -- index: FK cascade on user delete
CREATE INDEX sessions_expires_at_idx ON sessions (expires_at); -- index: hourly purge of expired sessions

CREATE TABLE sim_state (
    id          smallint PRIMARY KEY DEFAULT 1 CHECK (id = 1),  -- singleton row; advance locks it FOR UPDATE NOWAIT
    seed        bigint NOT NULL,
    epoch       timestamptz NOT NULL CHECK (epoch = date_trunc('day', epoch)),  -- sim day 0, 00:00 UTC
    current_day integer NOT NULL DEFAULT 0 CHECK (current_day BETWEEN 0 AND 36500),
    shop_name   text NOT NULL CHECK (length(shop_name) BETWEEN 1 AND 80),
    updated_at  timestamptz NOT NULL DEFAULT now()
);

-- migrate: 0002_catalog ------------------------------------------------------------------------

CREATE TABLE products (
    id             bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    sku            text NOT NULL CHECK (sku ~ '^[A-Z0-9-]{2,32}$'),
    name           text NOT NULL CHECK (length(name) BETWEEN 1 AND 120),
    category       text NOT NULL CHECK (category ~ '^[a-z0-9-]{1,40}$'),
    price_cents    bigint NOT NULL CHECK (price_cents > 0),
    cogs_cents     bigint NOT NULL CHECK (cogs_cents >= 0),
    shipping_cents bigint NOT NULL CHECK (shipping_cents >= 0),   -- flat sample shipping cost
    commission_bps integer NOT NULL CHECK (commission_bps BETWEEN 0 AND 10000),
    sample_stock   integer NOT NULL CHECK (sample_stock >= 0),    -- decremented on approve, restored on revert
    CONSTRAINT products_sku_key UNIQUE (sku)                       -- index: seed idempotency / adapter lookups by sku
);

CREATE TABLE creators (
    id               bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    handle           text NOT NULL CHECK (handle ~ '^[a-z0-9._]{2,32}$'),
    display_name     text NOT NULL CHECK (length(display_name) BETWEEN 1 AND 80),
    followers        bigint NOT NULL CHECK (followers >= 0),
    avg_views        bigint NOT NULL CHECK (avg_views >= 0),
    categories       text[] NOT NULL DEFAULT '{}' CHECK (cardinality(categories) <= 10),
    tier             text GENERATED ALWAYS AS (
                         CASE WHEN followers < 10000 THEN 'nano'
                              WHEN followers < 100000 THEN 'micro'
                              WHEN followers < 500000 THEN 'mid'
                              ELSE 'macro' END) STORED,
    stage            text NOT NULL DEFAULT 'prospect' CHECK (stage IN ('prospect','invited','accepted','sample_requested',
                         'sample_approved','shipped','posted','selling','declined','rejected','ghosted')),
    tags             text[] NOT NULL DEFAULT '{}' CHECK (cardinality(tags) <= 20),
    notes            text NOT NULL DEFAULT '' CHECK (length(notes) <= 4000),
    last_activity_at timestamptz,
    CONSTRAINT creators_handle_key UNIQUE (handle)                   -- index: handle lookups, `q` prefix search
);
CREATE INDEX creators_tier_stage_idx ON creators (tier, stage);       -- index: CRM + audience filters by tier/stage
CREATE INDEX creators_categories_gin ON creators USING gin (categories); -- index: category filter (categories && $1)

CREATE TABLE creator_stage_events (
    id            bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    creator_id    bigint NOT NULL REFERENCES creators (id) ON DELETE CASCADE,
    stage         text NOT NULL CHECK (stage IN ('prospect','invited','accepted','sample_requested','sample_approved',
                      'shipped','posted','selling','declined','rejected','ghosted')),
    at            timestamptz NOT NULL,
    actor_user_id bigint REFERENCES users (id) ON DELETE SET NULL,
    actor_label   text NOT NULL CHECK (length(actor_label) BETWEEN 1 AND 80)  -- 'Demo Admin', 'Simulator', campaign name
);
CREATE INDEX creator_stage_events_creator_at_idx ON creator_stage_events (creator_id, at); -- index: drawer timeline + funnel

-- migrate: 0003_requests -----------------------------------------------------------------------

CREATE TABLE sample_requests (
    id                       bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    creator_id               bigint NOT NULL REFERENCES creators (id),
    product_id               bigint NOT NULL REFERENCES products (id),
    requested_at             timestamptz NOT NULL,
    status                   text NOT NULL DEFAULT 'pending' CHECK (status IN ('pending','approved','rejected','shipped')),
    -- Snapshot frozen at request time. Rules and replay read ONLY these (typed columns, not JSON).
    snap_followers           bigint  NOT NULL CHECK (snap_followers >= 0),
    snap_avg_views           bigint  NOT NULL CHECK (snap_avg_views >= 0),
    snap_gmv_30d_cents       bigint  NOT NULL CHECK (snap_gmv_30d_cents >= 0),
    snap_posting_rate_bps    integer CHECK (snap_posting_rate_bps BETWEEN 0 AND 10000),  -- null = no closed samples
    snap_open_samples        integer NOT NULL CHECK (snap_open_samples >= 0),
    snap_category_match      boolean NOT NULL,
    snap_est_roi_bps         integer CHECK (snap_est_roi_bps >= 0),                     -- null = no history
    snap_product_price_cents bigint  NOT NULL CHECK (snap_product_price_cents > 0),
    snap_product_stock       integer NOT NULL CHECK (snap_product_stock >= 0),
    cogs_cents               bigint  NOT NULL CHECK (cogs_cents >= 0),       -- product COGS at request time
    shipping_cents           bigint  NOT NULL CHECK (shipping_cents >= 0),   -- product shipping at request time
    -- Arrival evaluation (live version at request time); replay does not use it, the inbox shows it as history.
    arrival_rule_version     integer,
    arrival_action           text CHECK (arrival_action IN ('auto_approve','auto_reject','send_to_review')),
    -- Decision
    decided_at               timestamptz,
    decided_by_user_id       bigint REFERENCES users (id),
    decided_by_rule_version  integer,
    verdict_trace            jsonb CHECK (verdict_trace IS NULL OR jsonb_typeof(verdict_trace) = 'object'),  -- Verdict at decision
    shipped_at               timestamptz,
    CHECK ((status = 'pending') = (decided_at IS NULL)),
    CHECK (decided_by_user_id IS NULL OR decided_by_rule_version IS NULL),
    CHECK (status = 'pending' OR decided_by_user_id IS NOT NULL OR decided_by_rule_version IS NOT NULL),
    CHECK ((status = 'shipped') = (shipped_at IS NOT NULL)),
    CHECK (shipped_at IS NULL OR shipped_at >= decided_at),
    CHECK (decided_at IS NULL OR decided_at >= requested_at)
);
CREATE INDEX sample_requests_inbox_idx ON sample_requests (status, requested_at DESC, id DESC); -- index: inbox keyset paging + pending count + sim picks approved to ship
CREATE INDEX sample_requests_requested_at_idx ON sample_requests (requested_at);              -- index: replay 90-day window scan, overview spend by day
CREATE INDEX sample_requests_creator_idx ON sample_requests (creator_id, requested_at);        -- index: drawer requests, open_samples, posting rate, est ROI
CREATE INDEX sample_requests_product_idx ON sample_requests (product_id);                     -- index: FK lookups, category filter join

CREATE TABLE videos (
    id                bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    creator_id        bigint NOT NULL REFERENCES creators (id),
    product_id        bigint NOT NULL REFERENCES products (id),
    sample_request_id bigint REFERENCES sample_requests (id),   -- null = organic video (no sample, never attributed)
    posted_at         timestamptz NOT NULL,
    views             bigint NOT NULL DEFAULT 0 CHECK (views >= 0),
    CONSTRAINT videos_id_creator_key UNIQUE (id, creator_id)     -- index: target of orders' composite FK (keeps creator_id honest)
);
CREATE INDEX videos_creator_idx ON videos (creator_id, posted_at); -- index: drawer videos tab, posted-rate per creator
CREATE INDEX videos_sample_request_idx ON videos (sample_request_id) WHERE sample_request_id IS NOT NULL; -- index: "sample posted?" checks, replay outcomes

CREATE TABLE orders (
    id                bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    video_id          bigint NOT NULL,
    creator_id        bigint NOT NULL,                            -- denormalized from video, enforced by composite FK
    product_id        bigint NOT NULL REFERENCES products (id),
    sample_request_id bigint REFERENCES sample_requests (id),     -- copied from video at insert
    ordered_at        timestamptz NOT NULL,
    qty               integer NOT NULL CHECK (qty > 0),
    gmv_cents         bigint NOT NULL CHECK (gmv_cents >= 0),
    commission_cents  bigint NOT NULL CHECK (commission_cents >= 0 AND commission_cents <= gmv_cents),
    attributed        boolean NOT NULL,  -- computed by Rust attribution at insert: sample shipped_at <= ordered_at < shipped_at + 30 d
    CHECK (NOT attributed OR sample_request_id IS NOT NULL),
    FOREIGN KEY (video_id, creator_id) REFERENCES videos (id, creator_id)
);
CREATE INDEX orders_creator_idx ON orders (creator_id, ordered_at DESC, id DESC);  -- index: creator orders tab keyset + per-creator GMV/ROI sums
CREATE INDEX orders_ordered_at_idx ON orders (ordered_at);                         -- index: overview GMV-by-day and 30-day KPIs
CREATE INDEX orders_video_idx ON orders (video_id);                                -- index: per-video order count/GMV in drawer
CREATE INDEX orders_sample_request_idx ON orders (sample_request_id) WHERE attributed; -- index: per-request realized GMV for replay outcomes

-- migrate: 0004_rules --------------------------------------------------------------------------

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

-- migrate: 0005_outreach -----------------------------------------------------------------------

CREATE TABLE campaigns (
    id                 bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name               text NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    status             text NOT NULL DEFAULT 'draft' CHECK (status IN ('draft','running','paused','done')),
    product_id         bigint NOT NULL REFERENCES products (id),
    audience           jsonb NOT NULL CHECK (jsonb_typeof(audience) = 'object'),  -- AudienceFilter, validated in Rust
    template           text NOT NULL CHECK (length(template) BETWEEN 1 AND 2000),
    daily_cap          integer NOT NULL CHECK (daily_cap BETWEEN 1 AND 500),
    created_by_user_id bigint NOT NULL REFERENCES users (id),
    created_at         timestamptz NOT NULL,
    updated_at         timestamptz NOT NULL,
    launched_at        timestamptz,
    CHECK (status = 'draft' OR launched_at IS NOT NULL)
);
-- (no extra index: campaigns are tens of rows)

CREATE TABLE outbox_messages (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    campaign_id bigint NOT NULL REFERENCES campaigns (id) ON DELETE CASCADE,
    creator_id  bigint NOT NULL REFERENCES creators (id),
    state       text NOT NULL DEFAULT 'queued' CHECK (state IN ('queued','sent','accepted','declined')),
    body        text CHECK (length(body) <= 4000),   -- rendered at send time (template edits while paused apply)
    queued_at   timestamptz NOT NULL,
    sent_at     timestamptz,
    resolved_at timestamptz,
    updated_at  timestamptz NOT NULL,
    CHECK ((state = 'queued') = (sent_at IS NULL)),
    CHECK ((state = 'queued') = (body IS NULL)),
    CHECK ((state IN ('accepted','declined')) = (resolved_at IS NOT NULL)),
    CONSTRAINT outbox_campaign_creator_key UNIQUE (campaign_id, creator_id)  -- index: one invite per creator per campaign; per-campaign counts
);
CREATE INDEX outbox_campaign_updated_idx ON outbox_messages (campaign_id, updated_at DESC, id DESC); -- index: outbox table keyset paging
CREATE INDEX outbox_queued_idx ON outbox_messages (campaign_id, id) WHERE state = 'queued';          -- index: sim picks next N queued under daily cap
CREATE INDEX outbox_creator_idx ON outbox_messages (creator_id);                                     -- index: audience exclusion of already-contacted creators

-- migrate: 0006_views --------------------------------------------------------------------------
-- Read-side metrics computed on read. sum(bigint) is numeric in PG: every sum is cast back to bigint (sqlx -> i64).
-- (data only changes on advance/decision; ~100k rows at 10x is a
-- few ms per aggregate). Escape hatch if p95 > 200 ms: refresh a creator_stats table inside the
-- advance transaction. sim_now = end of the current sim day.

CREATE VIEW sim_clock AS
SELECT epoch, current_day,
       epoch + make_interval(days => current_day + 1) AS sim_now   -- exclusive upper bound of "today"
FROM sim_state;

-- The ONE rounding rule, mirrored from Rust domain::money::ratio_bps (i128 there). Used by SQL only for
-- WHERE/ORDER BY on computed ROI in the CRM table; an integration test asserts Rust == SQL on seed data.
-- round half up: floor((2*num*10000 + den) / (2*den)); NULL when den = 0. Inputs are non-negative.
CREATE FUNCTION ratio_bps(num bigint, den bigint) RETURNS integer
    LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE
    RETURN CASE WHEN den = 0 THEN NULL ELSE ((2 * num * 10000 + den) / (2 * den))::integer END;

CREATE VIEW creator_metrics AS
SELECT c.id AS creator_id,
       COALESCE(o30.gmv, 0)                                             AS gmv_30d_cents,
       COALESCE(s.cogs, 0)                                              AS sample_cogs_cents,
       COALESCE(s.ship, 0)                                              AS shipping_cents,
       COALESCE(oa.comm, 0)                                             AS commission_cents,
       COALESCE(s.cogs, 0) + COALESCE(s.ship, 0) + COALESCE(oa.comm, 0) AS cost_cents,
       COALESCE(oa.gmv, 0)                                              AS attributed_gmv_cents,
       COALESCE(s.open_samples, 0)                                      AS open_samples,
       ratio_bps(COALESCE(s.closed_posted, 0), COALESCE(s.closed, 0))   AS posting_rate_bps,
       ratio_bps(COALESCE(oa.gmv, 0), COALESCE(s.cogs, 0) + COALESCE(s.ship, 0) + COALESCE(oa.comm, 0)) AS roi_bps
FROM creators c
CROSS JOIN sim_clock k
LEFT JOIN LATERAL (
    SELECT sum(o.gmv_cents)::bigint AS gmv FROM orders o
    WHERE o.creator_id = c.id AND o.ordered_at >= k.sim_now - interval '30 days' AND o.ordered_at < k.sim_now
) o30 ON true
LEFT JOIN LATERAL (
    SELECT sum(o.gmv_cents)::bigint AS gmv, sum(o.commission_cents)::bigint AS comm FROM orders o
    WHERE o.creator_id = c.id AND o.attributed
) oa ON true
LEFT JOIN LATERAL (
    SELECT sum(r.cogs_cents) FILTER (WHERE r.status = 'shipped')::bigint     AS cogs,
           sum(r.shipping_cents) FILTER (WHERE r.status = 'shipped')::bigint AS ship,
           count(*) FILTER (WHERE r.status = 'approved'
                            OR (r.status = 'shipped' AND r.shipped_at >= k.sim_now - interval '30 days' AND NOT p.posted)) AS open_samples,
           count(*) FILTER (WHERE r.status = 'shipped' AND (p.posted OR r.shipped_at < k.sim_now - interval '30 days')) AS closed,
           count(*) FILTER (WHERE r.status = 'shipped' AND p.posted)  AS closed_posted
    FROM sample_requests r
    CROSS JOIN LATERAL (SELECT EXISTS (SELECT 1 FROM videos v WHERE v.sample_request_id = r.id) AS posted) p
    WHERE r.creator_id = c.id
) s ON true;
-- Rust (domain::metrics) owns the definitions; this view is their SQL form and is covered by the same fixtures.
