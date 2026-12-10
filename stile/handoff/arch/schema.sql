-- Stile domain schema. BACKEND: copy to api/migrations/0002_domain.sql unchanged.
-- Principles: step_events is the append-only source of truth; mastery and the problems counters are
-- derived caches written in the same transaction as the event and rebuildable from the log.
-- Every index states the query it serves. Sized for ~500 users, ~100k events: no partitioning.

-- Roles. The template's demo admin is created as a student by 0001-era code; seed sets it to teacher.
ALTER TABLE users
    ADD COLUMN role         text    NOT NULL DEFAULT 'student' CHECK (role IN ('student', 'teacher')),
    -- Simulator-owned accounts (login impossible: random password hash). Shown as simulated in teacher views.
    ADD COLUMN is_simulated boolean NOT NULL DEFAULT false;

CREATE TABLE classes (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name       text        NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    teacher_id bigint      NOT NULL REFERENCES users (id),
    created_at timestamptz NOT NULL DEFAULT now()
);
-- GET /api/classes lists a teacher's classes by name; also blocks duplicate names per teacher.
CREATE UNIQUE INDEX classes_teacher_name_uq ON classes (teacher_id, name);

CREATE TABLE enrollments (
    class_id   bigint NOT NULL REFERENCES classes (id) ON DELETE CASCADE,
    student_id bigint NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    PRIMARY KEY (class_id, student_id) -- live, heatmap: students of a class
);
-- Authorization "is this student in one of my classes" (trace, step log) starts from the student.
CREATE INDEX enrollments_student_idx ON enrollments (student_id);

-- Fixed domain reference data (rows inserted below). Ids are stable: 1..4 and 1..8 in insert order.
CREATE TABLE workspaces (
    id       bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    code     text NOT NULL UNIQUE, -- implicit index: lookups by code in seed/tests
    name     text NOT NULL,
    position int  NOT NULL UNIQUE CHECK (position BETWEEN 1 AND 4) -- implicit index: ORDER BY position
);

CREATE TABLE skills (
    id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    code         text   NOT NULL UNIQUE, -- implicit index: engine maps step kinds to skills by code
    name         text   NOT NULL,
    p_l0         double precision NOT NULL CHECK (p_l0 BETWEEN 0 AND 1),
    p_t          double precision NOT NULL CHECK (p_t  BETWEEN 0 AND 1),
    p_g          double precision NOT NULL CHECK (p_g  BETWEEN 0 AND 1),
    p_s          double precision NOT NULL CHECK (p_s  BETWEEN 0 AND 1),
    default_p_l0 double precision NOT NULL,
    default_p_t  double precision NOT NULL,
    default_p_g  double precision NOT NULL,
    default_p_s  double precision NOT NULL,
    updated_at   timestamptz NOT NULL DEFAULT now(),
    CHECK (p_g + p_s < 1) -- otherwise a correct answer would lower P(L)
);

CREATE TABLE workspace_skills (
    workspace_id bigint NOT NULL REFERENCES workspaces (id),
    skill_id     bigint NOT NULL REFERENCES skills (id),
    position     int    NOT NULL,
    PRIMARY KEY (workspace_id, skill_id) -- skill rail / workspace cards: skills of a workspace
);

CREATE TABLE templates (
    id            bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    workspace_id  bigint      NOT NULL REFERENCES workspaces (id),
    pattern       text        NOT NULL CHECK (length(pattern) BETWEEN 3 AND 120),
    params        jsonb       NOT NULL, -- [{name,min,max,nonzero}], validated by the engine, not SQL
    derived       text        NOT NULL CHECK (derived ~ '^[a-w]$'),
    solution_min  int         NOT NULL,
    solution_max  int         NOT NULL,
    -- Skills exercised by the ideal paths, derived by the engine at save. Fixed 8-row skills table,
    -- so an array (no FK) is enough; selection reads it per workspace.
    skill_ids     bigint[]    NOT NULL DEFAULT '{}',
    created_by    bigint      REFERENCES users (id) ON DELETE SET NULL,
    created_at    timestamptz NOT NULL DEFAULT now(),
    updated_at    timestamptz NOT NULL DEFAULT now(),
    CHECK (solution_min <= solution_max)
);
-- Template list per workspace and problem selection (all templates of one workspace).
CREATE INDEX templates_workspace_idx ON templates (workspace_id);

-- One generated problem instance, owned by one student (an "attempt").
CREATE TABLE problems (
    id               bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    user_id          bigint      NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    workspace_id     bigint      NOT NULL REFERENCES workspaces (id),
    template_id      bigint      REFERENCES templates (id) ON DELETE SET NULL, -- text below survives deletes
    seed             bigint      NOT NULL,
    equation_text    text        NOT NULL,
    equation_display text        NOT NULL,
    solution_num     bigint      NOT NULL,
    solution_den     bigint      NOT NULL CHECK (solution_den > 0),
    selection_reason text        NOT NULL,
    started_at       timestamptz NOT NULL DEFAULT now(),
    solved_at        timestamptz,
    -- Derived counters for Class live (one indexed read per poll instead of aggregating the log).
    -- Updated in the same transaction as the step_events insert; rebuildable from the log.
    current_line     text        NOT NULL, -- equation text of the last accepted line (engine input)
    next_line_no     int         NOT NULL DEFAULT 1 CHECK (next_line_no >= 1),
    steps_count      int         NOT NULL DEFAULT 0,
    errors_count     int         NOT NULL DEFAULT 0,
    bottom_out       boolean     NOT NULL DEFAULT false,
    last_event_at    timestamptz NOT NULL DEFAULT now()
);
-- At most one unsolved problem per student and workspace; serves "my open problem here" (solver load,
-- idempotent next-problem) and makes a double "Start" click a unique violation instead of a duplicate.
CREATE UNIQUE INDEX problems_open_uq ON problems (user_id, workspace_id) WHERE solved_at IS NULL;
-- Latest problem in a workspace (solver load after solving) and selection's "least recently seen
-- template" scan of one student's problems in one workspace.
CREATE INDEX problems_user_ws_started_idx ON problems (user_id, workspace_id, started_at DESC);
-- Class live (latest active problem per enrolled student, DISTINCT ON user_id) and the Continue card.
CREATE INDEX problems_user_last_event_idx ON problems (user_id, last_event_at DESC);
-- ON DELETE SET NULL from templates and problem_count in the template list.
CREATE INDEX problems_template_idx ON problems (template_id);

-- Append-only event log: every submitted line and every newly revealed hint level.
CREATE TABLE step_events (
    id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, -- log order = replay order
    problem_id   bigint      NOT NULL REFERENCES problems (id) ON DELETE CASCADE,
    user_id      bigint      NOT NULL REFERENCES users (id) ON DELETE CASCADE, -- denormalized for indexes
    kind         text        NOT NULL CHECK (kind IN ('step', 'hint')),
    line_no      int         NOT NULL CHECK (line_no >= 1),
    -- step fields
    input        text,
    display      text,
    verdict      text        CHECK (verdict IN ('accepted', 'rejected')),
    step_kind    text,       -- StepKind enum (accepted)
    skill_id     bigint      REFERENCES skills (id), -- credited skill (accepted)
    reason       text,       -- RejectReason enum (rejected)
    message      text,       -- JIT message as shown
    explain      jsonb,      -- {before, after, text} as shown
    -- hint fields
    hint_level   smallint    CHECK (hint_level BETWEEN 1 AND 3),
    hint_text    text,
    -- BKT observation fixed at event time (which skill, right or wrong); parameters are applied at
    -- replay time, so a parameter change never rewrites this table.
    obs_skill_id bigint      REFERENCES skills (id),
    obs_correct  boolean,
    created_at   timestamptz NOT NULL DEFAULT now(),
    CHECK ((kind = 'step' AND verdict IS NOT NULL AND input IS NOT NULL AND display IS NOT NULL)
        OR (kind = 'hint' AND hint_level IS NOT NULL AND hint_text IS NOT NULL)),
    CHECK ((obs_skill_id IS NULL) = (obs_correct IS NULL))
);
-- Transcript of one problem in order; hints already shown and "first event on this line" checks.
CREATE INDEX step_events_problem_idx ON step_events (problem_id, id);
-- Class live drawer: a student's recent events, newest first.
CREATE INDEX step_events_user_idx ON step_events (user_id, id DESC);
-- BKT replay for one skill (parameter save: all students) and the explain trace (one student, one skill),
-- both in log order. Partial: most events that are not first attempts carry no observation.
CREATE INDEX step_events_obs_idx ON step_events (obs_skill_id, user_id, id) WHERE obs_skill_id IS NOT NULL;

CREATE FUNCTION step_events_append_only() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'step_events is append-only';
END $$;
CREATE TRIGGER step_events_no_update BEFORE UPDATE ON step_events
    FOR EACH ROW EXECUTE FUNCTION step_events_append_only();

-- Current P(L) per student x skill = fold of that student's observations with current parameters.
-- A row exists only once the student has an observation (heatmap shows "–" otherwise).
CREATE TABLE mastery (
    user_id    bigint           NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    skill_id   bigint           NOT NULL REFERENCES skills (id),
    p_l        double precision NOT NULL CHECK (p_l BETWEEN 0 AND 1),
    n_obs      int              NOT NULL CHECK (n_obs >= 1),
    updated_at timestamptz      NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, skill_id) -- my skill bars; heatmap reads user_id = ANY(class students)
);
-- No skill_id index: the parameter replay rewrites one skill's rows for at most ~500 students.

-- Simulator: one row per class; ticks continue the deterministic sequence across start/stop.
CREATE TABLE class_simulators (
    class_id   bigint      PRIMARY KEY REFERENCES classes (id) ON DELETE CASCADE,
    seed       bigint      NOT NULL,
    ticks      bigint      NOT NULL DEFAULT 0 CHECK (ticks >= 0),
    running    boolean     NOT NULL DEFAULT false, -- reset to false at boot and on graceful shutdown
    started_at timestamptz,
    updated_at timestamptz NOT NULL DEFAULT now()
);

-- Hidden state of a simulated student: {skill_code: probability known}, plus pace. Mutated only by
-- the class's simulator task.
CREATE TABLE sim_students (
    user_id  bigint PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
    class_id bigint NOT NULL REFERENCES classes (id) ON DELETE CASCADE,
    hidden   jsonb  NOT NULL,
    pace     real   NOT NULL CHECK (pace > 0) -- mean ticks between actions
);
-- Simulator start loads the 24 simulated students of one class.
CREATE INDEX sim_students_class_idx ON sim_students (class_id);

-- Reference data (fixed domain; every install needs it, demo or not).
INSERT INTO workspaces (code, name, position) VALUES
    ('one_step',     'One-step equations',      1),
    ('two_step',     'Two-step equations',      2),
    ('distributive', 'Distributive property',   3),
    ('both_sides',   'Variables on both sides', 4);

INSERT INTO skills (code, name, p_l0, p_t, p_g, p_s, default_p_l0, default_p_t, default_p_g, default_p_s) VALUES
    ('add_sub_constant',   'Add or subtract a constant',       0.25, 0.15, 0.20, 0.10, 0.25, 0.15, 0.20, 0.10),
    ('divide_coefficient', 'Divide by the coefficient',        0.25, 0.15, 0.20, 0.10, 0.25, 0.15, 0.20, 0.10),
    ('divide_negative',    'Divide by a negative coefficient', 0.15, 0.12, 0.15, 0.10, 0.15, 0.12, 0.15, 0.10),
    ('distribute',         'Distribute',                       0.20, 0.15, 0.20, 0.10, 0.20, 0.15, 0.20, 0.10),
    ('combine_like_terms', 'Combine like terms',               0.20, 0.15, 0.20, 0.10, 0.20, 0.15, 0.20, 0.10),
    ('move_variable_term', 'Move a variable term',             0.15, 0.12, 0.15, 0.10, 0.15, 0.12, 0.15, 0.10),
    ('simplify_constants', 'Simplify fractions and constants', 0.30, 0.15, 0.25, 0.10, 0.30, 0.15, 0.25, 0.10),
    ('state_solution',     'State the solution',               0.40, 0.20, 0.25, 0.05, 0.40, 0.20, 0.25, 0.05);

INSERT INTO workspace_skills (workspace_id, skill_id, position)
SELECT w.id, s.id, m.pos
FROM (VALUES
    ('one_step',     'add_sub_constant',   1), ('one_step',     'divide_coefficient', 2),
    ('one_step',     'divide_negative',    3), ('one_step',     'state_solution',     4),
    ('two_step',     'add_sub_constant',   1), ('two_step',     'divide_coefficient', 2),
    ('two_step',     'divide_negative',    3), ('two_step',     'simplify_constants', 4),
    ('two_step',     'state_solution',     5),
    ('distributive', 'distribute',         1), ('distributive', 'combine_like_terms', 2),
    ('distributive', 'add_sub_constant',   3), ('distributive', 'divide_coefficient', 4),
    ('distributive', 'state_solution',     5),
    ('both_sides',   'move_variable_term', 1), ('both_sides',   'combine_like_terms', 2),
    ('both_sides',   'add_sub_constant',   3), ('both_sides',   'divide_coefficient', 4),
    ('both_sides',   'divide_negative',    5), ('both_sides',   'state_solution',     6)
) AS m (ws, sk, pos)
JOIN workspaces w ON w.code = m.ws
JOIN skills s ON s.code = m.sk;
