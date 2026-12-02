-- Split from handoff/arch/schema.sql (migrate: 0003_requests). Do not edit; add a new migration instead.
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
