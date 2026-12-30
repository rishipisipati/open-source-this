-- 0001: authentication (users + server-side sessions). Domain tables go in 0002_*.sql and later.
-- Every index states the query it serves.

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
-- Hourly purge of expired sessions scans by expiry.
CREATE INDEX sessions_expires_at_idx ON sessions (expires_at);
-- FK cascade on user delete and "sign out everywhere" look up by user.
CREATE INDEX sessions_user_id_idx ON sessions (user_id);
