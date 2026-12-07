-- Heisen schema (Postgres 16). Source of truth for the first sqlx migration.
-- Conventions: ids bigint identity (int for tiny tables); timestamps timestamptz (UTC);
-- durations *_ms; rates double precision in [0,1]; counts integer/bigint.
-- Scale target: ~500 users, ~1M results today; must stay boring at 10M.

CREATE EXTENSION IF NOT EXISTS citext;

-- ---------- identity ----------
CREATE TABLE users (
  id            bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  email         citext NOT NULL UNIQUE,              -- sign-in lookup (unique index doubles as the login index)
  display_name  text   NOT NULL,
  password_hash text   NOT NULL,                     -- argon2id PHC string
  created_at    timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE sessions (
  token_hash   bytea PRIMARY KEY,                    -- sha256(cookie value); PK = the per-request lookup
  user_id      bigint NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  created_at   timestamptz NOT NULL DEFAULT now(),
  last_seen_at timestamptz NOT NULL DEFAULT now(),   -- touched at most once per minute
  expires_at   timestamptz NOT NULL                  -- sliding: last_seen_at + 14d, hard cap created_at + 30d
);
-- purge job (hourly tokio interval) deletes expired sessions
CREATE INDEX sessions_expires_idx ON sessions (expires_at);

-- ---------- projects & CI auth ----------
CREATE TABLE projects (
  id         integer GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  slug       text NOT NULL UNIQUE CHECK (slug ~ '^[a-z0-9][a-z0-9-]{0,62}$'),  -- {p} in every path
  name       text NOT NULL,                          -- display, e.g. "acme/monorepo"
  created_at timestamptz NOT NULL DEFAULT now(),
  stats_computed_at timestamptz                      -- last successful recompute (NULL = never)
);

CREATE TABLE ingest_tokens (
  id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  project_id   integer NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  token_hash   bytea NOT NULL UNIQUE,                -- sha256(token); unique index = bearer lookup
  prefix       text  NOT NULL,                       -- "hsn_ab12" shown in UI
  created_by   bigint REFERENCES users(id) ON DELETE SET NULL,
  created_at   timestamptz NOT NULL DEFAULT now(),
  last_used_at timestamptz,
  revoked_at   timestamptz
);
CREATE INDEX ingest_tokens_project_idx ON ingest_tokens (project_id);  -- list tokens on project page

-- ---------- CI runs ----------
CREATE TABLE runs (
  id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,  -- monotonic ~ ingest order; used for ordering history
  project_id  integer NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  ci_run_id   text NOT NULL,                         -- X-Heisen-Run-Id
  sha         text NOT NULL CHECK (sha ~ '^[0-9a-f]{7,40}$'),
  branch      text NOT NULL,
  started_at  timestamptz NOT NULL,                  -- first attempt received_at
  updated_at  timestamptz NOT NULL,                  -- last upload
  attempts    smallint NOT NULL DEFAULT 1,           -- max attempt seen
  status      text NOT NULL CHECK (status IN ('pass','fail','pass_on_retry')),  -- of the latest attempt
  tests       integer NOT NULL DEFAULT 0,            -- distinct tests in latest attempt
  failures    integer NOT NULL DEFAULT 0,            -- failing tests in latest attempt
  retries     integer NOT NULL DEFAULT 0,            -- attempts - 1
  duration_ms bigint  NOT NULL DEFAULT 0,            -- sum of attempt durations
  UNIQUE (project_id, ci_run_id)                     -- retries/shards of one CI run land on the same row
);
-- Runs list + matrix columns ("last N runs") + recompute window scan
CREATE INDEX runs_project_started_idx ON runs (project_id, started_at DESC);
-- same-SHA evidence and broken "first failing commit" lookups
CREATE INDEX runs_project_sha_idx ON runs (project_id, sha);

CREATE TABLE run_attempts (
  run_id      bigint   NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
  attempt     smallint NOT NULL CHECK (attempt BETWEEN 1 AND 100),
  received_at timestamptz NOT NULL,
  duration_ms bigint  NOT NULL,                      -- X-Heisen-Duration-Ms, else sum of <testsuite time>
  tests       integer NOT NULL,
  failures    integer NOT NULL,
  skipped     integer NOT NULL,
  uploads     smallint NOT NULL DEFAULT 1,           -- sharded jobs append to the same attempt
  PRIMARY KEY (run_id, attempt)                      -- run drawer reads attempts of one run
);

-- ---------- tests ----------
CREATE TABLE test_cases (
  id            bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  project_id    integer NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  key_hash      bytea NOT NULL,                      -- sha256(suite || 0x00 || name)
  suite         text NOT NULL,                       -- testcase@classname, else testsuite@name
  name          text NOT NULL,
  owner         text CHECK (char_length(owner) <= 64),  -- free text: "maya", "team-payments"; NULL = unassigned
  first_seen_at timestamptz NOT NULL,
  last_seen_at  timestamptz NOT NULL,
  UNIQUE (project_id, key_hash)                      -- ingest upsert (resolve names -> ids in one UNNEST query)
);
CREATE INDEX test_cases_project_owner_idx ON test_cases (project_id, owner);  -- owner filter + facets

-- Normalized failure groups (numbers/hex/paths/timestamps stripped by engine::normalize)
CREATE TABLE failure_messages (
  id            bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  project_id    integer NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  hash          bytea NOT NULL,                      -- sha256(normalized)
  normalized    text  NOT NULL,                      -- "expected <num> got <num> at <path>"
  sample_message text NOT NULL,                      -- latest raw message (<= 4 KB)
  sample_stack  text NOT NULL DEFAULT '',            -- first 20 stack lines of latest occurrence
  first_seen_at timestamptz NOT NULL,
  last_seen_at  timestamptz NOT NULL,
  UNIQUE (project_id, hash)                          -- ingest upsert by hash
);

-- The big table: one row per (test, run, attempt). ~1M rows now, ~10M at 10x.
-- Narrow on purpose (~60 B/row incl. header). No raw messages here.
CREATE TABLE results (
  test_case_id       bigint   NOT NULL REFERENCES test_cases(id) ON DELETE CASCADE,
  run_id             bigint   NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
  attempt            smallint NOT NULL,
  outcome            smallint NOT NULL CHECK (outcome IN (0,1,2)),  -- 0 pass, 1 fail (failure|error), 2 skipped
  duration_ms        integer  NOT NULL DEFAULT 0,
  failure_message_id bigint REFERENCES failure_messages(id),
  quarantined        boolean  NOT NULL DEFAULT false,  -- test had an open, unexpired quarantine when ingested
  -- PK leads with test: per-test history ("last 60 runs", evidence, recompute per test) is a range scan.
  -- Duplicate testcase within one attempt (shards/param collisions): ON CONFLICT keeps the worse outcome.
  PRIMARY KEY (test_case_id, run_id, attempt)
);
-- matrix (all tests for the last N run ids) and run drawer (results of one run)
CREATE INDEX results_run_idx ON results (run_id, test_case_id);
-- failure group counts / last seen per test (partial: failures are ~5% of rows)
CREATE INDEX results_failure_idx ON results (failure_message_id, test_case_id) WHERE failure_message_id IS NOT NULL;

-- ---------- quarantine & policy ----------
CREATE TABLE quarantines (
  id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  project_id  integer NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  test_case_id bigint NOT NULL REFERENCES test_cases(id) ON DELETE CASCADE,
  owner       text CHECK (char_length(owner) <= 64),  -- required for manual (API-enforced); policy copies test owner, may be NULL
  reason      text NOT NULL CHECK (char_length(reason) BETWEEN 1 AND 140),
  source      text NOT NULL CHECK (source IN ('manual','policy')),
  created_by  bigint REFERENCES users(id) ON DELETE SET NULL,
  created_at  timestamptz NOT NULL DEFAULT now(),
  expires_at  timestamptz NOT NULL,                  -- default created_at + 14d, max created_at/now + 90d
  released_at timestamptz,
  released_by bigint REFERENCES users(id) ON DELETE SET NULL,
  CHECK (expires_at > created_at)
);
-- at most one open (unreleased) quarantine per test; expired-but-unreleased stays open (Expired tab)
CREATE UNIQUE INDEX quarantines_open_test_uq ON quarantines (test_case_id) WHERE released_at IS NULL;
-- Quarantine screen tabs and CI list: open quarantines of a project ordered by expiry
CREATE INDEX quarantines_project_open_idx ON quarantines (project_id, expires_at) WHERE released_at IS NULL;

CREATE TABLE policies (                              -- the saved/last-applied policy per project
  project_id         integer PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
  min_flip_rate      double precision NOT NULL CHECK (min_flip_rate BETWEEN 0.01 AND 0.5),
  min_evidence_pairs smallint NOT NULL CHECK (min_evidence_pairs BETWEEN 1 AND 10),
  window_days        smallint NOT NULL CHECK (window_days IN (7,14,30,90)),
  expires_in_days    smallint NOT NULL DEFAULT 14 CHECK (expires_in_days BETWEEN 1 AND 90),
  applied_by         bigint REFERENCES users(id) ON DELETE SET NULL,
  applied_at         timestamptz
);

-- ---------- materializations (rewritten per project on every ingest, one transaction) ----------
-- Per-test stats per window. ~1k tests x 4 windows = 4k rows/project.
-- Policy preview reads exactly (project_id, window_days) -> <= ~1k rows, then engine::simulate in-process.
CREATE TABLE test_stats (
  project_id      integer  NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  window_days     smallint NOT NULL CHECK (window_days IN (7,14,30,90)),
  test_case_id    bigint   NOT NULL REFERENCES test_cases(id) ON DELETE CASCADE,
  status          text     NOT NULL CHECK (status IN ('healthy','flaky','broken')),
  rank            integer  NOT NULL,                 -- worst-first order: broken, flip_rate desc, evidence_pairs desc
  runs            integer  NOT NULL,                 -- runs with a non-skipped result
  flips           integer  NOT NULL,
  flip_rate       double precision NOT NULL,
  flip_ci_low     double precision NOT NULL,         -- Wilson 95%
  flip_ci_high    double precision NOT NULL,
  evidence_pairs  integer  NOT NULL,                 -- distinct SHAs with both pass and fail
  failures        integer  NOT NULL,
  broken_failures integer  NOT NULL,                 -- failures inside a broken streak (the "risk" unit)
  reruns_caused   integer  NOT NULL,                 -- failed attempts followed by a retry of the run
  ci_ms_lost      bigint   NOT NULL,                 -- attributed duration of those failed attempts
  avg_duration_ms integer  NOT NULL,
  last_flip_at    timestamptz,
  last_flip_sha   text,
  PRIMARY KEY (project_id, window_days, test_case_id)  -- preview/matrix/tests list all read one (project, window) slice
);
CREATE INDEX test_stats_rank_idx ON test_stats (project_id, window_days, rank);  -- matrix + Tests default sort with LIMIT

-- Broken streaks: red from run X onward with no pass on the same sha. Recomputed per project (90d horizon).
CREATE TABLE broken_streaks (
  test_case_id  bigint NOT NULL REFERENCES test_cases(id) ON DELETE CASCADE,
  from_run_id   bigint NOT NULL REFERENCES runs(id) ON DELETE CASCADE,  -- first failing run (commit X)
  to_run_id     bigint REFERENCES runs(id) ON DELETE CASCADE,           -- last failing run; NULL = still red
  project_id    integer NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  first_sha     text NOT NULL,
  failures      integer NOT NULL,
  PRIMARY KEY (test_case_id, from_run_id)            -- test detail banner + matrix 'x' cells per test
);
CREATE INDEX broken_streaks_project_idx ON broken_streaks (project_id);  -- delete+insert on recompute, matrix overlay

-- Headline KPIs per window, incl. previous equal-length window and daily series for sparklines.
CREATE TABLE project_kpis (
  project_id       integer  NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  window_days      smallint NOT NULL CHECK (window_days IN (7,14,30,90)),
  flaky_tests      integer NOT NULL,
  broken_tests     integer NOT NULL,
  reruns_caused    integer NOT NULL,
  ci_ms_lost       bigint  NOT NULL,
  prev_flaky_tests integer,                          -- NULL when history shorter than 2 windows
  prev_broken_tests integer,
  prev_reruns_caused integer,
  prev_ci_ms_lost  bigint,
  series_flaky     integer[] NOT NULL,               -- one value per day, oldest first, length = window_days
  series_broken    integer[] NOT NULL,
  series_reruns    integer[] NOT NULL,
  series_ci_ms_lost bigint[] NOT NULL,
  runs             integer NOT NULL,
  evidence_pairs   integer NOT NULL,
  PRIMARY KEY (project_id, window_days)              -- Overview = one row read
);
