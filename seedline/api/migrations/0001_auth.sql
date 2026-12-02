-- Split from handoff/arch/schema.sql (migrate: 0001_auth). Do not edit; add a new migration instead.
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
