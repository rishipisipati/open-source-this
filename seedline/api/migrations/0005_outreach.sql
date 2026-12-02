-- Split from handoff/arch/schema.sql (migrate: 0005_outreach). Do not edit; add a new migration instead.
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
