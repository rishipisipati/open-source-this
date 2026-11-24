-- Ullage schema, Postgres 16. Migration 0001_init (copied from handoff/arch/schema.sql; BEGIN/COMMIT removed because sqlx wraps each migration in a transaction).
-- Units: gallons = integer, prices = bigint micro-dollars per gallon (*_micros),
-- totals = bigint cents (*_cents), durations = integer minutes, distances = integer metres.
-- All timestamps are timestamptz (UTC in the API). Domain "now" = sim_clock.now_at, never now().


CREATE EXTENSION IF NOT EXISTS btree_gist; -- needed for the no-overlap exclusion constraint on loads

-- ---------------------------------------------------------------- auth
CREATE TABLE users (
    id            bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    email         text        NOT NULL CHECK (email = lower(email) AND position('@' in email) > 1),
    name          text        NOT NULL CHECK (length(name) BETWEEN 1 AND 120),
    password_hash text        NOT NULL CHECK (password_hash LIKE '$argon2id$%'),
    created_at    timestamptz NOT NULL DEFAULT now()
);
-- Login looks users up by email; also enforces one account per email.
CREATE UNIQUE INDEX users_email_uq ON users (email);

CREATE TABLE sessions (
    token_hash   bytea       PRIMARY KEY CHECK (length(token_hash) = 32), -- sha256 of the cookie token; raw token never stored
    user_id      bigint      NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    created_at   timestamptz NOT NULL DEFAULT now(),
    last_seen_at timestamptz NOT NULL DEFAULT now(),
    expires_at   timestamptz NOT NULL,
    user_agent   text,
    CHECK (expires_at > created_at)
);
-- Periodic purge of expired sessions scans by expiry.
CREATE INDEX sessions_expires_at_idx ON sessions (expires_at);
-- FK cascade on user delete and "sign out everywhere" look up by user.
CREATE INDEX sessions_user_id_idx ON sessions (user_id);

-- ---------------------------------------------------------------- simulation + settings (single rows)
CREATE TABLE sim_clock (
    id         smallint    PRIMARY KEY DEFAULT 1 CHECK (id = 1),
    now_at     timestamptz NOT NULL CHECK (date_part('minute', now_at AT TIME ZONE 'UTC') = 0), -- steps are whole hours
    seed       bigint      NOT NULL,
    step_count integer     NOT NULL DEFAULT 0 CHECK (step_count >= 0),
    last_step  jsonb,      -- StepLog of the most recent step, null after reset
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE plan_settings (
    id                          smallint PRIMARY KEY DEFAULT 1 CHECK (id = 1),
    road_factor_milli           integer  NOT NULL DEFAULT 1250 CHECK (road_factor_milli BETWEEN 1000 AND 3000),
    freight_micros_per_gal_km   bigint   NOT NULL CHECK (freight_micros_per_gal_km >= 0),
    avg_speed_kmh               integer  NOT NULL DEFAULT 60 CHECK (avg_speed_kmh BETWEEN 10 AND 120),
    load_minutes                integer  NOT NULL DEFAULT 30 CHECK (load_minutes >= 0),
    unload_minutes              integer  NOT NULL DEFAULT 45 CHECK (unload_minutes >= 0),
    legal_max_duty_minutes      integer  NOT NULL DEFAULT 840 CHECK (legal_max_duty_minutes > 0),
    runout_amber_margin_minutes integer  NOT NULL DEFAULT 120 CHECK (runout_amber_margin_minutes >= 0),
    inventory_red_minutes       integer  NOT NULL DEFAULT 720 CHECK (inventory_red_minutes >= 0),
    shift_amber_pct             integer  NOT NULL DEFAULT 85 CHECK (shift_amber_pct BETWEEN 1 AND 100),
    landed_amber_delta_micros   bigint   NOT NULL DEFAULT 10000 CHECK (landed_amber_delta_micros >= 0),
    plan_window_start_hour_utc  integer  NOT NULL DEFAULT 4 CHECK (plan_window_start_hour_utc BETWEEN 0 AND 23)
);

-- ---------------------------------------------------------------- reference data
CREATE TABLE products (
    id                 bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    code               text   NOT NULL UNIQUE CHECK (code IN ('regular', 'premium', 'diesel')),
    name               text   NOT NULL,
    tax_micros_per_gal bigint NOT NULL CHECK (tax_micros_per_gal >= 0)
);

CREATE TABLE sites (
    id   bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    code text          NOT NULL UNIQUE,
    name text          NOT NULL,
    city text          NOT NULL,
    lat  numeric(9, 6) NOT NULL CHECK (lat BETWEEN -90 AND 90),   -- coordinates, not money: numeric is fine
    lon  numeric(9, 6) NOT NULL CHECK (lon BETWEEN -180 AND 180)
);

CREATE TABLE tanks (
    id              bigint  GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    site_id         bigint  NOT NULL REFERENCES sites (id),
    product_id      bigint  NOT NULL REFERENCES products (id),
    capacity_gal    integer NOT NULL CHECK (capacity_gal > 0),     -- usable (safe-fill) capacity
    safety_gal      integer NOT NULL CHECK (safety_gal >= 0),
    target_drop_gal integer NOT NULL CHECK (target_drop_gal > 0),  -- reorder window opens when ullage >= this
    CHECK (safety_gal < capacity_gal),
    CHECK (target_drop_gal <= capacity_gal - safety_gal),
    UNIQUE (site_id, product_id),          -- one tank per product per site; also serves site -> tanks lookups
    UNIQUE (id, site_id, product_id)       -- target for composite FKs from load_compartments
);
-- FK on product_id and "all tanks of product X" inventory filter.
CREATE INDEX tanks_product_id_idx ON tanks (product_id);

-- Hourly-of-day sales forecast per tank (24 rows per tank); the projection integrates these.
CREATE TABLE tank_sales_rates (
    tank_id      bigint  NOT NULL REFERENCES tanks (id) ON DELETE CASCADE,
    hour_of_day  smallint NOT NULL CHECK (hour_of_day BETWEEN 0 AND 23),
    gal_per_hour integer NOT NULL CHECK (gal_per_hour >= 0),
    PRIMARY KEY (tank_id, hour_of_day)
);

CREATE TABLE tank_readings (
    tank_id bigint      NOT NULL REFERENCES tanks (id) ON DELETE CASCADE,
    read_at timestamptz NOT NULL,
    gallons integer     NOT NULL CHECK (gallons >= 0),
    source  text        NOT NULL CHECK (source IN ('seed', 'sim', 'delivery', 'manual')),
    PRIMARY KEY (tank_id, read_at)         -- "latest reading" and 48 h history are range scans on this key
);

CREATE TABLE terminals (
    id   bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    code text          NOT NULL UNIQUE,
    name text          NOT NULL,
    city text          NOT NULL,
    lat  numeric(9, 6) NOT NULL CHECK (lat BETWEEN -90 AND 90),
    lon  numeric(9, 6) NOT NULL CHECK (lon BETWEEN -180 AND 180)
);

CREATE TABLE suppliers (
    id   bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name text NOT NULL UNIQUE
);

-- Supplier allocation of a product at a terminal for a period.
CREATE TABLE contracts (
    id             bigint  GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    supplier_id    bigint  NOT NULL REFERENCES suppliers (id),
    terminal_id    bigint  NOT NULL REFERENCES terminals (id),
    product_id     bigint  NOT NULL REFERENCES products (id),
    period_start   date    NOT NULL,
    period_end     date    NOT NULL,
    allocation_gal integer NOT NULL CHECK (allocation_gal >= 0),
    CHECK (period_end >= period_start),
    -- no two contracts for the same supplier/terminal/product may overlap in time
    EXCLUDE USING gist (supplier_id WITH =, terminal_id WITH =, product_id WITH =,
                        daterange(period_start, period_end, '[]') WITH &&)
);
-- Best buy resolves "the contract for (terminal, product)" per supplier; Terminals tab lists by terminal.
CREATE INDEX contracts_terminal_product_idx ON contracts (terminal_id, product_id);

CREATE TABLE rack_prices (
    id           bigint      GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    terminal_id  bigint      NOT NULL REFERENCES terminals (id),
    supplier_id  bigint      NOT NULL REFERENCES suppliers (id),
    product_id   bigint      NOT NULL REFERENCES products (id),
    price_date   date        NOT NULL,
    price_micros bigint      NOT NULL CHECK (price_micros > 0 AND price_micros % 100 = 0), -- 4-decimal $/gal
    updated_at   timestamptz NOT NULL DEFAULT now(),
    UNIQUE (terminal_id, supplier_id, product_id, price_date)
);
-- Best buy (today, product) and 7-day history (product, date range) both filter product + date.
CREATE INDEX rack_prices_product_date_idx ON rack_prices (product_id, price_date);

CREATE TABLE trucks (
    id   bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    code text NOT NULL UNIQUE CHECK (code ~ '^T-[0-9]{2,}$')
);

CREATE TABLE truck_compartments (
    truck_id     bigint   NOT NULL REFERENCES trucks (id) ON DELETE CASCADE,
    position     smallint NOT NULL CHECK (position BETWEEN 1 AND 8),
    capacity_gal integer  NOT NULL CHECK (capacity_gal BETWEEN 1 AND 5000),
    PRIMARY KEY (truck_id, position)
);

CREATE TABLE drivers (
    id   bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name text NOT NULL
);

-- A driver on a truck for a duty window (lane shading + shift-hours check).
CREATE TABLE shifts (
    id            bigint      GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    truck_id      bigint      NOT NULL REFERENCES trucks (id),
    driver_id     bigint      NOT NULL REFERENCES drivers (id),
    starts_at     timestamptz NOT NULL,
    ends_at       timestamptz NOT NULL,
    limit_minutes integer     NOT NULL CHECK (limit_minutes > 0),
    CHECK (ends_at > starts_at),
    -- a truck cannot have two overlapping shifts; the gist index also serves "shift covering time t"
    EXCLUDE USING gist (truck_id WITH =, tstzrange(starts_at, ends_at) WITH &&),
    -- a driver cannot work two trucks at once
    EXCLUDE USING gist (driver_id WITH =, tstzrange(starts_at, ends_at) WITH &&)
);

-- ---------------------------------------------------------------- loads
CREATE SEQUENCE load_number_seq START 1001; -- display code L-<number>

CREATE TABLE loads (
    id             bigint      GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    number         integer     NOT NULL UNIQUE DEFAULT nextval('load_number_seq'),
    status         text        NOT NULL DEFAULT 'planned'
                               CHECK (status IN ('planned', 'dispatched', 'loaded', 'delivered')),
    version        integer     NOT NULL DEFAULT 1 CHECK (version >= 1),
    product_id     bigint      NOT NULL REFERENCES products (id),
    terminal_id    bigint      NOT NULL REFERENCES terminals (id),
    supplier_id    bigint      NOT NULL REFERENCES suppliers (id),
    contract_id    bigint      REFERENCES contracts (id),            -- resolved by the API at create/patch
    truck_id       bigint      REFERENCES trucks (id),
    start_at       timestamptz,
    end_at         timestamptz,                                      -- computed trip end (API), stored for overlap checks
    gallons        integer     NOT NULL CHECK (gallons > 0),         -- denormalised sum of load_compartments, kept by the API
    -- price snapshot (recomputed while planned, frozen from dispatched on)
    rack_micros    bigint      NOT NULL CHECK (rack_micros >= 0),
    freight_micros bigint      NOT NULL CHECK (freight_micros >= 0),
    tax_micros     bigint      NOT NULL CHECK (tax_micros >= 0),
    landed_micros  bigint      NOT NULL CHECK (landed_micros = rack_micros + freight_micros + tax_micros),
    total_cents    bigint      NOT NULL CHECK (total_cents >= 0),
    check_status   text        CHECK (check_status IN ('green', 'amber', 'red')),
    created_by     bigint      REFERENCES users (id),
    created_at     timestamptz NOT NULL,                             -- sim time
    updated_at     timestamptz NOT NULL DEFAULT now(),
    CHECK ((truck_id IS NULL) = (start_at IS NULL) AND (start_at IS NULL) = (end_at IS NULL)),
    CHECK (end_at IS NULL OR end_at > start_at),
    CHECK (start_at IS NULL OR date_part('minute', start_at AT TIME ZONE 'UTC')::int % 15 = 0), -- 15-min snap
    CHECK (status = 'planned' OR truck_id IS NOT NULL),             -- only planned loads may be unassigned
    UNIQUE (id, product_id),                                         -- target for composite FK from load_compartments
    -- two loads may not occupy the same truck at the same time; also serves lane lookups by truck + time
    EXCLUDE USING gist (truck_id WITH =, tstzrange(start_at, end_at) WITH &&) WHERE (truck_id IS NOT NULL)
);
-- Loads screen filters by status and orders by start (newest first) with keyset pagination on (start_at, id).
CREATE INDEX loads_status_start_idx ON loads (status, start_at DESC, id DESC);
-- Dispatch tray: unassigned planned loads only (small partial index).
CREATE INDEX loads_unassigned_idx ON loads (id) WHERE truck_id IS NULL;
-- Allocation remaining = allocation - sum(gallons) per contract.
CREATE INDEX loads_contract_id_idx ON loads (contract_id) WHERE contract_id IS NOT NULL;

-- Drop stops of a load (1 or 2 sites, in visit order).
CREATE TABLE load_drops (
    id      bigint   GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    load_id bigint   NOT NULL REFERENCES loads (id) ON DELETE CASCADE,
    seq     smallint NOT NULL CHECK (seq IN (1, 2)),
    site_id bigint   NOT NULL REFERENCES sites (id),
    UNIQUE (load_id, seq),          -- ordered stops; also serves load -> drops lookup
    UNIQUE (load_id, site_id),      -- a site appears once per load
    UNIQUE (id, site_id)            -- target for composite FK from load_compartments
);
-- "Is this tank already covered by a load?" (suggest, inventory) joins drops by site.
CREATE INDEX load_drops_site_id_idx ON load_drops (site_id);

-- Compartment split: which truck compartment position carries how many gallons to which tank.
-- Position (not a truck_compartments FK) so unassigned loads keep their split; fit is checked by evaluate.
CREATE TABLE load_compartments (
    load_id    bigint   NOT NULL,
    position   smallint NOT NULL CHECK (position BETWEEN 1 AND 8),
    drop_id    bigint   NOT NULL,
    site_id    bigint   NOT NULL,
    tank_id    bigint   NOT NULL,
    product_id bigint   NOT NULL,
    gallons    integer  NOT NULL CHECK (gallons BETWEEN 1 AND 5000),
    PRIMARY KEY (load_id, position),
    FOREIGN KEY (load_id) REFERENCES loads (id) ON DELETE CASCADE,
    FOREIGN KEY (load_id, product_id) REFERENCES loads (id, product_id) ON UPDATE CASCADE, -- tank product = load product
    FOREIGN KEY (drop_id, site_id) REFERENCES load_drops (id, site_id) ON DELETE CASCADE, -- tank sits at its drop's site
    FOREIGN KEY (tank_id, site_id, product_id) REFERENCES tanks (id, site_id, product_id)
);
-- FK on drop_id (cascade from load_drops).
CREATE INDEX load_compartments_drop_id_idx ON load_compartments (drop_id);
-- Projections add in-flight deliveries per tank; FK on tank_id.
CREATE INDEX load_compartments_tank_id_idx ON load_compartments (tank_id);

-- Append-only status history (Loads drawer timeline).
CREATE TABLE load_events (
    id          bigint      GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    load_id     bigint      NOT NULL REFERENCES loads (id) ON DELETE CASCADE,
    from_status text        CHECK (from_status IN ('planned', 'dispatched', 'loaded', 'delivered')),
    to_status   text        NOT NULL CHECK (to_status IN ('planned', 'dispatched', 'loaded', 'delivered')),
    at          timestamptz NOT NULL,      -- sim time of the transition
    user_id     bigint      REFERENCES users (id), -- null = simulator
    CHECK (from_status IS DISTINCT FROM to_status)
);
-- Timeline for one load in order.
CREATE INDEX load_events_load_at_idx ON load_events (load_id, at);

