# Heisen — brief

An open-source, self-hosted alternative inspired by **flaky-test detection & quarantine tools** for CI.
Name: **Heisen** (from "Heisenbug"). Never use any vendor's name, logo, copy or assets.

## The problem
A red CI build that has nothing to do with your change leaves two bad options: spend an hour proving
it, or hit retry. Retry culture is how teams stop trusting CI — and then real regressions get waved
through as "probably flaky". Teams pay commercial tools to (1) detect which tests are flaky,
(2) quarantine them so they stop blocking merges, (3) see the cost (re-runs, CI minutes) and who owns the fix.

## Core experience
1. CI uploads JUnit XML after each run (curl or a 6-line GitHub Actions step) with an ingest token
   plus metadata: commit SHA, branch, run id/attempt, CI job duration.
2. Heisen classifies every test: **healthy / flaky / broken / quarantined**, with evidence.
3. A team member quarantines flaky tests with an **owner** and an **expiry**; CI asks
   `GET /api/v1/projects/{p}/quarantine` (token auth) which tests may fail without blocking.
4. The **policy simulator** shows what an auto-quarantine policy would do before it is enforced.

## Better than the commercial category (the pitch)
1. **Evidence, not a score.** "Flaky" requires proof: the test both passed and failed on the SAME
   commit (incl. retries). The exact run pair is shown. A test that turns red on commit X and stays red
   is **broken** (shows the first failing commit), never flaky. Flip rate is shown with a Wilson 95% CI.
2. **Quarantines expire.** Every quarantine has an owner, a reason and an expiry (default 14 days).
   Expired quarantines put the test back on the critical path and surface on the Quarantine screen.
   No graveyard.
3. **Simulate the policy before enforcing it.** Drag thresholds (min flip rate, min evidence pairs,
   window) and see live: which tests would be auto-quarantined, re-runs and CI minutes saved over the
   window, and the **risk**: real failures (broken-classified failures) that the policy would have hidden.
Plus: self-hosted; test names and failure messages never leave your network.

## SCOPE BOX (hard caps)
- ≤ 40 API endpoints (ceiling, not target). 5 screens + sign-in:
  1. **Overview** (signature): flake matrix — tests (rows, worst first) × last N runs (columns) on a
     canvas/SVG grid; cells = pass/fail/fail-then-pass-on-retry/skipped/quarantined. Beside it the
     **policy simulator** (3 sliders + window select) with live impact numbers and the list of tests
     that would flip into/out of quarantine. Headline KPIs: flaky tests, broken tests, re-runs caused,
     CI minutes lost (window).
  2. **Tests**: keyboard-first table (j/k, /, enter) — name, suite, status, flip rate ±CI, evidence
     pairs, last flip, owner, quarantine badge. Filters by status/suite/owner.
  3. **Test detail**: run history strip, evidence pairs (same SHA pass+fail, linked to runs), failure
     groups by normalized error message (numbers/hex/paths/timestamps stripped) with counts, owner,
     quarantine/release/extend actions with reason+expiry.
  4. **Runs**: CI runs list (sha, branch, status, tests, failures, retries, duration) + run detail
     drawer. Empty state = ingest setup (token, curl + GitHub Actions snippet).
  5. **Quarantine**: active / expiring in ≤3 days / expired, owner, reason, created by (manual/policy);
     extend, release; "apply policy" (enforce the simulated policy → creates quarantines).
  Sign-in.
- ONE signature interaction: the policy simulator re-scoring the flake matrix live.
- Domain logic in ONE place: a pure Rust crate `engine/` (no I/O; classification, flip rate + Wilson
  CI, evidence pairs, error normalization/grouping, policy simulation). The API uses it. The frontend
  NEVER re-implements it. WASM is not possible in this workspace (rustup target download blocked), so:
  per-test stats are precomputed/cached per window on ingest; the preview endpoint runs the policy over
  ≤ ~1k test-stat rows in < 10 ms; frontend debounces 150 ms, aborts stale requests, keeps last result.
- Ingest: JUnit XML only (JUnit/Jest/pytest/Playwright/cargo2junit dialects: testsuite/testcase,
  failure/error/skipped, time, classname). Body ≤ 10 MB. Retries are attempts with the same run id.
- Seed (env flag): deterministic simulator (seeded RNG) — project "acme/monorepo": ~450 tests across
  ~12 suites, ~300 CI runs over 90 days on main + PR branches, ~130k results. Planted stories:
  timing-dependent flakes (fail more under slow runs), an order-dependent flake, a test that genuinely
  broke on a specific commit and was fixed 4 days later, one test quarantined by hand that hid a real
  regression (so "risk" is non-zero), an expired quarantine, one quarantine expiring tomorrow, owners
  (6 people/teams). Demo admin documented in .env.example.
- Auth: users table + argon2id + server-side sessions (HttpOnly cookie) for the UI; per-project
  ingest tokens (hashed) for CI endpoints (ingest + quarantine list).

## OUT of scope
User/org management UI (seeded users only; one org), SSO, multi-tenancy, GitHub App / PR comments /
Slack, retry orchestration, non-JUnit formats, CODEOWNERS import (owner set by hand), full log storage
(only failure message + first 20 stack lines), exports, settings screens beyond ingest-token display,
editing/deleting runs.

## Quality bar
Distinctive, keyboard-first, dense-but-calm devtools UI; great empty states (Runs empty state teaches
ingest). Every screen works at 390 px wide. Dark theme first-class.
