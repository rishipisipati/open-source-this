-- Tranche — Postgres schema (migration 0001_init.sql, run by sqlx::migrate! at startup).
-- Frozen with openapi.yaml. Postgres 16. See ADR.md D3/D4 for the reasoning.
--
-- Conventions
--   * ids are UUIDv7 generated in Rust (time-ordered, so PK b-tree inserts stay append-mostly).
--   * share counts: bigint (checked to the JS-safe range at the API boundary).
--   * money numeric(20,2); prices numeric(24,10) (API accepts <= 6 dp); ratios numeric(16,10).
--   * no ON DELETE CASCADE from ledger rows except via company deletion (admin only).
--   * every index below carries a comment naming the query it serves; no index without a query.

CREATE EXTENSION IF NOT EXISTS citext;

-- ---------------------------------------------------------------- auth
CREATE TYPE user_role AS ENUM ('admin', 'member');

CREATE TABLE users (
    id            uuid PRIMARY KEY,
    username      citext      NOT NULL UNIQUE,      -- UNIQUE index: login lookup by username (case-insensitive)
    display_name  text        NOT NULL CHECK (length(display_name) BETWEEN 1 AND 120),
    password_hash text        NOT NULL,             -- argon2id PHC string
    role          user_role   NOT NULL DEFAULT 'member',
    created_at    timestamptz NOT NULL DEFAULT now(),
    disabled_at   timestamptz
);

CREATE TABLE sessions (
    id_hash      bytea PRIMARY KEY,                 -- SHA-256(token); PK serves the per-request session lookup
    user_id      uuid        NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at   timestamptz NOT NULL DEFAULT now(),
    last_seen_at timestamptz NOT NULL DEFAULT now(),
    expires_at   timestamptz NOT NULL,              -- min(last_seen + 7 d, created + 30 d)
    user_agent   text,
    ip           inet
);
-- Reason: "sign out everywhere" on password change (DELETE ... WHERE user_id = $1) and user disable.
CREATE INDEX sessions_user_idx ON sessions (user_id);
-- Reason: hourly purge job DELETE ... WHERE expires_at < now() without a full scan.
CREATE INDEX sessions_expires_idx ON sessions (expires_at);

-- ---------------------------------------------------------------- companies
CREATE TABLE companies (
    id                 uuid PRIMARY KEY,
    name               text        NOT NULL CHECK (length(name) BETWEEN 1 AND 120),
    slug               text        NOT NULL,
    currency           char(3)     NOT NULL DEFAULT 'USD' CHECK (currency ~ '^[A-Z]{3}$'),
    incorporation_date date,
    -- Bumped (in the same DB transaction) on every transaction or share-class write.
    -- Row lock on this row (SELECT ... FOR UPDATE) serialises ledger writes per company.
    ledger_version     bigint      NOT NULL DEFAULT 0,
    -- Bumped on any company-scoped write (incl. stakeholder edits); drives projection ETags.
    data_version       bigint      NOT NULL DEFAULT 0,
    next_seq           bigint      NOT NULL DEFAULT 1,  -- per-company transaction counter (read under the row lock)
    created_at         timestamptz NOT NULL DEFAULT now(),
    updated_at         timestamptz NOT NULL DEFAULT now()
);
-- Reason: F2 "A company named X already exists" is case-insensitive and must hold under concurrency.
CREATE UNIQUE INDEX companies_name_uq ON companies (lower(name));
-- Reason: slugs name export files; uniqueness keeps filenames unambiguous.
CREATE UNIQUE INDEX companies_slug_uq ON companies (slug);

-- ---------------------------------------------------------------- stakeholders
CREATE TYPE stakeholder_kind AS ENUM ('founder', 'employee', 'advisor', 'investor', 'entity');

CREATE TABLE stakeholders (
    id          uuid PRIMARY KEY,
    company_id  uuid        NOT NULL REFERENCES companies(id) ON DELETE CASCADE,
    name        text        NOT NULL CHECK (length(name) BETWEEN 1 AND 160),
    kind        stakeholder_kind NOT NULL,
    email       citext,
    external_id text        CHECK (length(external_id) <= 64),
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now()
);
-- Reason: GET /stakeholders keyset pagination ordered by (name, id) within a company, and the
-- CSV import's match-by-name; lower(name) keeps ordering/matching case-insensitive.
CREATE INDEX stakeholders_company_name_idx ON stakeholders (company_id, lower(name), id);
-- Reason: externalId must be unique per company ("External ID {id} is already used by {name}")
-- and is the preferred CSV match key.
CREATE UNIQUE INDEX stakeholders_external_id_uq ON stakeholders (company_id, external_id)
    WHERE external_id IS NOT NULL;

-- ---------------------------------------------------------------- share classes
CREATE TYPE share_class_kind AS ENUM ('common', 'preferred', 'option_pool');
CREATE TYPE participation AS ENUM ('none', 'full', 'capped');

CREATE TABLE share_classes (
    id                         uuid PRIMARY KEY,
    company_id                 uuid        NOT NULL REFERENCES companies(id) ON DELETE CASCADE,
    name                       text        NOT NULL CHECK (length(name) BETWEEN 1 AND 60),
    kind                       share_class_kind NOT NULL,
    underlying_class_id        uuid        REFERENCES share_classes(id),   -- pools only (a common class)
    authorized                 bigint      CHECK (authorized >= 1),        -- null for pools (sized by authorize_pool)
    original_issue_price       numeric(24,10) CHECK (original_issue_price > 0),
    seniority                  int         CHECK (seniority >= 1),         -- 1 = paid first; equal = pari passu
    liquidation_multiple       numeric(16,10) CHECK (liquidation_multiple BETWEEN 0 AND 10),
    participation              participation,
    participation_cap_multiple numeric(16,10) CHECK (participation_cap_multiple <= 20),
    conversion_ratio           numeric(16,10) CHECK (conversion_ratio > 0),
    created_at                 timestamptz NOT NULL DEFAULT now(),
    updated_at                 timestamptz NOT NULL DEFAULT now(),
    CHECK ((kind = 'option_pool') = (underlying_class_id IS NOT NULL)),
    CHECK (kind = 'option_pool' OR authorized IS NOT NULL),
    CHECK (kind <> 'preferred' OR (original_issue_price IS NOT NULL AND seniority IS NOT NULL
                                   AND liquidation_multiple IS NOT NULL AND participation IS NOT NULL
                                   AND conversion_ratio IS NOT NULL)),
    CHECK (participation IS DISTINCT FROM 'capped'
           OR participation_cap_multiple > liquidation_multiple)
);
-- Reason: "A class named X already exists" (unique per company, case-insensitive); also serves
-- the bounded GET /share-classes list (company_id prefix).
CREATE UNIQUE INDEX share_classes_company_name_uq ON share_classes (company_id, lower(name));

-- ---------------------------------------------------------------- ledger
CREATE TYPE tx_type AS ENUM ('issue_shares', 'grant_options', 'exercise', 'transfer', 'cancel',
                             'issue_safe', 'convert', 'authorize_pool');
CREATE TYPE tx_status AS ENUM ('active', 'voided');

CREATE TABLE imports (
    id                  uuid PRIMARY KEY,
    company_id          uuid        NOT NULL REFERENCES companies(id) ON DELETE CASCADE,
    file_name           text        NOT NULL,
    file_bytes          bytea       NOT NULL,          -- <= 10 MB, kept 24 h for re-validation
    mapping             jsonb,                         -- last ImportValidateRequest
    validated_version   bigint,                        -- ledger_version the last dry run ran against
    error_count         int,                           -- from the last dry run; commit requires 0
    idempotency_key     text,
    commit_result       jsonb,                         -- replayed for a retried Idempotency-Key
    committed_at        timestamptz,
    undone_at           timestamptz,
    created_by          uuid        NOT NULL REFERENCES users(id),
    created_at          timestamptz NOT NULL DEFAULT now(),
    expires_at          timestamptz NOT NULL
);
-- Reason: commit with a repeated Idempotency-Key must find the earlier result, and two different
-- requests must not commit with the same key.
CREATE UNIQUE INDEX imports_idempotency_uq ON imports (company_id, idempotency_key)
    WHERE idempotency_key IS NOT NULL;
-- Reason: hourly purge of uncommitted uploads past expires_at (file_bytes are large).
CREATE INDEX imports_expiry_idx ON imports (expires_at) WHERE committed_at IS NULL;

CREATE TABLE transactions (
    id               uuid PRIMARY KEY,
    company_id       uuid        NOT NULL REFERENCES companies(id) ON DELETE CASCADE,
    seq              bigint      NOT NULL,              -- per-company entry order, shown as #seq
    effective_date   date        NOT NULL,
    type             tx_type     NOT NULL,
    -- Typed per `type` in Rust (TransactionInput enum) before insert; mirrors openapi TransactionInput.
    payload          jsonb       NOT NULL,
    -- Engine values stored at write time (quantityDelta, amount, conversionPrice, computedShares...).
    derived          jsonb       NOT NULL DEFAULT '{}'::jsonb,
    -- Denormalised from payload for filtering/indexing (null when not applicable to the type).
    stakeholder_id   uuid        REFERENCES stakeholders(id),   -- holder / from
    counterparty_id  uuid        REFERENCES stakeholders(id),   -- transfer "to"
    share_class_id   uuid        REFERENCES share_classes(id),
    ref_tx_id        uuid        REFERENCES transactions(id),   -- grant for exercise/cancel, SAFE for convert
    certificate_id   text,
    note             text        CHECK (length(note) <= 1000),
    status           tx_status   NOT NULL DEFAULT 'active',
    replaces_tx_id   uuid        REFERENCES transactions(id),   -- correction chain
    void_reason      text        CHECK (void_reason IS NULL OR length(void_reason) BETWEEN 3 AND 500),
    voided_at        timestamptz,
    voided_by        uuid        REFERENCES users(id),
    import_id        uuid        REFERENCES imports(id),
    created_at       timestamptz NOT NULL DEFAULT now(),
    created_by       uuid        NOT NULL REFERENCES users(id),
    CHECK ((status = 'voided') = (voided_at IS NOT NULL AND voided_by IS NOT NULL AND void_reason IS NOT NULL))
);
-- Reason: seq is the user-visible identity (#seq) and the replay tie-breaker; unique per company is a
-- backstop for the FOR UPDATE serialisation (ADR R2).
CREATE UNIQUE INDEX transactions_company_seq_uq ON transactions (company_id, seq);
-- Reason: THE hot path. Replay/projection (cap table, validate, every write) loads
-- WHERE company_id = $1 AND status = 'active' AND effective_date <= $asOf ORDER BY effective_date, seq;
-- the same index serves the ledger list's keyset cursor (effective_date, seq) in both directions.
CREATE INDEX transactions_replay_idx ON transactions (company_id, status, effective_date, seq);
-- Reason: ledger filter "stakeholder" and stakeholder detail activity (F5, F8); counterparty
-- has its own index because the filter matches either role.
CREATE INDEX transactions_stakeholder_idx ON transactions (stakeholder_id, effective_date, seq)
    WHERE stakeholder_id IS NOT NULL;
CREATE INDEX transactions_counterparty_idx ON transactions (counterparty_id)
    WHERE counterparty_id IS NOT NULL;
-- Reason: ledger filter "share class" and the class_in_use / usedByTransactionCount check (F9).
CREATE INDEX transactions_class_idx ON transactions (share_class_id) WHERE share_class_id IS NOT NULL;
-- Reason: dependents lookup before void/correction ("exercise of this grant", "conversion of this SAFE").
CREATE INDEX transactions_ref_idx ON transactions (ref_tx_id) WHERE ref_tx_id IS NOT NULL;
-- Reason: correction history chain walk on GET /transactions/{id} (replacedByTransactionId).
CREATE INDEX transactions_replaces_idx ON transactions (replaces_tx_id) WHERE replaces_tx_id IS NOT NULL;
-- Reason: ledger filtered by importId (post-import banner) and import undo.
CREATE INDEX transactions_import_idx ON transactions (import_id) WHERE import_id IS NOT NULL;
-- Reason: "Certificate X is already used by transaction #N" — unique among active rows only, so a
-- voided issuance can be re-entered with the same certificate.
CREATE UNIQUE INDEX transactions_certificate_uq ON transactions (company_id, certificate_id)
    WHERE certificate_id IS NOT NULL AND status = 'active';
-- Not indexed on purpose: free-text `q` search (ILIKE over note / names). A company has at most a
-- few thousand rows and the filter runs after the company_id index; revisit with pg_trgm only if a
-- profile at 10x shows it (ADR R3).

-- Append-only guard: rows are never deleted (except with their company) and only the void columns
-- may change, once, from active to voided.
CREATE FUNCTION transactions_append_only() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF NOT EXISTS (SELECT 1 FROM companies WHERE id = OLD.company_id) THEN
            RETURN OLD;  -- cascading company delete
        END IF;
        RAISE EXCEPTION 'transactions are append-only; void instead of delete';
    END IF;
    IF OLD.status = 'voided'
       OR NEW.status <> 'voided'
       OR (to_jsonb(NEW) - ARRAY['status','void_reason','voided_at','voided_by'])
          IS DISTINCT FROM (to_jsonb(OLD) - ARRAY['status','void_reason','voided_at','voided_by']) THEN
        RAISE EXCEPTION 'transactions are append-only; only an active row may be voided';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER transactions_append_only
    BEFORE UPDATE OR DELETE ON transactions
    FOR EACH ROW EXECUTE FUNCTION transactions_append_only();

-- ---------------------------------------------------------------- scenarios
CREATE TABLE scenarios (
    id                  uuid PRIMARY KEY,
    company_id          uuid        NOT NULL REFERENCES companies(id) ON DELETE CASCADE,
    name                text        NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    revision            bigint      NOT NULL DEFAULT 1,  -- If-Match on PUT
    base_as_of          date        NOT NULL,
    base_ledger_version bigint      NOT NULL,            -- stale = companies.ledger_version <> this
    inputs              jsonb       NOT NULL,            -- RoundInputs
    result              jsonb,                           -- RoundResult (null if infeasible on rebase)
    engine_version      text        NOT NULL,
    created_at          timestamptz NOT NULL DEFAULT now(),
    created_by          uuid        NOT NULL REFERENCES users(id),
    updated_at          timestamptz NOT NULL DEFAULT now(),
    updated_by          uuid        NOT NULL REFERENCES users(id)
);
-- Reason: "A scenario named X already exists" (unique per company, case-insensitive).
CREATE UNIQUE INDEX scenarios_company_name_uq ON scenarios (company_id, lower(name));
-- Reason: GET /scenarios lists a company's scenarios ordered by updated_at desc.
CREATE INDEX scenarios_company_updated_idx ON scenarios (company_id, updated_at DESC);
