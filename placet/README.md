# Placet

A self-hosted prior-authorization review workbench for utilization-management nurses and physician reviewers. Every finding links to the sentence it came from, and a person makes every decision.

## What it is

A health plan's review team gets a request for an MRI, a CPAP machine or a knee replacement, along with a bundle of clinical notes. A nurse has to find the matching medical policy, check each criterion against the notes, and either approve the request or send it to a physician, all within a federal deadline (72 hours for expedited requests, 7 days for standard ones).

Placet reads the notes for the reviewer. A deterministic Rust engine lines each policy criterion up with the evidence it found and recommends one of three outcomes: ready to approve, needs physician review, or missing information. The reviewer can agree with it, override it with a reason, or select a sentence and attach it as evidence to any criterion. The recommendation updates as they go.

All data is synthetic and anonymized. Members are `M-` numbers with an age and sex, the practices are fictional, and the six policies are samples written for this project. They are not clinical guidance.

## Inspiration

Category: prior-authorization and utilization-management review tools for health plans (AI review copilots). This is an open-source alternative inspired by that category. It is not affiliated with any vendor and uses none of their names, copy or criteria sets.

## Better than the usual

- **Nothing is a black box.** The evidence engine (`api/src/domain/`) is plain Rust with no LLM and no network calls. Its rules cover phrases with negation, numeric thresholds with units, durations, recency and ICD-10/CPT codes. Every finding carries the document, the exact character span and the rule that fired. On the Case review screen, clicking a finding scrolls to and highlights its sentence. Documents never leave your servers.
- **Policies are versioned data you can test before publishing.** On the Policies screen you edit a criteria tree (all of / any of / at least N). Before you publish, the replay panel shows which open and recent cases would change recommendation, and how. Decided cases stay pinned to the version they were reviewed under.
- **People stay in charge, and the API enforces it.** The engine never denies a request. A denial needs the physician role, a written rationale and the unmet criteria it rests on. Every decision, override and evidence change goes to an append-only audit log, which a database trigger protects. The Insights screen shows the override rate for each criterion, so policy authors can see which criteria the engine or the wording gets wrong.

## Screenshots

| Light | Dark |
|---|---|
| ![Case review](docs/screenshots/case-review-light.png) | ![Case review, dark](docs/screenshots/case-review-dark.png) |
| ![Worklist](docs/screenshots/worklist-light.png) | ![Insights, dark](docs/screenshots/insights-dark.png) |
| ![Policies](docs/screenshots/policies-light.png) | |

## Architecture

- **api/**: Rust (Axum 0.8, Tokio, sqlx 0.8 with Postgres 16).
  - **Domain logic** lives in one place, `src/domain/`:
    - `text.rs`: tokenizing, negation and planned-care detection, numbers, durations and dates.
    - `engine.rs`: the matchers and per-criterion results.
    - `tree.rs`: the criteria tree and its rollups.
    - `decide.rs`: the role × status decision table.
    - `sla.rs`, `replay.rs`, `metrics.rs`: deadline clocks, policy replay and Insights figures.
  - **Precedence:** a reviewer's override beats reviewer evidence, which beats the engine.
  - **Offsets** are UTF-16 code units, so they match the browser's text selection.
  - **Auth:** cookie sessions (argon2id, sliding expiry), an Origin-check against CSRF, a login rate limit and problem+json errors. Roles are nurse, physician and admin.
  - **Tests:** every integration-test response is validated against `handoff/arch/openapi.yaml` (22 operations), and a coverage test fails if any operation goes unchecked.
- **web/**: Svelte 5 (runes), TypeScript strict and Tailwind 4 (Vite), with a typed client generated from the contract. The web app computes no domain results itself: evaluation, recommendations, deadline state, replay and rates all come from the API. Live previews are debounced.
- **Data**: the main tables are policies with their policy_versions (JSON criteria trees), cases, documents, evidence_attachments, overrides, decisions and audit_log. The seed is deterministic (SplitMix64), with 72 cases spread across every status and 90 days of decision history.
- **Deploy**: docker compose locally; on AWS, ECS Fargate, RDS and CloudFront/S3 (see `DEPLOY_AWS.md`).
- **Design history**: `handoff/` holds the brief, the design spec and mockup, the contract and ADR, each lane's status, and the code review.

## Run it

### Docker compose
```bash
cp .env.example .env
docker compose up --build        # http://localhost:8080
```
All demo users have the password `placet-demo-2026`:

| Email | Role |
|---|---|
| `admin@placet.dev` | Admin (nurse and physician) |
| `nurse@placet.dev` | Nurse |
| `physician@placet.dev` | Physician |

### Native
```bash
createdb placet
cd api && DATABASE_URL=postgres://localhost/placet SEED_DEMO=true \
  DEMO_ADMIN_EMAIL=admin@placet.dev DEMO_ADMIN_PASSWORD=placet-demo-2026 \
  APP_ORIGIN=http://localhost:5173 COOKIE_SECURE=false cargo run
cd web && npm install && API_PROXY_TARGET=http://localhost:8080 npm run dev   # http://localhost:5173
```

### Keys worth knowing
- **Worklist:** `j`/`k` to move, `Enter` to open, `n` for a new request.
- **Case review:** select text and press `1`–`9` to attach it to that criterion, or drag it onto one. `m`/`x` marks the focused criterion met or not met. `a`, `r`, `i`, `d` are the decision actions.
- **Anywhere:** `?` lists every shortcut.

## Tests
```bash
cd api && cargo test                 # 41 engine/unit + 26 integration tests (bodies validated against openapi.yaml) + contract coverage
cd web && npm run check && npm run lint && npm run test:e2e     # 29 e2e + axe (light and dark) tests against the Prism mock
SMOKE_BASE_URL=http://localhost:8080 SMOKE_EMAIL=admin@placet.dev SMOKE_PASSWORD=placet-demo-2026 npm run test:smoke   # real stack
```

## What's rough
- **The engine is rule-based and English-only.** It handles negation, planned care ("will start PT"), historical values ("BMI was 44 in 2020"), goals and dates, but it will still miss phrasings its rules don't cover. Reviewers are expected to check the highlights, and the override-rate report is there to show where it misses.
- **Open review findings** (`handoff/review.md`):
  - A new request racing a policy publish can stay on the old version (#7).
  - Deleting a draft while it is being published can leave a policy with no published version (#8).
  - After a publish moves a case, the review screen keeps the old tree until you reload (#9).
  - Nurses can edit evidence on cases that are with a physician (#10).
  - Policy-editor errors can go stale after a node is moved (#11).
  - Several low-severity items (#12–16).
- **Documents are plain text.** There is no fax, OCR or PDF intake, no EHR, FHIR or X12 278 integration, and no letters, appeals or provider portal.
- **The deadline clock doesn't pause** while a case is waiting on information.
- **Dragging text onto a criterion has no e2e test** (native text drag can't be scripted reliably). The key and menu paths are tested.
- **Docker images were not built in the authoring sandbox.** The `docker compose config` check passes.
- **The login rate limit is in memory, per API task.**
- **Sample policies are for demonstration only** and are not clinical guidance.

## License
MIT. See `LICENSE`.
