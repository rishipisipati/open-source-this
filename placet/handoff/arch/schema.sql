-- Placet domain schema. BACKEND: copy verbatim to api/migrations/0002_domain.sql (runs after 0001_auth.sql).
-- Conventions: bigint identity ids; timestamptz UTC; enums mirror openapi.yaml; CHECKs are a safety net
-- behind the Rust domain validation (which returns 422 first). Every index states the query it serves.

-- ------------------------------------------------------------------ roles
CREATE TYPE user_role AS ENUM ('nurse', 'physician', 'admin');
-- Least privilege by default; seed sets the demo admin to 'admin' (starter's admin seed must be extended).
ALTER TABLE users ADD COLUMN role user_role NOT NULL DEFAULT 'nurse';

-- ------------------------------------------------------------------ enums
CREATE TYPE policy_version_state AS ENUM ('draft', 'published', 'superseded');
CREATE TYPE urgency            AS ENUM ('standard', 'expedited');
CREATE TYPE member_sex         AS ENUM ('F', 'M', 'U');
CREATE TYPE case_status        AS ENUM ('open', 'with_physician', 'waiting_on_info', 'approved', 'denied');
CREATE TYPE recommendation     AS ENUM ('ready_to_approve', 'needs_physician_review', 'missing_information');
CREATE TYPE criterion_status   AS ENUM ('met', 'not_met', 'not_found');
CREATE TYPE document_kind      AS ENUM ('progress_note', 'imaging_report', 'sleep_study', 'pt_note',
                                        'lab_report', 'consult_note', 'other');
CREATE TYPE decision_action    AS ENUM ('approve', 'deny', 'route_to_physician', 'request_info');
CREATE TYPE audit_action       AS ENUM ('case_created', 'evidence_added', 'evidence_removed', 'override_set',
                                        'override_cleared', 'approved', 'denied', 'routed_to_physician',
                                        'info_requested', 'policy_published');

-- ------------------------------------------------------------------ policies
CREATE TABLE policies (
    id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    slug         text        NOT NULL CHECK (slug ~ '^[a-z0-9-]{1,60}$'),
    name         text        NOT NULL CHECK (length(name) BETWEEN 1 AND 120),
    disclaimer   text        NOT NULL DEFAULT 'Sample policy for demonstration, not clinical guidance',
    cpt_prefixes text[]      NOT NULL CHECK (cardinality(cpt_prefixes) >= 1), -- auto-match of new requests
    created_at   timestamptz NOT NULL DEFAULT now()
);
-- Seed upserts by slug; also one policy per slug. (Auto-match scans all rows: ~6 policies, no index needed.)
CREATE UNIQUE INDEX policies_slug_uq ON policies (slug);

CREATE TABLE policy_versions (
    id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    policy_id    bigint      NOT NULL REFERENCES policies (id),
    version      int         NOT NULL CHECK (version >= 1),   -- a draft holds the number it will publish as
    state        policy_version_state NOT NULL,
    tree         jsonb       NOT NULL,                         -- CriteriaGroup exactly as in openapi.yaml
    revision     int         NOT NULL DEFAULT 1 CHECK (revision >= 1), -- draft save counter (409 stale-revision)
    updated_by   bigint      NOT NULL REFERENCES users (id),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    published_at timestamptz,
    CHECK ((state = 'draft') = (published_at IS NULL)),
    CHECK (jsonb_typeof(tree) = 'object' AND tree ->> 'type' = 'group')
);
-- Version numbers are unique per policy; also serves "versions of policy X" lookups.
CREATE UNIQUE INDEX policy_versions_policy_version_uq ON policy_versions (policy_id, version);
-- At most one draft per policy (POST draft -> 409 draft-exists on violation).
CREATE UNIQUE INDEX policy_versions_one_draft_uq ON policy_versions (policy_id) WHERE state = 'draft';
-- At most one published version per policy; serves "current version of policy X".
CREATE UNIQUE INDEX policy_versions_one_published_uq ON policy_versions (policy_id) WHERE state = 'published';
-- Target of the composite FK from cases (a case's version must belong to the case's policy).
CREATE UNIQUE INDEX policy_versions_id_policy_uq ON policy_versions (id, policy_id);

-- ------------------------------------------------------------------ cases
CREATE TABLE cases (
    id                     bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    member_id              text        NOT NULL CHECK (member_id ~ '^M-[0-9]{6}$'),
    member_age             smallint    NOT NULL CHECK (member_age BETWEEN 0 AND 120),
    member_sex             member_sex  NOT NULL,
    urgency                urgency     NOT NULL,
    status                 case_status NOT NULL DEFAULT 'open',
    cpt_codes              text[]      NOT NULL CHECK (cardinality(cpt_codes) BETWEEN 1 AND 10),
    icd10_codes            text[]      NOT NULL CHECK (cardinality(icd10_codes) BETWEEN 1 AND 12),
    service_name           text        NOT NULL,
    provider_name          text,
    policy_id              bigint      NOT NULL REFERENCES policies (id),
    policy_version_id      bigint      NOT NULL,              -- pinned; moves only on publish while undecided
    received_at            timestamptz NOT NULL,
    due_at                 timestamptz NOT NULL,              -- domain::sla: received_at + 72 h | 168 h
    -- Denormalized engine output, rewritten in the same transaction as every input change (worklist, insights).
    recommendation         recommendation NOT NULL,
    initial_recommendation recommendation NOT NULL,           -- first evaluation: "ready on arrival"
    met_count              smallint    NOT NULL DEFAULT 0,
    not_met_count          smallint    NOT NULL DEFAULT 0,
    not_found_count        smallint    NOT NULL DEFAULT 0,
    assignee_id            bigint      REFERENCES users (id), -- set to the actor on first change if null
    version                int         NOT NULL DEFAULT 1 CHECK (version >= 1), -- bumped by every saved change
    decided_at             timestamptz,
    created_by             bigint      NOT NULL REFERENCES users (id),
    created_at             timestamptz NOT NULL DEFAULT now(),
    updated_at             timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (policy_version_id, policy_id) REFERENCES policy_versions (id, policy_id),
    CHECK (due_at > received_at),
    CHECK ((status IN ('approved', 'denied')) = (decided_at IS NOT NULL))
);
-- Worklist tabs Open / With physician / Waiting on information, default sort due_at ascending (small, hot set).
CREATE INDEX cases_undecided_due_idx ON cases (due_at, id) WHERE decided_at IS NULL;
-- Worklist tab Decided sorted by due_at (the large, cold set; avoids sorting ~100k rows).
CREATE INDEX cases_decided_due_idx ON cases (due_at, id) WHERE decided_at IS NOT NULL;
-- "Assigned to me" filter on the undecided tabs.
CREATE INDEX cases_assignee_due_idx ON cases (assignee_id, due_at) WHERE decided_at IS NULL;
-- Replay and publish: undecided cases of a policy (decided_at IS NULL) and its recently decided ones.
CREATE INDEX cases_policy_decided_idx ON cases (policy_id, decided_at);
-- Insights SLA adherence / turnaround / outcomes join: cases decided in a date window.
CREATE INDEX cases_decided_at_idx ON cases (decided_at) WHERE decided_at IS NOT NULL;
-- Insights ready-on-arrival (received in window) and the received_at sort.
CREATE INDEX cases_received_at_idx ON cases (received_at);
-- Worklist search by member ID prefix ("M-48"); text_pattern_ops makes LIKE 'prefix%' indexable.
CREATE INDEX cases_member_id_idx ON cases (member_id text_pattern_ops);
-- Worklist search by exact CPT/HCPCS/ICD-10 code: (cpt_codes || icd10_codes) @> ARRAY[$1].
CREATE INDEX cases_codes_gin ON cases USING gin ((cpt_codes || icd10_codes));

CREATE TABLE documents (
    id            bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    case_id       bigint        NOT NULL REFERENCES cases (id),
    position      smallint      NOT NULL CHECK (position BETWEEN 0 AND 9),  -- tab order
    kind          document_kind NOT NULL,
    title         text          NOT NULL CHECK (length(title) BETWEEN 1 AND 80),
    document_date date          NOT NULL,
    body          text          NOT NULL CHECK (length(body) BETWEEN 1 AND 100000), -- API field `text`
    created_at    timestamptz   NOT NULL DEFAULT now()
);
-- Case detail loads documents in tab order; also one document per tab slot.
CREATE UNIQUE INDEX documents_case_position_uq ON documents (case_id, position);
-- Target of the composite FK from case_evidence (evidence must point into the same case's document).
CREATE UNIQUE INDEX documents_id_case_uq ON documents (id, case_id);

-- Reviewer evidence: a span of a document assigned to a criterion of a case. Rows are deleted on remove
-- (the audit log keeps the history).
CREATE TABLE case_evidence (
    id            bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    case_id       bigint      NOT NULL,
    criterion_key text        NOT NULL CHECK (criterion_key ~ '^[a-z0-9][a-z0-9-]{0,39}$'),
    document_id   bigint      NOT NULL,
    start_u16     int         NOT NULL CHECK (start_u16 >= 0),   -- UTF-16 code units, inclusive
    end_u16       int         NOT NULL,                          -- UTF-16 code units, exclusive
    quote         text        NOT NULL,                          -- server-derived body[start..end]
    added_by      bigint      NOT NULL REFERENCES users (id),
    added_at      timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (case_id) REFERENCES cases (id),
    FOREIGN KEY (document_id, case_id) REFERENCES documents (id, case_id),
    CHECK (end_u16 > start_u16 AND end_u16 - start_u16 <= 2000)
);
-- Evaluation loads all evidence of a case; also rejects the same span twice on one criterion (409 duplicate).
CREATE UNIQUE INDEX case_evidence_span_uq ON case_evidence (case_id, criterion_key, document_id, start_u16, end_u16);

CREATE TABLE case_overrides (
    case_id       bigint           NOT NULL REFERENCES cases (id),
    criterion_key text             NOT NULL CHECK (criterion_key ~ '^[a-z0-9][a-z0-9-]{0,39}$'),
    status        criterion_status NOT NULL CHECK (status <> 'not_found'),
    reason        text             NOT NULL CHECK (btrim(reason) <> '' AND length(reason) <= 1000),
    set_by        bigint           NOT NULL REFERENCES users (id),
    set_at        timestamptz      NOT NULL DEFAULT now(),
    PRIMARY KEY (case_id, criterion_key)  -- evaluation loads a case's overrides; one override per criterion
);

-- ------------------------------------------------------------------ decisions
CREATE TABLE decisions (
    id                   bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    case_id              bigint          NOT NULL REFERENCES cases (id),
    action               decision_action NOT NULL,
    note                 text CHECK (length(note) <= 2000),
    rationale            text CHECK (length(rationale) <= 4000),
    unmet_criterion_keys text[]          NOT NULL DEFAULT '{}',
    actor_id             bigint          NOT NULL REFERENCES users (id),
    actor_role           user_role       NOT NULL,           -- role at decision time
    policy_version_id    bigint          NOT NULL REFERENCES policy_versions (id),
    recommendation       recommendation  NOT NULL,           -- engine output the human saw
    created_at           timestamptz     NOT NULL DEFAULT now(),
    CHECK (action NOT IN ('route_to_physician', 'request_info') OR btrim(coalesce(note, '')) <> ''),
    CHECK (action <> 'deny' OR (btrim(coalesce(rationale, '')) <> '' AND cardinality(unmet_criterion_keys) >= 1)),
    CHECK (action <> 'deny' OR actor_role IN ('physician', 'admin'))  -- the engine and nurses never deny
);
-- Case detail: decision history of a case, oldest first.
CREATE INDEX decisions_case_idx ON decisions (case_id, id);
-- Insights outcomes: decisions recorded in a date window.
CREATE INDEX decisions_created_at_idx ON decisions (created_at);

-- Per-criterion snapshot written with every approve/deny (feeds Insights override rate per criterion).
CREATE TABLE decision_criteria (
    decision_id    bigint           NOT NULL REFERENCES decisions (id),
    criterion_key  text             NOT NULL,
    criterion_text text             NOT NULL,                -- text at decision time (labels the Insights row)
    engine_status  criterion_status NOT NULL,
    final_status   criterion_status NOT NULL,
    overridden     boolean          NOT NULL,
    PRIMARY KEY (decision_id, criterion_key)               -- insights join from decisions in window
);

-- ------------------------------------------------------------------ audit (append-only)
CREATE TABLE audit_log (
    id            bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    at            timestamptz  NOT NULL DEFAULT now(),
    actor_id      bigint       NOT NULL REFERENCES users (id),
    actor_role    user_role    NOT NULL,                     -- role at action time
    action        audit_action NOT NULL,
    case_id       bigint       REFERENCES cases (id),
    member_id     text,                                      -- denormalized for the Member ID filter
    policy_id     bigint       REFERENCES policies (id),
    criterion_key text,
    summary       text         NOT NULL,
    before        jsonb,
    after         jsonb,
    note          text
);
-- Default listing newest first + date filters; keyset cursor is (at, id).
CREATE INDEX audit_at_idx ON audit_log (at DESC, id DESC);
-- "User" filter.
CREATE INDEX audit_actor_idx ON audit_log (actor_id, at DESC, id DESC);
-- "Member ID" filter.
CREATE INDEX audit_member_idx ON audit_log (member_id, at DESC, id DESC) WHERE member_id IS NOT NULL;
-- Case filter (link from a case) - also serves FK checks on cases.
CREATE INDEX audit_case_idx ON audit_log (case_id, at DESC, id DESC) WHERE case_id IS NOT NULL;
-- "Action" filter.
CREATE INDEX audit_action_idx ON audit_log (action, at DESC, id DESC);

CREATE FUNCTION audit_log_append_only() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'audit_log is append-only (% rejected)', TG_OP USING ERRCODE = 'insufficient_privilege';
END $$;
CREATE TRIGGER audit_log_no_update_delete BEFORE UPDATE OR DELETE ON audit_log
    FOR EACH ROW EXECUTE FUNCTION audit_log_append_only();
CREATE TRIGGER audit_log_no_truncate BEFORE TRUNCATE ON audit_log
    FOR EACH STATEMENT EXECUTE FUNCTION audit_log_append_only();
