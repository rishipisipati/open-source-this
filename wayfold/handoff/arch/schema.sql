-- Wayfold domain schema: content for api/migrations/0002_domain.sql (0001_auth.sql owns users/sessions).
-- Conventions: ids bigint identity; money integer cents; ratings integer tenths; times integer minutes from
-- midnight; distances integer metres; lat/lon double precision (WGS84). Domain rules that span rows (stay must be
-- kind 'stay', <= 6 members, layout length = trip.days) are enforced in api/src/domain and return 422/409.

-- Seed geometry for GET /api/map, projected to local metres (x east, y south from the NW origin).
CREATE TABLE districts (
    id       bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name     text   NOT NULL CHECK (length(name) BETWEEN 1 AND 60),
    polygon  jsonb  NOT NULL CHECK (jsonb_typeof(polygon) = 'array'),   -- [[x,y],...]
    label_x  integer NOT NULL,
    label_y  integer NOT NULL
);
-- Reason: district names are shown in Selects and must not be ambiguous.
CREATE UNIQUE INDEX districts_name_uq ON districts (lower(name));

CREATE TABLE map_features (
    id        bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    kind      text   NOT NULL CHECK (kind IN ('coast', 'road', 'park', 'water_label')),
    class     text   CHECK (class IS NULL OR class IN ('main', 'minor')),
    name      text,
    geometry  jsonb  NOT NULL CHECK (jsonb_typeof(geometry) = 'array'),  -- ring, polyline or [x,y]
    CHECK ((kind = 'road') = (class IS NOT NULL))
);
-- No index: < 100 rows, always read whole (GET /api/map is a full scan by design, cached for an hour).

CREATE TABLE places (
    id                  bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name                text     NOT NULL CHECK (length(name) BETWEEN 1 AND 120),
    kind                text     NOT NULL CHECK (kind IN ('stay', 'sight', 'food', 'activity', 'night')),
    district_id         bigint   NOT NULL REFERENCES districts (id),
    lat                 double precision NOT NULL CHECK (lat BETWEEN 40.05 AND 40.25),
    lon                 double precision NOT NULL CHECK (lon BETWEEN -70.2 AND -69.9),
    tags                text[]   NOT NULL DEFAULT '{}' CHECK (
                            cardinality(tags) <= 5
                            AND tags <@ ARRAY['art','history','food','coffee','nature','beach','nightlife','music',
                                              'family','shopping','design','views','wellness','markets',
                                              'architecture','local']::text[]),
    price_level         smallint NOT NULL CHECK (price_level BETWEEN 0 AND 4),
    typical_cost_cents  integer  NOT NULL CHECK (typical_cost_cents BETWEEN 0 AND 10000000),
    duration_min        smallint NOT NULL CHECK (duration_min BETWEEN 15 AND 600),
    rating_tenths       smallint NOT NULL CHECK (rating_tenths BETWEEN 0 AND 50),
    created_at          timestamptz NOT NULL DEFAULT now(),
    updated_at          timestamptz NOT NULL DEFAULT now()
);
-- Reason: catalog names must be unique so staff and travelers can tell places apart (409 on create/patch).
CREATE UNIQUE INDEX places_name_uq ON places (lower(name));
-- Reason: FK lookups + the district filter on GET /places and /rank.
CREATE INDEX places_district_idx ON places (district_id);
-- Reason: "any of these tags" filter (tags && $1) on GET /places and /rank once the catalog grows past ~10k.
CREATE INDEX places_tags_gin ON places USING gin (tags);
-- Reason: stay picker on Party (kind = 'stay', ordered by name) without scanning the whole catalog.
CREATE INDEX places_stays_idx ON places (lower(name)) WHERE kind = 'stay';

-- Weekly hours: weekday 0 = Monday. 0..2 ranges per day; no row for a weekday = closed. PATCH replaces all rows.
CREATE TABLE place_hours (
    place_id   bigint   NOT NULL REFERENCES places (id) ON DELETE CASCADE,
    weekday    smallint NOT NULL CHECK (weekday BETWEEN 0 AND 6),
    seq        smallint NOT NULL CHECK (seq IN (0, 1)),
    open_min   smallint NOT NULL CHECK (open_min BETWEEN 0 AND 1439),
    close_min  smallint NOT NULL CHECK (close_min BETWEEN 1 AND 1800),   -- > 1440 = after midnight
    CHECK (close_min > open_min),
    PRIMARY KEY (place_id, weekday, seq)   -- Reason: loads hours per place in order; also the FK index.
);

CREATE TABLE trips (
    id                  bigint   GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    owner_id            bigint   NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    title               text     NOT NULL CHECK (length(title) BETWEEN 1 AND 80),
    start_date          date     NOT NULL,
    days                smallint NOT NULL CHECK (days BETWEEN 1 AND 7),
    daily_budget_cents  integer  NOT NULL CHECK (daily_budget_cents BETWEEN 0 AND 10000000),
    pace                text     NOT NULL CHECK (pace IN ('relaxed', 'balanced', 'packed')),
    mode                text     NOT NULL CHECK (mode IN ('walk', 'transit')),
    stay_place_id       bigint   REFERENCES places (id) ON DELETE SET NULL,
    plan_version        integer  NOT NULL DEFAULT 1 CHECK (plan_version >= 1),
    plan_saved_at       timestamptz,
    conflict_count      integer  CHECK (conflict_count IS NULL OR conflict_count >= 0),  -- NULL = not checked
    created_at          timestamptz NOT NULL DEFAULT now(),
    updated_at          timestamptz NOT NULL DEFAULT now()
);
-- Reason: GET /trips lists the owner's trips newest-edited first.
CREATE INDEX trips_owner_updated_idx ON trips (owner_id, updated_at DESC);
-- Reason: FK index so deleting a stay place (ON DELETE SET NULL) does not scan trips.
CREATE INDEX trips_stay_idx ON trips (stay_place_id) WHERE stay_place_id IS NOT NULL;

CREATE TABLE trip_members (
    id                  bigint   GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    trip_id             bigint   NOT NULL REFERENCES trips (id) ON DELETE CASCADE,
    name                text     NOT NULL CHECK (length(name) BETWEEN 1 AND 40),
    color_index         smallint NOT NULL CHECK (color_index BETWEEN 1 AND 6),
    earliest_start_min  smallint NOT NULL DEFAULT 540 CHECK (earliest_start_min BETWEEN 0 AND 1439),
    max_walk_m          integer  NOT NULL DEFAULT 8000 CHECK (max_walk_m BETWEEN 1000 AND 30000),
    created_at          timestamptz NOT NULL DEFAULT now()
);
-- Reason: load a trip's party (ORDER BY id) for every getTrip/evaluate/solve/rank; also the FK index.
CREATE INDEX trip_members_trip_idx ON trip_members (trip_id, id);

-- Only non-zero weights are stored; absent = 0. PATCH interests upserts weight 1..3 and deletes on 0.
CREATE TABLE member_interests (
    member_id  bigint   NOT NULL REFERENCES trip_members (id) ON DELETE CASCADE,
    tag        text     NOT NULL CHECK (tag IN ('art','history','food','coffee','nature','beach','nightlife','music',
                                                'family','shopping','design','views','wellness','markets',
                                                'architecture','local')),
    weight     smallint NOT NULL CHECK (weight BETWEEN 1 AND 3),
    PRIMARY KEY (member_id, tag)   -- Reason: one weight per tag; loads a member's interests; FK index.
);

-- The SAVED plan. Draft layouts never touch this table (they live in the browser until PUT /plan).
-- PUT /plan: in one transaction UPDATE trips SET plan_version = plan_version + 1 WHERE id = $1 AND
-- plan_version = $2 (0 rows -> 409), DELETE FROM trip_stops WHERE trip_id = $1, bulk INSERT via UNNEST.
CREATE TABLE trip_stops (
    trip_id           bigint   NOT NULL REFERENCES trips (id) ON DELETE CASCADE,
    day_index         smallint NOT NULL CHECK (day_index BETWEEN 0 AND 6),
    position          smallint NOT NULL CHECK (position BETWEEN 0 AND 11),
    place_id          bigint   NOT NULL REFERENCES places (id) ON DELETE CASCADE,
    pinned_start_min  smallint CHECK (pinned_start_min IS NULL OR pinned_start_min BETWEEN 0 AND 1439),
    PRIMARY KEY (trip_id, day_index, position)   -- Reason: plan load in day/position order; FK index on trip_id.
);
-- Reason: a place appears at most once per plan (domain rule, enforced here as well).
CREATE UNIQUE INDEX trip_stops_place_uq ON trip_stops (trip_id, place_id);
-- Reason: FK index for DELETE /places/{id}: find affected trips (bump plan_version) and cascade without a scan.
CREATE INDEX trip_stops_place_idx ON trip_stops (place_id);
