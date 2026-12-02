-- Split from handoff/arch/schema.sql (migrate: 0002_catalog). Do not edit; add a new migration instead.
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
