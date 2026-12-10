# Stile

A self-hosted, step-by-step algebra tutor with a live view for teachers. Students solve linear equations one line at a time and every line is checked as they enter it. Teachers can see who is stuck while class is still going.

## What it is

A student opens a workspace (one-step equations, two-step equations, the distributive property, variables on both sides) and gets a problem such as `3(x − 2) = 2x + 7`. They type the next line of their working. The Rust engine checks that line against the one above:

- If the line is equivalent, it is accepted and named ("Distribute", "Move a variable term").
- If the line matches a known misconception, it is rejected with a message about that mistake. If it matches none, it is rejected with an explanation such as "Line above is true only at x = 13; yours is true only at x = 11."

Hints come in three levels: the goal, then the action, then the exact next line. Per-skill mastery is tracked with Bayesian knowledge tracing and updates after every line. It decides which problem comes next, and a workspace counts as mastered once every one of its skills reaches 95%.

Teachers get three screens:
- **Class live** flags students who are struggling or idle.
- **Skills report** shows a class × skill heatmap and lets the teacher edit BKT parameters.
- **Problem templates** generate problems from patterns, with a live preview.

## Inspiration

Category: intelligent tutoring systems for K–12 math. Stile is an open-source alternative inspired by AI step-based math tutors and their live classroom dashboards. It shares no content, names or assets with any commercial product. Every problem is generated from templates that ship in this repo.

## Better than the usual

- **Any valid path is accepted.** A line is checked by solution set, not against one scripted path. Divide first, subtract first or move x to the right: all of these are accepted. Every verdict states the solution of the line above and of the new line (`POST /api/problems/{id}/steps`).
- **Mastery shows its math.** Click any skill bar or heatmap cell to see the BKT parameters, every observation and the prior → posterior arithmetic for each update. When a teacher changes a skill's parameters, the server replays the step log for that skill and the heatmap is recomputed (`PUT /api/skills/{id}/params`).
- **The problem bank is open.** Templates are a pattern like `{a}(x + {b}) = {c}` plus integer ranges and a solution range. The derived placeholder is solved so that every instance has an integer answer, and the editor previews 5 instances with their ideal solution paths as you type.
- **Student data stays on your own server.** One Postgres database, with no third-party analytics.

## Screenshots

| Solver (student) | Class live (teacher, dark, simulator running) |
|---|---|
| ![Solver](docs/screenshots/solver-light.png) | ![Class live](docs/screenshots/class-live-dark.png) |

![Skills report](docs/screenshots/skills-report-light.png)

## Architecture

- **api/** is Rust: Axum 0.8, Tokio, sqlx 0.8 and Postgres 16.
  - All math lives in `api/src/domain/`, a pure module with no I/O:
    - exact i64 rationals with checked arithmetic (overflow returns 422)
    - a linear-expression parser that reports character positions
    - normalisation to `ax + b`, solution sets and equivalence
    - step classification, 7 misconception rules, the ideal next step and hints
    - BKT with an arithmetic trace, problem selection with a stated reason
    - the template generator and a seeded ChaCha classroom simulator
  - `api/src/service.rs` is the single code path for starting problems, submitting lines and revealing hints. Real students and the simulator both use it.
  - Teacher views (live cards, heatmap, step log, replay) are set-based queries over an append-only event log.
  - Auth uses argon2id and server-side sessions in an HttpOnly cookie with sliding expiry, plus an Origin-check CSRF guard, a login rate limit that fails closed, and problem+json errors.
- **web/** is Svelte 5 (runes), TypeScript strict and Tailwind 4 with Vite. The typed client is generated from `handoff/arch/openapi.yaml`. The browser never parses or evaluates math: the solver preview calls `POST /api/parse`, debounced by 150 ms.
- **Contract**: `handoff/arch/openapi.yaml` (23 operations). Every response checked in the integration tests is validated against it, and a coverage test fails if any operation has no test.
- **Design history**: `handoff/` holds the brief, design spec, mockup, ADR, review and per-lane status notes.

## Run it

### Docker compose
```bash
cp .env.example .env
docker compose up --build        # http://localhost:8080
```
Demo logins (seeded when `SEED_DEMO=true`):
- Teacher: `admin@stile.dev` / `stile-demo-2026`
- Student: `student@stile.dev` / `stile-demo-2026`

Open **Class live** as the teacher and press **Start simulator** to watch 24 simulated students work.

### Native
```bash
createdb stile
cd api && DATABASE_URL=postgres://localhost/stile SEED_DEMO=true \
  DEMO_ADMIN_EMAIL=admin@stile.dev DEMO_ADMIN_PASSWORD=stile-demo-2026 \
  APP_ORIGIN=http://localhost:5173 COOKIE_SECURE=false cargo run
cd web && npm install && API_PROXY_TARGET=http://localhost:8080 npm run dev   # http://localhost:5173
```

AWS (ECS Fargate, RDS, S3 + CloudFront): see `DEPLOY_AWS.md`.

## Tests
```bash
cd api && cargo test                 # engine unit tests + integration tests (Postgres via TEST_DATABASE_URL) + contract coverage
cd api && cargo clippy --all-targets -- -D warnings
cd web && npm run check && npm run lint && npm run test:e2e     # e2e + axe (light and dark) against the Prism mock
SMOKE_BASE_URL=http://localhost:8080 npm run test:smoke          # teacher + student walk-through against the real stack
```

## What's rough

- BKT parameters are global and templates are shared, so any teacher can change them for every class. Per-class parameters or an admin role is the next step (see `handoff/review.md`).
- The login rate limit is in memory and per replica. It allows 30 attempts per IP per minute, which a whole class signing in behind one school NAT can hit.
- Only linear equations in one variable are supported: no word problems, inequalities or systems yet.
- There is no roster or class management UI; classes and students come from the seed.
- The live view polls every 3 s rather than streaming, which is fine for one school and a deliberate choice (see the ADR).
- The "Simplify constants" skill rarely appears, because none of the starter templates need it.

## License

MIT
